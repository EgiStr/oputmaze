//! Dependency checks and GUI-less CLI commands (`doctor`, `check`, `render`).
use anyhow::{Result, anyhow};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::settings::Settings;

pub const PENDING: &str = "Checking…";

fn run_ver(exe: &Path, args: &[&str]) -> Result<String> {
    let mut c = Command::new(exe);
    c.args(args);
    crate::paths::no_window(&mut c);
    let o = c.output()?;
    let s = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if !o.status.success() {
        return Err(anyhow!("{}", s.lines().last().unwrap_or("failed")));
    }
    Ok(s.lines().next().unwrap_or("").trim().to_string())
}

pub fn check(st: &Settings) -> Vec<(String, bool, String)> {
    let mut out = vec![];
    let py = st.python_cmd();
    match run_ver(Path::new(&py), &["-c", "import sys,cairo,PIL;print(sys.version.split()[0],'pycairo',cairo.version,'Pillow',PIL.__version__)"]) {
        Ok(v) => out.push(("Python + pycairo + Pillow".into(), true, format!("{py}: {v}"))),
        Err(e) => out.push(("Python + pycairo + Pillow".into(), false, format!("{py}: {e}. Install Python 3, then run: pip install pycairo pillow"))),
    }
    match crate::claude::version(st) {
        Ok(v) if !v.is_empty() => out.push(("Claude Code".into(), true, v)),
        _ => out.push(("Claude Code".into(), false, "the `claude` command was not found. Install Claude Code, then run `claude` once to sign in.".into())),
    }
    match st.ffmpeg_cmd() {
        Some(p) => match run_ver(&p, &["-version"]) {
            Ok(v) => out.push(("ffmpeg".into(), true, v)),
            Err(e) => out.push(("ffmpeg".into(), false, e.to_string())),
        },
        None => out.push(("ffmpeg".into(), false, "not found (needed to render video and analyze reference videos)".into())),
    }
    for (name, ov) in [("jolteon", &st.jolteon), ("bonedry", &st.bonedry)] {
        match crate::paths::find_tool(name, ov) {
            Some(p) => out.push((name.into(), true, p.display().to_string())),
            None => out.push((name.into(), false, "not found in bin/ or PATH (3D layers)".into())),
        }
    }
    match crate::paths::find_tool("sculta", &st.sculta) {
        Some(p) => out.push(("sculta".into(), true, p.display().to_string())),
        None => match which::which("npx") {
            Ok(p) => out.push(("sculta".into(), true, format!("via npx sculta-3d ({})", p.display()))),
            Err(_) => out.push(("sculta".into(), false, "no bin/sculta and no Node.js (npx)".into())),
        },
    }
    let w = crate::paths::worker_script();
    out.push(("oputmaze worker".into(), w.is_file(), w.display().to_string()));
    let pd = crate::claude::plugin_dir();
    out.push(("oputmaze skills".into(), pd.join("skills").is_dir(), pd.display().to_string()));
    out
}

pub fn install_skills() -> Result<usize> {
    let src = crate::claude::plugin_dir().join("skills");
    let home = directories::UserDirs::new().ok_or_else(|| anyhow!("home folder not found"))?.home_dir().to_path_buf();
    let dst = home.join(".claude").join("skills");
    let mut n = 0;
    for e in std::fs::read_dir(&src)?.flatten() {
        if e.path().is_dir() {
            let name = e.file_name();
            let to = dst.join(&name);
            std::fs::create_dir_all(&to)?;
            for f in std::fs::read_dir(e.path())?.flatten() {
                if f.path().is_file() {
                    std::fs::copy(f.path(), to.join(f.file_name()))?;
                }
            }
            n += 1;
        }
    }
    Ok(n)
}

/// `oputmaze check <episode>`: uji tanpa GUI, keluaran JSON.
pub fn check_episode(dir: &Path, out_png: Option<PathBuf>) -> Result<Value> {
    let st = Settings::load();
    let ep = crate::episode::Episode::open(dir)?;
    let mut w = crate::worker::Worker::spawn(&ep, &st)?;
    let ready = w.wait_ready(60)?;
    let (info, load_ms, _) = w.call(
        json!({"cmd": "load", "script": ep.script().to_string_lossy(), "words": ep.words().map(|p| p.to_string_lossy().to_string()),
               "root": ep.root.to_string_lossy(), "args": ep.cfg.still_args, "paths": ep.python_paths()}),
        120,
    )?;
    let end = info["end"].as_f64().unwrap_or(1.0);
    let t = (end * 0.4).max(0.0);
    let (still, still_ms, img) = w.call(json!({"cmd": "still", "t": t, "trace": true}), 120)?;
    let (iw, ih) = img.as_ref().map(|i| (i.width(), i.height())).unwrap_or((0, 0));
    if let (Some(p), Some(i)) = (&out_png, &img) {
        i.save(p)?;
    }
    let (pick, pick_ms, _) = w.call(json!({"cmd": "pick", "t": t, "x": iw as f64 / 2.0, "y": ih as f64 / 2.0}), 60)?;
    let (probe, _, _) = w.call(json!({"cmd": "probe"}), 60)?;
    let (comps, _, _) = w.call(json!({"cmd": "components"}), 60)?;
    Ok(json!({
        "episode": ep.root, "config": serde_json::to_value(&ep.cfg)?, "python": ready,
        "load_ms": load_ms, "scenes": info["scenes"].as_array().map(|a| a.len()), "words": info["words"].as_array().map(|a| a.len()), "end": end,
        "still": {"t": t, "ms": still_ms, "w": iw, "h": ih, "ops": still["ops"].as_array().map(|a| a.len())},
        "pick": {"ms": pick_ms, "top": pick["hits"].get(0).map(|h| json!({"label": h["label"], "file": h["frames"].get(1).or(h["frames"].get(0)).map(|f| format!("{}:{}", f["file"].as_str().unwrap_or(""), f["line"]))}))},
        "cameras": probe["cameras"].as_array().map(|a| a.len()), "overlays": probe["overlays"].as_array().map(|a| a.len()),
        "components": comps["components"].as_array().map(|a| a.iter().map(|c| c["name"].clone()).collect::<Vec<_>>()),
        "tools": check(&st).into_iter().map(|(n, ok, d)| json!({"name": n, "ok": ok, "detail": d})).collect::<Vec<_>>(),
    }))
}
