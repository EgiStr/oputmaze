//! Episode: folder berisi skrip adegan pycairo, kata narasi (JSON), dan audio narasi.
use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct EpConfig {
    /// Skrip adegan, relatif terhadap folder episode.
    pub script: String,
    pub words: String,
    pub audio: String,
    /// Folder tambahan untuk PYTHONPATH (relatif atau absolut), mis. folder brand.
    pub paths: Vec<String>,
    /// Argumen skrip untuk satu gambar diam. {tmp} {words} {t}
    pub still_args: Vec<String>,
    /// Argumen skrip untuk render penuh. {out} {words} {k} {n}
    pub render_args: Vec<String>,
    pub frame_pattern: String,
    pub title: String,
    pub notes: String,
}

impl Default for EpConfig {
    fn default() -> Self {
        Self {
            script: String::new(),
            words: String::new(),
            audio: String::new(),
            paths: vec![],
            still_args: ["--out", "{tmp}", "--words", "{words}", "--still", "{t}"].iter().map(|s| s.to_string()).collect(),
            render_args: ["--out", "{out}", "--words", "{words}", "--part", "{k}/{n}"].iter().map(|s| s.to_string()).collect(),
            frame_pattern: "f_%04d.png".into(),
            title: String::new(),
            notes: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Episode {
    pub root: PathBuf,
    pub cfg: EpConfig,
}

pub const CONFIG_NAME: &str = "oputmaze.json";

fn find_files(dir: &Path, depth: usize, pred: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut ents: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    ents.sort();
    for p in ents {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || name == "__pycache__" || name == "node_modules" || name == "render" || name == "frames" {
            continue;
        }
        if p.is_dir() {
            if depth > 0 {
                find_files(&p, depth - 1, pred, out);
            }
        } else if pred(&p) {
            out.push(p);
        }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn looks_like_scene_script(p: &Path) -> bool {
    std::fs::read_to_string(p).map(|s| s.contains("def draw_frame") || (s.contains("SCENES") && s.contains("cairo"))).unwrap_or(false)
}

impl Episode {
    pub fn open(root: &Path) -> Result<Self> {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let root = strip_unc(&root);
        if !root.is_dir() {
            return Err(anyhow!("folder tidak ditemukan: {}", root.display()));
        }
        let cfg_path = root.join(CONFIG_NAME);
        let mut cfg: EpConfig = if cfg_path.is_file() {
            serde_json::from_slice(&std::fs::read(&cfg_path)?).map_err(|e| anyhow!("{CONFIG_NAME} tidak valid: {e}"))?
        } else {
            EpConfig::default()
        };
        if cfg.script.is_empty() || !root.join(&cfg.script).is_file() {
            let mut c = vec![];
            find_files(&root, 3, &|p| p.extension().is_some_and(|e| e == "py"), &mut c);
            let pick = c
                .iter()
                .find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("_2d.py")) && looks_like_scene_script(p))
                .or_else(|| c.iter().find(|p| looks_like_scene_script(p)))
                .ok_or_else(|| anyhow!("tidak ada skrip adegan (.py dengan draw_frame) di {}", root.display()))?;
            cfg.script = rel(&root, pick);
        }
        if cfg.words.is_empty() || !root.join(&cfg.words).is_file() {
            let mut c = vec![];
            find_files(&root, 3, &|p| p.extension().is_some_and(|e| e == "json") && p.file_name().is_some_and(|n| n != CONFIG_NAME), &mut c);
            let score = |p: &PathBuf| {
                let n = p.file_name().unwrap().to_string_lossy().to_lowercase();
                let mut s = 0;
                if n.contains("words") { s += 10 }
                if n.contains("final") { s += 5 }
                if n.contains("v2") || n.contains("v3") { s += 2 }
                if p.to_string_lossy().contains("audio") { s += 1 }
                s
            };
            let mut c: Vec<_> = c.into_iter().filter(|p| is_words_json(p)).collect();
            c.sort_by_key(|p| -score(p));
            if let Some(p) = c.first() {
                cfg.words = rel(&root, p);
            }
        }
        if cfg.audio.is_empty() || !root.join(&cfg.audio).is_file() {
            let mut c = vec![];
            find_files(&root, 3, &|p| {
                p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "wav" | "mp3" | "m4a" | "flac" | "ogg"))
            }, &mut c);
            let score = |p: &PathBuf| {
                let n = p.file_name().unwrap().to_string_lossy().to_lowercase();
                let mut s = 0;
                if n.contains("narasi") || n.contains("narration") || n.contains("voice") { s += 10 }
                if n.contains("final") { s += 5 }
                if n.ends_with(".wav") { s += 1 }
                s
            };
            c.sort_by_key(|p| -score(p));
            if let Some(p) = c.first() {
                cfg.audio = rel(&root, p);
            }
        }
        if cfg.title.is_empty() {
            cfg.title = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        }
        let ep = Self { root, cfg };
        if !cfg_path.is_file() {
            let _ = ep.save_config();
        }
        Ok(ep)
    }

    pub fn save_config(&self) -> Result<()> {
        std::fs::write(self.root.join(CONFIG_NAME), serde_json::to_vec_pretty(&self.cfg)?)?;
        Ok(())
    }

    pub fn abs(&self, rel: &str) -> PathBuf {
        let p = PathBuf::from(rel);
        if p.is_absolute() { p } else { self.root.join(p) }
    }

    pub fn script(&self) -> PathBuf {
        self.abs(&self.cfg.script)
    }

    pub fn words(&self) -> Option<PathBuf> {
        (!self.cfg.words.is_empty()).then(|| self.abs(&self.cfg.words))
    }

    pub fn audio(&self) -> Option<PathBuf> {
        (!self.cfg.audio.is_empty()).then(|| self.abs(&self.cfg.audio)).filter(|p| p.is_file())
    }

    pub fn work_dir(&self) -> PathBuf {
        let d = self.root.join(".oputmaze");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    /// Folder PYTHONPATH: folder skrip, folder worker (untuk `import opm`), dan `paths` dari konfigurasi.
    pub fn python_paths(&self) -> Vec<String> {
        let mut v = vec![];
        if let Some(d) = self.script().parent() {
            v.push(d.to_string_lossy().to_string());
        }
        for p in &self.cfg.paths {
            v.push(self.abs(p).to_string_lossy().to_string());
        }
        v.push(crate::paths::worker_dir().to_string_lossy().to_string());
        v
    }

    /// Berkas yang diamankan di checkpoint: semua .py/.json/.sculta/.bd/.md milik episode (bukan aset besar).
    pub fn source_files(&self) -> Vec<PathBuf> {
        let mut c = vec![];
        find_files(&self.root, 4, &|p| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e, "py" | "json" | "sculta" | "bd" | "md" | "txt" | "toml" | "yaml" | "yml"))
                && std::fs::metadata(p).map(|m| m.len() < 2_000_000).unwrap_or(false)
        }, &mut c);
        c
    }
}

fn is_words_json(p: &Path) -> bool {
    let Ok(s) = std::fs::read_to_string(p) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return false };
    let arr = v.as_array().cloned().or_else(|| v.get("words").and_then(|w| w.as_array()).cloned());
    arr.and_then(|a| a.first().cloned()).is_some_and(|w| w.get("s").is_some() || w.get("start").is_some())
}

/// Windows: canonicalize memberi awalan \\?\ yang tidak disukai Python lama.
pub fn strip_unc(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(r) = s.strip_prefix(r"\\?\") {
        if !r.starts_with("UNC") {
            return PathBuf::from(r);
        }
    }
    p.to_path_buf()
}
