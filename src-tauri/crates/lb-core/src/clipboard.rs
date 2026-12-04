//! Historique du presse-papiers : le plus récent en tête, les épinglés protégés.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u64,
    /// Texte copié ; vide pour des fichiers.
    pub text: String,
    /// Chemins des fichiers copiés ; vide pour du texte.
    pub files: Vec<String>,
    pub pinned: bool,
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
            .position(|item| item.text == text && item.files == files);
        let item = match existing {
            Some(index) => self.items.remove(index),
            None => {
                self.next_id += 1;
                Item {
                    id: self.next_id,
                    text,
                    files,
                    pinned: false,
                }
            }
        };
        self.items.insert(0, item);
        self.trim(max);
    }

    /// Garde au plus `max` éléments non épinglés.
    pub fn trim(&mut self, max: usize) {
        let mut kept = 0;
        self.items.retain(|item| {
            if item.pinned {
                return true;
            }
            kept += 1;
            kept <= max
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
