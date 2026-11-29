//! Shared interactive TUI widgets: cursor-aware single-line text inputs and
//! the fuzzy-searchable model picker overlay.

pub mod model_picker;
pub mod text_input;

pub use model_picker::{CatalogEntry, ModelPickerOverlay, ModelPickerResult};
pub use text_input::{InputOutcome, TextInput};
