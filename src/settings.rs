//! The window's size, one for every WEIRD FUZZ on this computer: a new one opens as large as the last one was
//! made. A saved project keeps its own. In `settings.json` next to the update check's file.

use crate::editor::{window_size_for, WIDTH};
use crate::update_check::settings_file;
use std::path::{Path, PathBuf};

/// The size a new window opens at.
pub fn window_size() -> (u32, u32) {
    window_size_for(file().and_then(|f| read(&f)).unwrap_or(WIDTH))
}

pub fn keep_width(width: u32) {
    if let Some(f) = file() {
        write(&f, width);
    }
}

/// Nowhere in the tests: they must not touch the user's own.
fn file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    settings_file("WEIRD FUZZ").map(|f| f.with_file_name("settings.json"))
}

fn read(file: &Path) -> Option<f32> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    v.get("width")?.as_f64().map(|w| w as f32)
}

fn write(file: &Path, width: u32) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, serde_json::json!({ "width": width }).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_width_survives_saving_and_junk_is_ignored() {
        let dir = std::env::temp_dir().join(format!("weird-fuzz-settings-{}", std::process::id()));
        let file = dir.join("settings.json");
        assert_eq!(read(&file), None);
        write(&file, 900);
        assert_eq!(read(&file), Some(900.));
        for junk in ["", "{}", "not json", r#"{"width":"wide"}"#] {
            std::fs::write(&file, junk).unwrap();
            assert_eq!(read(&file), None, "{junk}");
        }
        assert_eq!(window_size(), window_size_for(WIDTH));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
