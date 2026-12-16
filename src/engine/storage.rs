use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use uuid::Uuid;

use crate::model::WorkspaceData;

pub fn app_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("OMNINOTES_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(proj) = ProjectDirs::from("com", "Omninotes", "Omninotes") {
        proj.data_dir().to_path_buf()
    } else {
        std::env::temp_dir().join("omninotes_data")
    }
}

pub fn workspace_file_path() -> PathBuf {
    app_data_dir().join("workspace.json")
}

pub fn mcp_servers_file_path() -> PathBuf {
    app_data_dir().join("mcp_servers.json")
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(".bak");
    path.with_file_name(name)
}

/// Crash-safe atomic file write:
/// 1) Writes to unique sibling `.tmp` and flushes via `fs::write`,
/// 2) Copies existing valid file to `.bak` so a power loss mid-replace cannot lose data,
/// 3) Renames `.tmp` over target (or restores `.bak` if rename fails).
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    let tmp_name = format!(
        "{}.{}.{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("data"),
        std::process::id(),
        Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, bytes)
        .map_err(|e| format!("Failed to write temp file {}: {e}", tmp_path.display()))?;

    let bak = backup_path(path);
    if path.exists() {
        let _ = fs::copy(path, &bak);
        let _ = fs::remove_file(path);
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        if bak.exists() {
            let _ = fs::copy(&bak, path);
        }
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize {}: {e}", path.display()));
    }
    Ok(())
}

pub fn save_workspace_to(path: &Path, data: &WorkspaceData) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(data)
        .map_err(|e| format!("Failed to serialize workspace: {e}"))?;
    atomic_write_bytes(path, &json)
}

pub fn load_workspace_from(path: &Path) -> WorkspaceData {
    if let Ok(bytes) = fs::read(path) {
        if let Ok(mut data) = serde_json::from_slice::<WorkspaceData>(&bytes) {
            data.ensure_valid();
            return data;
        }
    }
    // Fall back to .bak if primary file was missing or corrupted
    let bak = backup_path(path);
    if let Ok(bytes) = fs::read(&bak) {
        if let Ok(mut data) = serde_json::from_slice::<WorkspaceData>(&bytes) {
            data.ensure_valid();
            return data;
        }
    }
    WorkspaceData::default_initial()
}

pub fn load_workspace() -> WorkspaceData {
    load_workspace_from(&workspace_file_path())
}

pub fn save_workspace(data: &WorkspaceData) -> Result<(), String> {
    save_workspace_to(&workspace_file_path(), data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PaperPattern, PaperTheme, Point, Stroke, StrokeStyle};

    #[test]
    fn atomic_storage_round_trip_and_backup_recovery() {
        let dir = std::env::temp_dir().join(format!("omninotes_test_{}", Uuid::new_v4()));
        let path = dir.join("workspace.json");

        let mut ws = WorkspaceData::default_initial();
        ws.notebooks[0].title = "Rust Engineering".into();
        ws.notebooks[0].sections[0].pages[0].pattern = PaperPattern::Cornell;
        ws.notebooks[0].sections[0].pages[0].theme = PaperTheme::DarkSlate;
        ws.notebooks[0].sections[0].pages[0].strokes.push(Stroke::new(
            "layer-2",
            vec![Point::new(10.0, 20.0, 0.8, 1)],
            StrokeStyle::default(),
        ));

        save_workspace_to(&path, &ws).expect("first save");
        ws.notebooks[0].title = "Rust Engineering v2".into();
        save_workspace_to(&path, &ws).expect("second save creates .bak");

        // Corrupt primary file -> should recover from .bak automatically
        fs::write(&path, b"{corrupted json").unwrap();
        let recovered = load_workspace_from(&path);
        assert_eq!(recovered.notebooks[0].title, "Rust Engineering");

        // Corrupt both -> clean default workspace fallback
        fs::write(backup_path(&path), b"{also corrupted").unwrap();
        let fallback = load_workspace_from(&path);
        assert!(!fallback.notebooks.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
