//! Shared transactional file operations for the editor and MFRJSON.
pub use mfrjson::fileio::{atomic_write, atomic_write_with, backup, has_contents};
