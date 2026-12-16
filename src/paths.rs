//! Lokasi berkas bawaan oputmaze (worker, skill, alat, biner 3D).
use std::path::{Path, PathBuf};

/// Folder tempat `worker/`, `skills/`, `tools/` dan `bin/` berada.
/// Urutan: env OPUTMAZE_HOME, folder exe, lalu naik sampai 4 tingkat (mode pengembangan).
pub fn home() -> PathBuf {
    if let Ok(h) = std::env::var("OPUTMAZE_HOME") {
        let p = PathBuf::from(h);
        if p.join("worker").is_dir() {
            return p;
        }
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let mut dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    for _ in 0..5 {
        if dir.join("worker").join("oputmaze_worker.py").is_file() {
            return dir;
        }
        match dir.parent() {
            Some(p) => dir = p.to_path_buf(),
            None => break,
        }
    }
    exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

pub fn worker_script() -> PathBuf {
    home().join("worker").join("oputmaze_worker.py")
}

pub fn worker_dir() -> PathBuf {
    home().join("worker")
}

pub fn skills_dir() -> PathBuf {
    home().join("plugin").join("skills")
}

pub fn tools_dir() -> PathBuf {
    home().join("tools")
}

pub fn exe_name(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// Cari alat: settings override, `bin/` bawaan, lalu PATH.
pub fn find_tool(name: &str, override_path: &str) -> Option<PathBuf> {
    if !override_path.trim().is_empty() {
        let p = PathBuf::from(override_path.trim());
        if p.is_file() {
            return Some(p);
        }
        if let Ok(p) = which::which(override_path.trim()) {
            return Some(p);
        }
    }
    let b = home().join("bin").join(exe_name(name));
    if b.is_file() {
        return Some(b);
    }
    which::which(name).ok()
}

pub fn config_dir() -> PathBuf {
    directories::ProjectDirs::from("dev", "oputmaze", "oputmaze")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| home().join(".config"))
}

/// Jalankan proses tanpa jendela konsol di Windows.
pub fn no_window(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}
