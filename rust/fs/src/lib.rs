//! Explorer filesystem: daftar entri, baca/tulis file teks.

use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use rustpe_common::{CoreError, Result};

#[derive(Debug, Clone, serde::Serialize)]
pub struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

/// Daftar isi satu direktori (non-rekursif), terurut oleh nama.
pub fn list_dir(path: &Path) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in std::fs::read_dir(path)? {
        let item = item?;
        let meta = item.metadata()?;
        entries.push(Entry {
            path: item.path(),
            is_dir: meta.is_dir(),
            size: meta.len(),
        });
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

/// Daftar file dengan ekstensi tertentu secara rekursif.
pub fn find_files(root: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file()
            && entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            out.push(entry.into_path());
        }
    }
    Ok(out)
}

pub fn read_text(path: &Path) -> Result<String> {
    if !path.is_file() {
        return Err(CoreError::InvalidPath(path.display().to_string()));
    }
    Ok(std::fs::read_to_string(path)?)
}

pub fn write_text(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_and_write_text() {
        let dir = std::env::temp_dir().join("rustpe_fs_test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.rs");
        write_text(&file, "fn main() {}").unwrap();
        assert_eq!(read_text(&file).unwrap(), "fn main() {}");
        let entries = list_dir(&dir).unwrap();
        assert!(entries.iter().any(|e| e.path == file));
        assert_eq!(find_files(&dir, "rs").unwrap(), vec![file.clone()]);
        std::fs::remove_file(file).unwrap();
    }
}
