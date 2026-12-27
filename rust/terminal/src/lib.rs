//! Terminal/PTY + rootfs. M0: definisi session; M2 akan memakai PTY nyata
//! dan menjalankan `proot` dari `assets/terminal/root/proot`.

use rustpe_common::{Config, Result};

#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionInfo {
    pub id: u32,
    pub shell: String,
    pub rootfs_ready: bool,
}

pub struct PtySession {
    info: SessionInfo,
}

impl PtySession {
    pub fn new(config: &Config) -> Result<Self> {
        let rootfs_ready = config.rootfs_dir().join("bin/bash").is_file();
        Ok(Self {
            info: SessionInfo {
                id: 0,
                shell: "/bin/bash".into(),
                rootfs_ready,
            },
        })
    }

    pub fn info(&self) -> &SessionInfo {
        &self.info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_detects_rootfs() {
        let config = Config::new("/tmp/rustpe-nonexistent");
        let s = PtySession::new(&config).unwrap();
        assert!(!s.info().rootfs_ready);
        assert_eq!(s.info().shell, "/bin/bash");
    }
}
