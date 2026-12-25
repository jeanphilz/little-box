//! Clipboard history: newest first, pinned items protected.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Most space the images in the history may take.
const MAX_IMAGES_BYTES: usize = 100 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u64,
    /// Copied text; empty for files or an image.
    pub text: String,
    /// Paths of the copied files; empty for text.
    pub files: Vec<String>,
    pub pinned: bool,
    /// Last time it was copied, in milliseconds since 1970; 0 if unknown (item
    /// pinned by an older version).
    #[serde(default)]
    pub copied_at: u64,
    #[serde(default)]
    pub image: Option<Image>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Size of the PNG in bytes.
    pub size: usize,
    /// Neither sent with the list nor written to its file: the application stores
    /// it separately.
    #[serde(skip)]
    pub png: Arc<Vec<u8>>,
}

#[derive(Debug, Default)]
pub struct History {
    items: Vec<Item>,
    next_id: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

impl History {
    /// Restores saved items (the pinned ones).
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

    /// Adds copied content. Content already present moves back to the top.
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
        let mut item = match existing {
            Some(index) => self.items.remove(index),
            None => {
                self.next_id += 1;
                Item {
                    id: self.next_id,
                    text,
                    files,
                    pinned: false,
                    copied_at: 0,
                    image,
                }
            }
        };
        item.copied_at = now();
        self.items.insert(0, item);
        self.trim(max);
    }

    /// Keeps at most `max` unpinned items, and the images within their budget.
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
            // The newest stays, even if the pinned ones fill the budget.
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

    /// "Clear all": pinned items stay.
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
    fn copying_again_updates_the_time() {
        let mut history = History::default();
        history.push("a".into(), vec![], 10);
        assert!(history.items()[0].copied_at > 0);
        history.items[0].copied_at = 5;
        history.push("a".into(), vec![], 10);
        assert!(history.items()[0].copied_at > 5);
        // Pinned by a version that did not keep the time.
        let old = r#"{"id":1,"text":"a","files":[],"pinned":true}"#;
        assert_eq!(serde_json::from_str::<Item>(old).unwrap().copied_at, 0);
    }

    #[test]
    fn images_are_deduplicated_and_budgeted() {
        let mut history = History::default();
        history.push_image(vec![1; 4], 1, 1, 10);
        history.push("text".into(), vec![], 10);
        history.push_image(vec![1; 4], 1, 1, 10);
        assert_eq!(history.items().len(), 2);
        assert!(history.items()[0].image.is_some());

        // 11 images of 10 MB: the oldest exceeds the 100 MB budget.
        for index in 0..11 {
            history.push_image(vec![index; 10 * 1024 * 1024], 1, 1, 50);
        }
        let images = history.items().iter().filter(|i| i.image.is_some()).count();
        assert_eq!(images, 10, "ten large images fill the budget");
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
