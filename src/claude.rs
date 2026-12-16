//! Claude Code tanpa kepala: oputmaze menjalankan `claude` milik pengguna (tidak diubah,
//! tidak menyentuh kredensial) dengan stream-json di stdin/stdout.
use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};

use crate::settings::Settings;

pub const ALLOWED_TOOLS: &[&str] = &[
    "Read", "Edit", "Write", "MultiEdit", "Glob", "Grep", "TodoWrite", "Skill",
    "Bash(python:*)", "Bash(python3:*)", "Bash(py:*)", "Bash(ffmpeg:*)", "Bash(ffprobe:*)",
    "Bash(oputmaze:*)", "Bash(npx -y -p sculta-3d:*)", "Bash(sculta:*)", "Bash(bonedry:*)", "Bash(jolteon:*)",
    "Bash(ls:*)", "Bash(dir:*)", "Bash(cat:*)", "Bash(type:*)", "Bash(mkdir:*)",
];

pub const SYSTEM_PROMPT: &str = r#"Kamu bekerja di dalam oputmaze, editor video AI-first. Manusia menonton dan mengarahkan; kamu yang mengubah video dengan menyunting kode adegan.

Aturan kerja:
- Video dibuat oleh skrip adegan pycairo milik episode (lihat [Konteks oputmaze] di tiap pesan: skrip, kata narasi, dan pilihan layer dengan file:baris).
- Ubah sesedikit mungkin dan tepat di baris yang disebut konteks. Jangan menulis ulang berkas utuh.
- Waktu selalu ikut kata narasi: pakai S(i) / Wd(i, "kata") / K.word(...), bukan detik mentah, kecuali skrip memang memakai detik.
- Setelah menyunting, cek hasil dengan merender gambar diam: python <skrip> --out .oputmaze/qa --words <kata> --still <t...>, lalu Read PNG-nya dan periksa sendiri (teks terpotong, objek keluar bingkai, tabrakan dengan teks takarir).
- Layer 3D: pakai opm.model3d(c, "3d/nama.sculta", x, y, w, h, az=, el=, anim=t) dari modul opm; model dibuat dengan Sculta (.sculta) atau BoneDry (.bd untuk rig/animasi). Cek model: oputmaze render3d --in 3d/x.sculta --out .oputmaze/qa/x.png --t 0.
- Video referensi: baca referensi/<id>/resep.json dan analisis.md. Tiru ritme, kamera, komposisi, dan warna dengan aset buatan sendiri. Jangan menyalin karya, karakter, logo, atau rekaman orang lain.
- Jawab singkat dalam bahasa Indonesia: apa yang diubah (file:baris) dan apa yang perlu dilihat manusia di monitor.
- oputmaze memuat ulang pratinjau otomatis setelah giliranmu selesai; checkpoint sudah dibuat sebelum giliranmu."#;

#[derive(Debug, Clone)]
pub enum CEvent {
    Init { session_id: String, model: String },
    TextDelta(String),
    AssistantText(String),
    ToolUse { name: String, summary: String },
    ToolResult { is_error: bool, text: String },
    Result { ok: bool, text: String, cost: f64, session_id: String, turns: u64, ms: u64 },
    Stderr(String),
    Exited(String),
}

pub struct ClaudeProc {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<CEvent>,
}

pub fn plugin_dir() -> PathBuf {
    crate::paths::home().join("plugin")
}

pub fn build_command(st: &Settings, cwd: &Path, resume: Option<&str>, extra_dirs: &[PathBuf]) -> Result<Command> {
    let exe = st.claude_cmd().ok_or_else(|| anyhow!("Claude Code (perintah `claude`) tidak ditemukan. Pasang Claude Code lalu masuk sekali lewat terminal."))?;
    let mut cmd = Command::new(exe);
    cmd.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
    cmd.args(["--permission-mode", if st.permission_mode.is_empty() { "acceptEdits" } else { &st.permission_mode }]);
    cmd.arg("--allowedTools").arg(ALLOWED_TOOLS.join(","));
    cmd.arg("--append-system-prompt").arg(SYSTEM_PROMPT);
    if st.use_plugin_dir && plugin_dir().is_dir() {
        cmd.arg("--plugin-dir").arg(plugin_dir());
    }
    for d in extra_dirs {
        cmd.arg("--add-dir").arg(d);
    }
    if !st.claude_model.trim().is_empty() {
        cmd.args(["--model", st.claude_model.trim()]);
    }
    if let Some(r) = resume {
        cmd.args(["--resume", r]);
    }
    cmd.current_dir(cwd);
    for (k, v) in st.tool_env() {
        cmd.env(k, v);
    }
    Ok(cmd)
}

fn summarize_input(name: &str, input: &Value) -> String {
    let s = |k: &str| input.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let short = |x: String| if x.chars().count() > 140 { format!("{}…", x.chars().take(140).collect::<String>()) } else { x };
    match name {
        "Read" | "Write" | "Edit" | "MultiEdit" => s("file_path"),
        "Bash" => short(s("command")),
        "Glob" | "Grep" => s("pattern"),
        "Skill" => s("skill"),
        "TodoWrite" => "daftar tugas".into(),
        _ => short(input.to_string()),
    }
}

impl ClaudeProc {
    pub fn spawn(st: &Settings, cwd: &Path, resume: Option<&str>, extra_dirs: &[PathBuf]) -> Result<Self> {
        let mut cmd = build_command(st, cwd, resume, extra_dirs)?;
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::paths::no_window(&mut cmd);
        let mut child = cmd.spawn().context("gagal menjalankan claude")?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = channel();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    let _ = tx2.send(CEvent::Stderr(line));
                }
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    if !line.trim().is_empty() {
                        let _ = tx.send(CEvent::Stderr(line));
                    }
                    continue;
                };
                for ev in parse_event(&v) {
                    if tx.send(ev).is_err() {
                        return;
                    }
                }
            }
            let _ = tx.send(CEvent::Exited("proses claude selesai".into()));
        });
        Ok(Self { child, stdin, rx })
    }

    pub fn send_user(&mut self, text: &str) -> Result<()> {
        let msg = json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
        let line = serde_json::to_string(&msg)? + "\n";
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.flush()?;
        Ok(())
    }

    pub fn try_recv(&self) -> Option<CEvent> {
        self.rx.try_recv().ok()
    }

    pub fn recv_timeout(&self, d: std::time::Duration) -> Option<CEvent> {
        self.rx.recv_timeout(d).ok()
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for ClaudeProc {
    fn drop(&mut self) {
        self.kill();
    }
}

pub fn parse_event(v: &Value) -> Vec<CEvent> {
    let mut out = vec![];
    match v["type"].as_str().unwrap_or("") {
        "system" => {
            if v["subtype"] == "init" {
                out.push(CEvent::Init {
                    session_id: v["session_id"].as_str().unwrap_or("").into(),
                    model: v["model"].as_str().unwrap_or("").into(),
                });
            }
        }
        "stream_event" => {
            let e = &v["event"];
            if e["type"] == "content_block_delta" && e["delta"]["type"] == "text_delta" {
                if let Some(t) = e["delta"]["text"].as_str() {
                    out.push(CEvent::TextDelta(t.into()));
                }
            }
        }
        "assistant" => {
            if let Some(arr) = v["message"]["content"].as_array() {
                for b in arr {
                    match b["type"].as_str() {
                        Some("text") => out.push(CEvent::AssistantText(b["text"].as_str().unwrap_or("").into())),
                        Some("tool_use") => {
                            let name = b["name"].as_str().unwrap_or("?").to_string();
                            let summary = summarize_input(&name, &b["input"]);
                            out.push(CEvent::ToolUse { name, summary });
                        }
                        _ => {}
                    }
                }
            }
        }
        "user" => {
            if let Some(arr) = v["message"]["content"].as_array() {
                for b in arr {
                    if b["type"] == "tool_result" {
                        let text = match &b["content"] {
                            Value::String(s) => s.clone(),
                            Value::Array(a) => a.iter().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join("\n"),
                            _ => String::new(),
                        };
                        out.push(CEvent::ToolResult { is_error: b["is_error"].as_bool().unwrap_or(false), text });
                    }
                }
            }
        }
        "result" => {
            let ok = !v["is_error"].as_bool().unwrap_or(false) && v["subtype"].as_str().unwrap_or("success") == "success";
            out.push(CEvent::Result {
                ok,
                text: v["result"].as_str().unwrap_or("").into(),
                cost: v["total_cost_usd"].as_f64().unwrap_or(0.0),
                session_id: v["session_id"].as_str().unwrap_or("").into(),
                turns: v["num_turns"].as_u64().unwrap_or(0),
                ms: v["duration_ms"].as_u64().unwrap_or(0),
            });
        }
        _ => {}
    }
    out
}

/// `claude --version` untuk cek ketergantungan.
pub fn version(st: &Settings) -> Result<String> {
    let exe = st.claude_cmd().ok_or_else(|| anyhow!("tidak ditemukan"))?;
    let mut c = Command::new(exe);
    c.arg("--version");
    crate::paths::no_window(&mut c);
    let o = c.output()?;
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}
