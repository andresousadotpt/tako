pub mod file;
pub mod title;

pub use file::{NewNote, NoteFile, save};

pub const NOTES: &str = "notes";
