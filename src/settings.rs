//! Pengaturan aplikasi (disimpan sebagai JSON di folder konfigurasi pengguna).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub python: String,
    pub claude: String,
    pub ffmpeg: String,
    pub jolteon: String,
    pub bonedry: String,
    pub sculta: String,
    pub render_workers: usize,
    pub claude_model: String,
    pub permission_mode: String,
    pub use_plugin_dir: bool,
    pub recent: Vec<String>,
    pub ui_scale: f32,
    pub trace_hover: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            python: String::new(),
            claude: String::new(),
            ffmpeg: String::new(),
            jolteon: String::new(),
            bonedry: String::new(),
            sculta: String::new(),
            render_workers: std::thread::available_parallelism().map(|n| n.get().clamp(1, 8)).unwrap_or(4),
            claude_model: String::new(),
            permission_mode: "acceptEdits".into(),
            use_plugin_dir: true,
            recent: vec![],
            ui_scale: 1.0,
            trace_hover: true,
        }
    }
}

fn file() -> PathBuf {
    crate::paths::config_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = file();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, serde_json::to_vec_pretty(self).unwrap_or_default());
    }

    pub fn push_recent(&mut self, p: &str) {
        self.recent.retain(|x| x != p);
        self.recent.insert(0, p.to_string());
        self.recent.truncate(8);
    }

    /// Program Python: pengaturan, lalu `python`, `python3`, `py` di PATH.
    pub fn python_cmd(&self) -> String {
        if !self.python.trim().is_empty() {
            return self.python.trim().to_string();
        }
        for c in ["python", "python3", "py"] {
            if let Ok(p) = which::which(c) {
                // abaikan alias Microsoft Store yang hanya membuka Store
                let s = p.to_string_lossy().to_string();
                if s.to_ascii_lowercase().contains("windowsapps") {
                    continue;
                }
                return s;
            }
        }
        if cfg!(windows) { "python".into() } else { "python3".into() }
    }

    pub fn claude_cmd(&self) -> Option<PathBuf> {
        if !self.claude.trim().is_empty() {
            return Some(PathBuf::from(self.claude.trim()));
        }
        if let Ok(p) = which::which("claude") {
            return Some(p);
        }
        // lokasi pemasang resmi Claude Code
        if let Some(h) = directories::UserDirs::new() {
            let home = h.home_dir().to_path_buf();
            for c in [
                home.join(".local").join("bin").join(crate::paths::exe_name("claude")),
                home.join(".claude").join("local").join(crate::paths::exe_name("claude")),
            ] {
                if c.is_file() {
                    return Some(c);
                }
            }
        }
        None
    }

    pub fn ffmpeg_cmd(&self) -> Option<PathBuf> {
        crate::paths::find_tool("ffmpeg", &self.ffmpeg)
    }

    /// Variabel lingkungan untuk proses anak yang memakai layer 3D.
    pub fn tool_env(&self) -> Vec<(String, String)> {
        let mut v = vec![];
        if let Ok(exe) = std::env::current_exe() {
            v.push(("OPUTMAZE_EXE".into(), exe.to_string_lossy().to_string()));
        }
        v.push(("OPUTMAZE_HOME".into(), crate::paths::home().to_string_lossy().to_string()));
        for (k, val) in [("OPUTMAZE_JOLTEON", &self.jolteon), ("OPUTMAZE_BONEDRY", &self.bonedry), ("OPUTMAZE_SCULTA", &self.sculta)] {
            if !val.trim().is_empty() {
                v.push((k.into(), val.trim().into()));
            }
        }
        // supaya Claude dan skrip bisa memanggil `oputmaze`, `sculta`, `bonedry`, `jolteon` langsung
        let mut dirs: Vec<std::path::PathBuf> = vec![];
        if let Ok(exe) = std::env::current_exe() {
            if let Some(d) = exe.parent() {
                dirs.push(d.to_path_buf());
            }
        }
        dirs.push(crate::paths::home().join("bin"));
        if let Some(p) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&p));
        }
        if let Ok(p) = std::env::join_paths(dirs) {
            v.push(("PATH".into(), p.to_string_lossy().to_string()));
        }
        v.push(("PYTHONIOENCODING".into(), "utf-8".into()));
        v.push(("PYTHONUTF8".into(), "1".into()));
        v
    }
}
