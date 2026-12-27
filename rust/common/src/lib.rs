//! Bersama: konfigurasi, error, dan tipe dasar untuk RustPE.

use std::path::PathBuf;
use std::sync::OnceLock;

pub const APP_PACKAGE: &str = "com.fc.rustpe";
pub const APP_NAME: &str = "RustPE";

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("belum diinisialisasi")]
    NotInitialized,
    #[error("path tidak valid: {0}")]
    InvalidPath(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;

/// Konfigurasi runtime minimal yang diisi dari `filesDir` Android saat `nativeInit`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Config {
    pub files_dir: PathBuf,
    pub auto_update_scripts: bool,
}

impl Config {
    pub fn new(files_dir: impl Into<PathBuf>) -> Self {
        Self {
            files_dir: files_dir.into(),
            // Berbeda dari AndroidPE: auto-update skrip dimatikan by default.
            auto_update_scripts: false,
        }
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.files_dir.join("scripts")
    }

    pub fn home_dir(&self) -> PathBuf {
        self.files_dir.join("home")
    }

    pub fn rootfs_dir(&self) -> PathBuf {
        self.files_dir.join("distros").join("rootfs")
    }

    pub fn usr_dir(&self) -> PathBuf {
        self.files_dir.join("usr")
    }

    pub fn proot_bin(&self) -> PathBuf {
        self.usr_dir().join("bin").join("proot")
    }

    pub fn proot_lib_dir(&self) -> PathBuf {
        self.usr_dir().join("lib")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.files_dir.join("tmp")
    }
}

static CONFIG: OnceLock<Config> = OnceLock::new();

pub fn init_config(config: Config) -> Result<()> {
    CONFIG
        .set(config)
        .map_err(|_| CoreError::InvalidPath("konfigurasi sudah diinisialisasi".into()))
}

pub fn config() -> Result<&'static Config> {
    CONFIG.get().ok_or(CoreError::NotInitialized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_derives_paths() {
        let c = Config::new("/data/user/0/com.fc.rustpe/files");
        assert!(!c.auto_update_scripts);
        assert_eq!(
            c.scripts_dir(),
            PathBuf::from("/data/user/0/com.fc.rustpe/files/scripts")
        );
        assert_eq!(
            c.rootfs_dir(),
            PathBuf::from("/data/user/0/com.fc.rustpe/files/distros/rootfs")
        );
    }
}
