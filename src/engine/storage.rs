use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::model::WorkspaceData;

pub fn app_data_dir() -> PathBuf {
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

/// Atomic file write (`write` to `.tmp` then `rename`) so crashes never corrupt user data.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, bytes)
        .map_err(|e| format!("Failed to write temp file {}: {e}", tmp_path.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Failed to finalize {}: {e}", path.display()))?;
    Ok(())
}

pub fn save_workspace_to(path: &Path, data: &WorkspaceData) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(data)
        .map_err(|e| format!("Failed to serialize workspace: {e}"))?;
    atomic_write_bytes(path, &json)
}

pub fn load_workspace_from(path: &Path) -> WorkspaceData {
    let Ok(bytes) = fs::read(path) else {
        return WorkspaceData::default_initial();
    };
    match serde_json::from_slice::<WorkspaceData>(&bytes) {
        Ok(mut data) => {
            data.ensure_valid();
            data
        }
        Err(_) => WorkspaceData::default_initial(),
    }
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
    fn atomic_storage_round_trip_and_corruption_fallback() {
        let dir = std::env::temp_dir().join(format!("omninotes_test_{}", uuid::Uuid::new_v4()));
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

        save_workspace_to(&path, &ws).expect("save workspace");
        let loaded = load_workspace_from(&path);
        assert_eq!(loaded.notebooks[0].title, "Rust Engineering");
        assert_eq!(loaded.notebooks[0].sections[0].pages[0].strokes.len(), 1);

        // Corrupt the file and verify graceful fallback
        fs::write(&path, b"{not valid json!!!").unwrap();
        let fallback = load_workspace_from(&path);
        assert!(!fallback.notebooks.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
