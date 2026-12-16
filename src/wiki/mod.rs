//! FANDOM wiki export (port of `src/utils/wiki/*`).

pub mod markup;
pub mod steps;
pub mod types;

#[cfg(test)]
mod tests;

pub use markup::{escape_wiki_text, format_wiki_number, generate_wiki_markup};
pub use steps::*;
pub use types::*;
