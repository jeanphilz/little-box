//! What is sold inside the copy of the Microsoft Store.

use windows::Services::Store::{StoreContext, StoreProduct, StorePurchaseStatus};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IInitializeWithWindow;
use windows::core::{HSTRING, Interface, Result};

/// Blocks for a moment, on a thread of its own: Windows forbids waiting on the
/// one of the windows.
fn ask<T: Send + 'static>(
    question: impl FnOnce() -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    std::thread::spawn(question)
        .join()
        .map_err(|_| "store".to_string())?
        .map_err(|error| error.message())
}

/// Whether the add-on with this product identifier was bought. Windows keeps the
/// answer: it also works offline.
pub fn owns(offer: &'static str) -> std::result::Result<bool, String> {
    ask(move || {
        let license = StoreContext::GetDefault()?.GetAppLicenseAsync()?.join()?;
        for entry in license.AddOnLicenses()? {
            let addon = entry.Value()?;
            if addon.InAppOfferToken()? == offer && addon.IsActive()? {
                return Ok(true);
            }
        }
        Ok(false)
    })
}

fn product(context: &StoreContext, offer: &str) -> Result<Option<StoreProduct>> {
    let kinds = windows_collections::IIterable::<HSTRING>::from(vec![HSTRING::from("Durable")]);
    let found = context.GetAssociatedStoreProductsAsync(&kinds)?.join()?;
    found.ExtendedError()?.ok()?;
    for entry in found.Products()? {
        let product = entry.Value()?;
        if product.InAppOfferToken()? == offer {
            return Ok(Some(product));
        }
    }
    Ok(None)
}

/// Its price, as Windows writes it here. Nothing if it is not on sale.
pub fn price(offer: &'static str) -> std::result::Result<Option<String>, String> {
    ask(move || {
        let product = product(&StoreContext::GetDefault()?, offer)?;
        product
            .map(|product| Ok(product.Price()?.FormattedPrice()?.to_string()))
            .transpose()
    })
}

/// Opens the purchase window of Windows over `window`. True once it is owned.
pub fn buy(offer: &'static str, window: isize) -> std::result::Result<bool, String> {
    ask(move || {
        let context = StoreContext::GetDefault()?;
        let owner: IInitializeWithWindow = context.cast()?;
        unsafe { owner.Initialize(HWND(window as *mut _))? };
        let Some(product) = product(&context, offer)? else {
            return Ok(false);
        };
        let answer = product.RequestPurchaseAsync()?.join()?;
        answer.ExtendedError()?.ok()?;
        Ok(matches!(
            answer.Status()?,
            StorePurchaseStatus::Succeeded | StorePurchaseStatus::AlreadyPurchased
        ))
    })
}
