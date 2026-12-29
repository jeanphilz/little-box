//! Colour picker, through the desktop portal: the system shows its own tool.

use std::collections::HashMap;

use lb_core::colors::Rgb;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SCREENSHOT: &str = "org.freedesktop.portal.Screenshot";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// Lets the user point at a colour. `None`: they gave up. Blocks.
pub fn pick_color() -> Result<Option<Rgb>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let sender = connection
        .unique_name()
        .ok_or("no session bus")?
        .trim_start_matches(':')
        .replace('.', "_");
    let token = format!("little_box_color_{}", std::process::id());
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let read = |error: zbus::Error| error.to_string();
    // Before the call: the answer can come at once.
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST)
        .map_err(read)?
        .member("Response")
        .map_err(read)?
        .path(path.as_str())
        .map_err(read)?
        .build();
    let mut answers = MessageIterator::for_match_rule(rule, &connection, Some(4)).map_err(read)?;
    let options = HashMap::from([("handle_token", Value::from(token))]);
    connection
        .call_method(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            Some(SCREENSHOT),
            "PickColor",
            &("", options),
        )
        .map_err(read)?;
    let answer = answers.next().ok_or("no answer")?.map_err(read)?;
    let (response, results): (u32, HashMap<String, OwnedValue>) = answer
        .body()
        .deserialize()
        .map_err(|error| error.to_string())?;
    if response != 0 {
        return Ok(None);
    }
    let color = results
        .get("color")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| <(f64, f64, f64)>::try_from(value).ok())
        .ok_or("no colour")?;
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Ok(Some([channel(color.0), channel(color.1), channel(color.2)]))
}
