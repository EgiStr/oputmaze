//! Render penuh: skrip episode dijalankan paralel (--part k/n), lalu ffmpeg menggabung frame + narasi.
use anyhow::{Context, Result, anyhow, bail};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use crate::episode::Episode;
use crate::settings::Settings;

pub enum Stage {
    Frames,
    Mux,
    Done(PathBuf),
    Failed(String),
}

pub struct RenderJob {
    pub frames_dir: PathBuf,
    pub out: PathBuf,
    pub total: usize,
    pub stage: Stage,
    parts: Vec<Child>,
    mux: Option<Child>,
    log_path: PathBuf,
    fps: f32,
    audio: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
    pattern: String,
    pub started: std::time::Instant,
}

impl RenderJob {
    pub fn start(ep: &Episode, st: &Settings, fps: f32, end: f32, out: PathBuf) -> Result<Self> {
        let frames_dir = ep.work_dir().join("render").join("frames");
        if frames_dir.is_dir() {
            for e in std::fs::read_dir(&frames_dir)?.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "png") {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        std::fs::create_dir_all(&frames_dir)?;
        let log_path = ep.work_dir().join("render").join("render.log");
        let words = ep.words().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let n = st.render_workers.max(1);
        let env = crate::worker::python_env(ep, st);
        let mut parts = vec![];
        for k in 0..n {
            let args: Vec<String> = ep
                .cfg
                .render_args
                .iter()
                .map(|a| {
                    a.replace("{out}", &frames_dir.to_string_lossy())
                        .replace("{words}", &words)
                        .replace("{k}", &k.to_string())
                        .replace("{n}", &n.to_string())
                })
                .collect();
            let log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path)?;
            let mut cmd = Command::new(st.python_cmd());
            cmd.arg(ep.script()).args(&args).current_dir(ep.script().parent().unwrap_or(&ep.root));
            for (a, b) in &env {
                cmd.env(a, b);
            }
            cmd.stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log));
            crate::paths::no_window(&mut cmd);
            parts.push(cmd.spawn().context("gagal menjalankan Python untuk render")?);
        }
        Ok(Self {
            total: (end * fps).floor().max(1.0) as usize,
            frames_dir,
            out,
            stage: Stage::Frames,
            parts,
            mux: None,
            log_path,
            fps,
            audio: ep.audio(),
            ffmpeg: st.ffmpeg_cmd(),
            pattern: ep.cfg.frame_pattern.clone(),
            started: std::time::Instant::now(),
        })
    }

    pub fn frames_done(&self) -> usize {
        std::fs::read_dir(&self.frames_dir).map(|r| r.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "png")).count()).unwrap_or(0)
    }

    pub fn log_tail(&self) -> String {
        let s = std::fs::read_to_string(&self.log_path).unwrap_or_default();
        let lines: Vec<&str> = s.lines().collect();
        lines[lines.len().saturating_sub(12)..].join("\n")
    }

    /// Panggil berkala. Mengembalikan true jika ada perubahan tahap.
    pub fn poll(&mut self) -> bool {
        match self.stage {
            Stage::Frames => {
                let mut all = true;
                for p in &mut self.parts {
                    match p.try_wait() {
                        Ok(Some(s)) if !s.success() => {
                            self.stage = Stage::Failed(format!("skrip gagal ({s}):\n{}", self.log_tail()));
                            self.kill();
                            return true;
                        }
                        Ok(Some(_)) => {}
                        _ => all = false,
                    }
                }
                if all {
                    match self.start_mux() {
                        Ok(()) => self.stage = Stage::Mux,
                        Err(e) => self.stage = Stage::Failed(format!("{e:#}")),
                    }
                    return true;
                }
                false
            }
            Stage::Mux => {
                if let Some(m) = &mut self.mux {
                    if let Ok(Some(s)) = m.try_wait() {
                        self.stage = if s.success() && self.out.is_file() {
                            Stage::Done(self.out.clone())
                        } else {
                            Stage::Failed(format!("ffmpeg gagal ({s}):\n{}", self.log_tail()))
                        };
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn start_mux(&mut self) -> Result<()> {
        let ff = self.ffmpeg.clone().ok_or_else(|| anyhow!("ffmpeg tidak ditemukan; frame ada di {}", self.frames_dir.display()))?;
        if self.frames_done() == 0 {
            bail!("tidak ada frame yang dihasilkan. Log:\n{}", self.log_tail());
        }
        if let Some(d) = self.out.parent() {
            std::fs::create_dir_all(d)?;
        }
        let log = std::fs::OpenOptions::new().create(true).append(true).open(&self.log_path)?;
        let mut cmd = Command::new(ff);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-framerate", &format!("{}", self.fps)]);
        cmd.arg("-i").arg(self.frames_dir.join(&self.pattern));
        if let Some(a) = &self.audio {
            cmd.arg("-i").arg(a);
        }
        cmd.args(["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
        if self.audio.is_some() {
            cmd.args(["-c:a", "aac", "-b:a", "192k", "-af", "loudnorm=I=-14:TP=-1.5:LRA=11", "-shortest"]);
        }
        cmd.arg(&self.out);
        cmd.stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log));
        crate::paths::no_window(&mut cmd);
        self.mux = Some(cmd.spawn().context("gagal menjalankan ffmpeg")?);
        Ok(())
    }

    pub fn kill(&mut self) {
        for p in &mut self.parts {
            let _ = p.kill();
        }
        if let Some(m) = &mut self.mux {
            let _ = m.kill();
        }
    }
}

impl Drop for RenderJob {
    fn drop(&mut self) {
        if matches!(self.stage, Stage::Frames | Stage::Mux) {
            self.kill();
        }
    }
}

/// Render tanpa GUI (perintah `oputmaze render`).
pub fn render_blocking(ep: &Episode, st: &Settings, fps: f32, end: f32, out: PathBuf) -> Result<PathBuf> {
    let mut job = RenderJob::start(ep, st, fps, end, out)?;
    let mut last = 0;
    loop {
        job.poll();
        match &job.stage {
            Stage::Done(p) => return Ok(p.clone()),
            Stage::Failed(e) => bail!("{e}"),
            _ => {}
        }
        let d = job.frames_done();
        if d != last && d % 30 == 0 {
            eprintln!("frame {d}/{}", job.total);
            last = d;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
