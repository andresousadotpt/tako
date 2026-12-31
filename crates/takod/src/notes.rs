pub mod answer;
pub mod file;
pub mod id;
pub mod links;
mod place;
pub mod row;
pub mod title;
pub mod trash;

pub use file::{NewNote, NoteFile, save, save_as};

pub const NOTES: &str = "notes";
