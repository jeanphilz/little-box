//! Accents par maintien d'une touche sous Windows.
//!
//! Deux threads : celui du hook (clavier, souris, minuteur, injection), dont le
//! rappel doit rester minimal, et celui de la fenêtre (position et dessin).
#![cfg(windows)]

mod caret;
mod foreground;
mod hook;
mod inject;
mod layout;
mod popup;

pub use hook::{Engine, Options};
