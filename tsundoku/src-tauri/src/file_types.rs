//! Settings → File Types' commands: `tsundoku_core::file_types` exposed to the UI.

use std::sync::Arc;

use tauri::State;
use tsundoku_core::file_types::{FileType, FileTypeError, FileTypeManager};

type FileTypes<'a> = State<'a, Arc<FileTypeManager>>;

/// The file types, in their order.
#[tauri::command]
pub fn file_types(manager: FileTypes<'_>) -> Vec<FileType> {
    manager.list()
}

/// Replaces every file type, and answers with them as saved: tidied, new ones with their ID.
#[tauri::command]
pub fn save_file_types(
    manager: FileTypes<'_>,
    types: Vec<FileType>,
) -> Result<Vec<FileType>, FileTypeError> {
    manager.save(types)
}

/// Puts the file types every install starts with back, and answers with them.
#[tauri::command]
pub fn reset_file_types(manager: FileTypes<'_>) -> Result<Vec<FileType>, FileTypeError> {
    manager.reset()
}
