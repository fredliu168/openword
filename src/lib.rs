//! `wps-word-rs` — a clean-room Rust reimplementation of core WPS Writer
//! (Word) document capabilities, reconstructed from WPS Office 12.1.0.30321.
//!
//! Pipeline:
//!   DOCX bytes -> ZIP -> DEFLATE -> XML (WordprocessingML) -> Document model
//!   Document model -> WordprocessingML XML -> ZIP -> DOCX bytes
//!
//! ```no_run
//! use wps_word::{Document, RunProps};
//! let mut doc = Document::new();
//! doc.metadata.title = "报告".into();
//! doc.push_paragraph("正文", None).unwrap();
//! doc.push_heading("结论", 2).unwrap();
//! let bytes = wps_word::write_docx(&doc).unwrap();
//! let back = wps_word::read_docx(&bytes).unwrap();
//! assert_eq!(back.blocks.len(), 2);
//! ```

pub mod crc32;
pub mod deflate;
pub mod edit;
pub mod error;
pub mod export;
pub mod import;
pub mod model;
pub mod reader;
pub mod server;
pub mod writer;
pub mod zip;

pub use error::{Error, Result};
pub use export::{to_html, to_markdown, to_text};
pub use reader::read_docx;
pub use writer::write_docx;
pub use model::*;

use std::path::Path;

pub fn read_file(path: impl AsRef<Path>) -> Result<Document> {
    let bytes = std::fs::read(path)?;
    read_docx(&bytes)
}

pub fn write_file(path: impl AsRef<Path>, doc: &Document) -> Result<()> {
    let bytes = write_docx(doc)?;
    std::fs::write(path, bytes)?;
    Ok(())
}
