//! Éléments épinglés du presse-papiers : la liste dans `pinned-clips.json`, une
//! image par fichier dans `pinned-images`. Rien d'autre n'est écrit sur disque.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use lb_core::clipboard::Item;
use lb_core::picture::MAX_PNG;

fn list(folder: &Path) -> PathBuf {
    folder.join("pinned-clips.json")
}

fn images(folder: &Path) -> PathBuf {
    folder.join("pinned-images")
}

fn image(folder: &Path, id: u64) -> PathBuf {
    images(folder).join(format!("{id}.png"))
}

pub fn load(folder: &Path) -> Vec<Item> {
    let items: Vec<Item> = fs::read(list(folder))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    items
        .into_iter()
        .filter_map(|mut item| {
            if let Some(picture) = &mut item.image {
                // Fichier perdu ou anormal : l'élément disparaît.
                let png = fs::read(image(folder, item.id)).ok()?;
                if png.len() > MAX_PNG {
                    return None;
                }
                picture.size = png.len();
                picture.png = Arc::new(png);
            }
            Some(item)
        })
        .collect()
}

/// Écrit les éléments épinglés et efface les images qui ne le sont plus.
pub fn save(folder: &Path, pinned: &[Item]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut kept = HashSet::new();
    for item in pinned {
        let Some(picture) = &item.image else { continue };
        fs::create_dir_all(images(folder))?;
        let path = image(folder, item.id);
        fs::write(&path, picture.png.as_slice())?;
        kept.insert(path);
    }
    if let Ok(entries) = fs::read_dir(images(folder)) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "png") && !kept.contains(&path) {
                fs::remove_file(path)?;
            }
        }
    }
    fs::write(list(folder), serde_json::to_vec(pinned)?)
}

#[cfg(test)]
mod tests {
    use lb_core::clipboard::History;

    use super::*;

    #[test]
    fn pinned_images_are_written_then_removed() {
        let folder = std::env::temp_dir().join(format!("little-box-pins-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let mut history = History::default();
        history.push_image(vec![7; 20], 2, 3, 10);
        history.push("texte".into(), vec![], 10);
        for id in history.items().iter().map(|i| i.id).collect::<Vec<_>>() {
            history.toggle_pin(id);
        }
        let id = history.items()[1].id;

        save(&folder, &history.pinned()).unwrap();
        let restored = load(&folder);
        assert_eq!(restored, history.pinned());
        assert_eq!(restored[1].image.as_ref().unwrap().png.as_slice(), [7; 20]);

        history.remove(id);
        save(&folder, &history.pinned()).unwrap();
        assert!(!image(&folder, id).exists());
        assert_eq!(load(&folder).len(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }
}
