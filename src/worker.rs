//! Klien untuk worker Python (satu proses, JSON per baris).
use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use crate::episode::Episode;
use crate::settings::Settings;

pub enum WMsg {
    Ready(Value),
    Reply { id: u64, ok: bool, res: Value, err: String, ms: u64, img: Option<image::RgbaImage> },
    Exited(String),
}

pub struct Worker {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<WMsg>,
    next_id: u64,
    pub stderr: Arc<Mutex<VecDeque<String>>>,
}

pub fn python_env(ep: &Episode, st: &Settings) -> Vec<(String, String)> {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut pp = ep.python_paths();
    if let Ok(old) = std::env::var("PYTHONPATH") {
        if !old.is_empty() {
            pp.push(old);
        }
    }
    let mut env = st.tool_env();
    env.push(("PYTHONPATH".into(), pp.join(sep)));
    env.push(("OPUTMAZE_ROOT".into(), ep.root.to_string_lossy().to_string()));
    env
}

impl Worker {
    pub fn spawn(ep: &Episode, st: &Settings) -> Result<Self> {
        let script = crate::paths::worker_script();
        if !script.is_file() {
            return Err(anyhow!("worker tidak ditemukan: {}", script.display()));
        }
        let mut cmd = Command::new(st.python_cmd());
        cmd.arg("-u").arg(&script).current_dir(&ep.root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, v) in python_env(ep, st) {
            cmd.env(k, v);
        }
        crate::paths::no_window(&mut cmd);
        let mut child = cmd.spawn().with_context(|| format!("gagal menjalankan Python ({})", st.python_cmd()))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = channel();
        let errbuf = Arc::new(Mutex::new(VecDeque::new()));
        {
            let errbuf = errbuf.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let mut b = errbuf.lock().unwrap();
                    b.push_back(line);
                    while b.len() > 300 {
                        b.pop_front();
                    }
                }
            });
        }
        let errbuf2 = errbuf.clone();
        std::thread::spawn(move || reader(stdout, tx, errbuf2));
        Ok(Self { child, stdin, rx, next_id: 1, stderr: errbuf })
    }

    pub fn send(&mut self, mut v: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        v["id"] = json!(id);
        let line = serde_json::to_string(&v).unwrap() + "\n";
        let _ = self.stdin.write_all(line.as_bytes());
        let _ = self.stdin.flush();
        id
    }

    pub fn try_recv(&self) -> Option<WMsg> {
        self.rx.try_recv().ok()
    }

    /// Kirim dan tunggu balasan (dipakai mode CLI `check`).
    pub fn call(&mut self, v: Value, timeout_s: u64) -> Result<(Value, u64, Option<image::RgbaImage>)> {
        let id = self.send(v);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_s);
        loop {
            match self.rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(WMsg::Reply { id: rid, ok, res, err, ms, img }) if rid == id => {
                    return if ok { Ok((res, ms, img)) } else { Err(anyhow!("{err}")) };
                }
                Ok(WMsg::Exited(e)) => return Err(anyhow!("worker berhenti: {e}\n{}", self.stderr_tail(20))),
                Ok(_) => {}
                Err(_) => {}
            }
            if std::time::Instant::now() > deadline {
                return Err(anyhow!("worker tidak menjawab dalam {timeout_s} dtk\n{}", self.stderr_tail(20)));
            }
        }
    }

    pub fn wait_ready(&self, timeout_s: u64) -> Result<Value> {
        match self.rx.recv_timeout(std::time::Duration::from_secs(timeout_s)) {
            Ok(WMsg::Ready(v)) => Ok(v),
            Ok(WMsg::Exited(e)) => Err(anyhow!("worker berhenti: {e}\n{}", self.stderr_tail(20))),
            _ => Err(anyhow!("worker tidak siap\n{}", self.stderr_tail(20))),
        }
    }

    pub fn stderr_tail(&self, n: usize) -> String {
        let b = self.stderr.lock().unwrap();
        b.iter().rev().take(n).rev().cloned().collect::<Vec<_>>().join("\n")
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.kill();
    }
}

fn reader(stdout: std::process::ChildStdout, tx: Sender<WMsg>, errbuf: Arc<Mutex<VecDeque<String>>>) {
    let mut r = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) | Err(_) => {
                let tail = errbuf.lock().unwrap().iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n");
                let _ = tx.send(WMsg::Exited(tail));
                return;
            }
            Ok(_) => {}
        }
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        if v.get("ready").is_some() {
            let _ = tx.send(WMsg::Ready(v));
            continue;
        }
        let id = v["id"].as_u64().unwrap_or(0);
        let ok = v["ok"].as_bool().unwrap_or(false);
        let res = v.get("res").cloned().unwrap_or(Value::Null);
        let mut err = v["error"].as_str().unwrap_or("").to_string();
        if !ok {
            if let Some(t) = v["trace"].as_str() {
                err = format!("{err}\n{t}");
            }
        }
        let ms = v["ms"].as_u64().unwrap_or(0);
        // decode PNG di thread ini supaya UI tidak tersendat
        let img = res
            .get("png")
            .and_then(|p| p.as_str())
            .and_then(|p| {
                let r = image::open(p).ok().map(|i| i.to_rgba8());
                if res.get("ops").is_some() || p.contains("still_") {
                    let _ = std::fs::remove_file(p);
                }
                r
            });
        if tx.send(WMsg::Reply { id, ok, res, err, ms, img }).is_err() {
            return;
        }
    }
}
