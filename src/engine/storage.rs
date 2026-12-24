use std::fs;
use std::path::{Component, Path, PathBuf};

use directories::ProjectDirs;
use uuid::Uuid;

use crate::engine::security::{sanitize_filename, MAX_PDF_BYTES};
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

pub fn pdf_storage_dir() -> PathBuf {
    app_data_dir().join("pdfs")
}

/// Persist an imported PDF into Omninotes's managed `pdfs/` directory with a sanitized unique name.
pub fn store_pdf_copy(src: &Path) -> Result<String, String> {
    let meta = fs::metadata(src).map_err(|e| format!("Could not stat PDF file: {e}"))?;
    if meta.len() > MAX_PDF_BYTES as u64 {
        return Err(format!(
            "PDF exceeds maximum allowed size ({} MB)",
            MAX_PDF_BYTES / (1024 * 1024)
        ));
    }
    let dir = pdf_storage_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating PDF cache dir: {e}"))?;

    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let clean = sanitize_filename(stem);
    let stored_name = format!("{}_{}.pdf", Uuid::new_v4().simple(), clean);
    let dst = dir.join(&stored_name);
    fs::copy(src, &dst).map_err(|e| format!("Failed copying PDF into workspace cache: {e}"))?;
    Ok(stored_name)
}

/// Safely resolve a stored PDF filename inside `pdf_storage_dir()` (rejects traversal/separators).
pub fn resolve_pdf_path(pdf_file: &str) -> Option<PathBuf> {
    if pdf_file.is_empty() {
        return None;
    }
    // Require a single plain file name component. This also rejects Windows
    // drive-relative paths such as `C:secret.pdf`, roots, and `.`/`..`.
    let mut components = Path::new(pdf_file).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => {}
        _ => return None,
    }
    let path = pdf_storage_dir().join(pdf_file);
    if path.is_file() {
        Some(path)
    } else {
        None
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStatus {
    Primary,
    RecoveredFromBackup,
    FreshDefault,
}

pub fn load_workspace_from_with_status(path: &Path) -> (WorkspaceData, LoadStatus) {
    if let Ok(bytes) = fs::read(path) {
        if let Ok(mut data) = serde_json::from_slice::<WorkspaceData>(&bytes) {
            data.ensure_valid();
            return (data, LoadStatus::Primary);
        }
    }
    // Fall back to .bak if primary file was missing or corrupted
    let bak = backup_path(path);
    if let Ok(bytes) = fs::read(&bak) {
        if let Ok(mut data) = serde_json::from_slice::<WorkspaceData>(&bytes) {
            data.ensure_valid();
            return (data, LoadStatus::RecoveredFromBackup);
        }
    }
    (WorkspaceData::default_initial(), LoadStatus::FreshDefault)
}

pub fn load_workspace_with_status() -> (WorkspaceData, LoadStatus) {
    load_workspace_from_with_status(&workspace_file_path())
}

#[allow(dead_code)]
pub fn load_workspace_from(path: &Path) -> WorkspaceData {
    load_workspace_from_with_status(path).0
}

#[allow(dead_code)]
pub fn load_workspace() -> WorkspaceData {
    load_workspace_with_status().0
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
        let (_, status) = load_workspace_from_with_status(&path);
        assert_eq!(status, LoadStatus::Primary);

        ws.notebooks[0].title = "Rust Engineering v2".into();
        save_workspace_to(&path, &ws).expect("second save creates .bak");

        // Corrupt primary file -> should recover from .bak automatically
        fs::write(&path, b"{corrupted json").unwrap();
        let (recovered, status) = load_workspace_from_with_status(&path);
        assert_eq!(status, LoadStatus::RecoveredFromBackup);
        assert_eq!(recovered.notebooks[0].title, "Rust Engineering");

        // Corrupt both -> clean default workspace fallback
        fs::write(backup_path(&path), b"{also corrupted").unwrap();
        let (fallback, status) = load_workspace_from_with_status(&path);
        assert_eq!(status, LoadStatus::FreshDefault);
        assert!(!fallback.notebooks.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_pdf_path_rejects_non_plain_filenames() {
        assert!(resolve_pdf_path("").is_none());
        assert!(resolve_pdf_path("..").is_none());
        assert!(resolve_pdf_path("../secret.pdf").is_none());
        assert!(resolve_pdf_path("nested/secret.pdf").is_none());
        assert!(resolve_pdf_path("nested\\secret.pdf").is_none());
        assert!(resolve_pdf_path("C:secret.pdf").is_none());
        assert!(resolve_pdf_path("/secret.pdf").is_none());
    }
}
