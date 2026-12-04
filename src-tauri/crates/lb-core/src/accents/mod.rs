//! Accents par maintien d'une touche.

pub mod machine;
pub mod tables;

pub use machine::{AccentMachine, Effect, KeyEvent, KeyKind, Output};
pub use tables::{LANGUAGES, Language, VariantTable};
