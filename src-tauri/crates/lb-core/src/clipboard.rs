//! Historique du presse-papiers : le plus récent en tête, les épinglés protégés.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Place occupée au plus par les images de l'historique.
const MAX_IMAGES_BYTES: usize = 100 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u64,
    /// Texte copié ; vide pour des fichiers ou une image.
    pub text: String,
    /// Chemins des fichiers copiés ; vide pour du texte.
    pub files: Vec<String>,
    pub pinned: bool,
    #[serde(default)]
    pub image: Option<Image>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Taille du PNG en octets.
    pub size: usize,
    /// Ni envoyé avec la liste ni écrit dans son fichier : l'application le
    /// range à part.
    #[serde(skip)]
    pub png: Arc<Vec<u8>>,
}

#[derive(Debug, Default)]
pub struct History {
    items: Vec<Item>,
    next_id: u64,
}

impl History {
    /// Reprend des éléments enregistrés (les épinglés).
    pub fn restore(items: Vec<Item>) -> Self {
        let next_id = items.iter().map(|item| item.id + 1).max().unwrap_or(0);
        Self { items, next_id }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// Ajoute un contenu copié. Un contenu déjà présent remonte en tête.
    pub fn push(&mut self, text: String, files: Vec<String>, max: usize) {
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        let existing = self
            .items
            .iter()
            .position(|i| i.image.is_none() && i.text == text && i.files == files);
        self.front(existing, text, files, None, max);
    }

    pub fn push_image(&mut self, png: Vec<u8>, width: u32, height: u32, max: usize) {
        let existing = self
            .items
            .iter()
            .position(|i| i.image.as_ref().is_some_and(|image| *image.png == png));
        let image = Image {
            width,
            height,
            size: png.len(),
            png: Arc::new(png),
        };
        self.front(existing, String::new(), Vec::new(), Some(image), max);
    }

    fn front(
        &mut self,
        existing: Option<usize>,
        text: String,
        files: Vec<String>,
        image: Option<Image>,
        max: usize,
    ) {
        let item = match existing {
            Some(index) => self.items.remove(index),
            None => {
                self.next_id += 1;
                Item {
                    id: self.next_id,
                    text,
                    files,
                    pinned: false,
                    image,
                }
            }
        };
        self.items.insert(0, item);
        self.trim(max);
    }

    /// Garde au plus `max` éléments non épinglés, et les images dans leur budget.
    pub fn trim(&mut self, max: usize) {
        let mut kept = 0;
        let mut bytes: usize = self
            .items
            .iter()
            .filter(|item| item.pinned)
            .filter_map(|item| item.image.as_ref())
            .map(|image| image.size)
            .sum();
        self.items.retain(|item| {
            if item.pinned {
                return true;
            }
            let size = item.image.as_ref().map_or(0, |image| image.size);
            // Le plus récent reste, même si les épinglés remplissent le budget.
            if kept >= max || (kept > 0 && size > 0 && bytes + size > MAX_IMAGES_BYTES) {
                return false;
            }
            kept += 1;
            bytes += size;
            true
        });
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.pinned = !item.pinned;
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|item| item.id != id);
    }

    /// « Effacer tout » : les épinglés restent.
    pub fn clear(&mut self) {
        self.items.retain(|item| item.pinned);
    }

    pub fn pinned(&self) -> Vec<Item> {
        self.items.iter().filter(|i| i.pinned).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(history: &History) -> Vec<&str> {
        history.items().iter().map(|i| i.text.as_str()).collect()
    }

    #[test]
    fn newest_first_without_duplicates() {
        let mut history = History::default();
        for text in ["a", "b", "a", "  "] {
            history.push(text.into(), vec![], 10);
        }
        assert_eq!(texts(&history), ["a", "b"]);
    }

    #[test]
    fn images_are_deduplicated_and_budgeted() {
        let mut history = History::default();
        history.push_image(vec![1; 4], 1, 1, 10);
        history.push("texte".into(), vec![], 10);
        history.push_image(vec![1; 4], 1, 1, 10);
        assert_eq!(history.items().len(), 2);
        assert!(history.items()[0].image.is_some());

        // 11 images de 10 Mo : la plus ancienne dépasse le budget de 100 Mo.
        for index in 0..11 {
            history.push_image(vec![index; 10 * 1024 * 1024], 1, 1, 50);
        }
        let images = history.items().iter().filter(|i| i.image.is_some()).count();
        assert_eq!(images, 10, "le budget est plein de dix grandes images");
    }

    #[test]
    fn pinned_items_survive_trim_and_clear() {
        let mut history = History::default();
        history.push("keep".into(), vec![], 2);
        history.toggle_pin(history.items()[0].id);
        for text in ["b", "c", "d"] {
            history.push(text.into(), vec![], 2);
        }
        assert_eq!(texts(&history), ["d", "c", "keep"]);
        history.clear();
        assert_eq!(texts(&history), ["keep"]);
        let mut restored = History::restore(history.pinned());
        restored.push("new".into(), vec![], 2);
        assert_ne!(restored.items()[0].id, restored.items()[1].id);
    }
}
