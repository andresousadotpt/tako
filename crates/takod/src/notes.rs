pub mod file;
pub mod id;
pub mod title;

pub use file::{NewNote, NoteFile, save};

pub const NOTES: &str = "notes";
