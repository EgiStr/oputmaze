//! Antarmuka oputmaze (egui): monitor, timeline, lapisan/komponen, panel Claude.
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use crate::audio::{self, Audio};
use crate::claude::{CEvent, ClaudeProc};
use crate::episode::Episode;
use crate::model::*;
use crate::render::{RenderJob, Stage};
use crate::settings::Settings;
use crate::worker::{WMsg, Worker};

use crate::chat_ui::{self, Chat, Suggestion};
use crate::theme::{self, ACCENT, ACCENT2, BG0, BG1, BG2, ERR, MUTED, OK};

const QUICK_ACTIONS: [(&str, &str); 6] = [
    ("Swap illustration", "Replace the illustration in the selection with: "),
    ("Shift timing", "Shift the timing of the selection so it lines up with the narration words: "),
    ("Camera move", "Change the camera movement in this scene: "),
    ("Rethink scene", "Change the concept of this scene to: "),
    ("Make it 3D", "Build a 3D version of the selection (Sculta model in 3d/, layer opm.model3d): "),
    ("Check frame", "Check the frame around the playhead (render a still and look at it): is any text clipped, any object outside the frame, or anything colliding with the captions? Fix what is wrong."),
];

const SUGGESTIONS: [Suggestion; 4] = [
    Suggestion { title: "Check this frame", desc: "Look for clipped text, off-frame objects and caption collisions.", prompt: "Check the frame around the playhead (render a still and look at it): is any text clipped, any object outside the frame, or anything colliding with the captions? Fix what is wrong." },
    Suggestion { title: "Tighten the timing", desc: "Line scene changes up with the narration words.", prompt: "Review the scene timing against the narration words and shift any scene that starts too early or too late. Explain what you changed." },
    Suggestion { title: "Improve the camera", desc: "Smoother moves and better framing for the current scene.", prompt: "Improve the camera movement in the scene at the playhead: smoother easing, better framing, subtle push-in. Keep it consistent with the other scenes." },
    Suggestion { title: "Explain this scene", desc: "A plain-language walkthrough of how it is built.", prompt: "Explain in plain language how the scene at the playhead is built, and which file and lines control what I see." },
];

fn layer_color(name: &str) -> Color32 {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    egui::ecolor::Hsva::new((h % 360) as f32 / 360.0, 0.5, 0.78, 1.0).into()
}

#[derive(Clone, Debug)]
enum Req {
    Load,
    Still { t: f32, trace: bool },
    Pick { t: f32, x: f32, y: f32 },
    Probe,
    Comps,
    Solo(String),
    Layers { i: usize, epoch: u32 },
}


struct Checkpoint {
    dir: PathBuf,
    label: String,
}

enum DragKind {
    SceneStart(usize),
    CamKey(usize, usize),
    Overlay(usize),
}

struct Drag {
    kind: DragKind,
    orig: f32,
    cur: f32,
}

enum BgMsg {
    Wave(Vec<f32>, f32),
    Doctor(Vec<(String, bool, String)>),
    Model3d { key: String, png: Option<PathBuf>, info: String, err: Option<String> },
    RefDone { dir: PathBuf, log: String, ok: bool },
}

#[derive(PartialEq, Clone, Copy)]
enum RightTab {
    Claude,
    Lapisan,
    Perubahan,
}

pub struct OpmApp {
    st: Settings,
    ep: Option<Episode>,
    worker: Option<Worker>,
    pending: HashMap<u64, Req>,
    info: Option<Info>,
    probe: Probe,
    comps: Vec<Comp>,
    load_error: Option<String>,
    worker_error: Option<String>,

    t: f32,
    playing: bool,
    play_anchor: Option<(Instant, f32)>,
    still_inflight: bool,
    shown_t: f32,
    frame_tex: Option<egui::TextureHandle>,
    frame_img: Option<image::RgbaImage>,
    frame_ops: Vec<Op>,
    frame_ops_t: f32,
    frame_stacks: HashMap<String, Value>,
    last_still_ms: u64,
    dirty_still: bool,
    layer_rows: Vec<LayerRow>,
    layer_idx: HashMap<String, usize>,
    layer_times: Vec<f32>,
    layer_next: usize,
    layer_gen: u32,
    layers_inflight: bool,
    layer_sel: Option<String>,
    layer_hover: Option<String>,
    layers_all: bool,
    sec_overview: bool,
    sec_layers: bool,
    grp_collapsed: HashSet<String>,

    hover_op: Option<usize>,
    pick_hits: Vec<Hit>,
    pick_at: Option<(f32, f32, f32)>,

    basket: Vec<Ctx>,
    proposals: Vec<Proposal>,
    crop_n: usize,

    solo_tex: HashMap<String, egui::TextureHandle>,
    solo_queue: VecDeque<String>,
    solo_inflight: bool,

    claude: Option<ClaudeProc>,
    session_id: Option<String>,
    claude_model: String,
    chat: Vec<Chat>,
    live_text: String,
    busy: bool,
    turn_started: Option<Instant>,
    input: String,
    checkpoints: Vec<Checkpoint>,
    last_diff: Vec<(String, String)>,
    claude_stderr: VecDeque<String>,

    render: Option<RenderJob>,
    render_msg: String,

    audio: Option<Audio>,
    wave: Vec<f32>,
    wave_bins_per_sec: f32,

    zoom: f32,
    drag: Option<Drag>,
    right_tab: RightTab,

    bg_tx: std::sync::mpsc::Sender<BgMsg>,
    bg_rx: Receiver<BgMsg>,

    show_settings: bool,
    show_doctor: bool,
    doctor: Vec<(String, bool, String)>,
    show_3d: bool,
    m3d_files: Vec<String>,
    m3d_sel: Option<String>,
    m3d_az: f32,
    m3d_el: f32,
    m3d_t: f32,
    m3d_tex: Option<egui::TextureHandle>,
    m3d_info: String,
    m3d_busy: bool,
    m3d_err: Option<String>,
    show_ref: bool,
    ref_path: String,
    ref_busy: bool,
    ref_log: String,
    ref_dirs: Vec<String>,
    ref_sel: Option<String>,
    ref_tex: Option<(String, egui::TextureHandle)>,
    show_render: bool,
    show_diff: bool,
    status: String,
    first_frame: bool,
}

fn fmt_t(t: f32) -> String {
    let m = (t / 60.0).floor();
    format!("{:02}:{:05.2}", m as i32, t - m * 60.0)
}

fn copy_tree_files(files: &[PathBuf], root: &Path, dst: &Path) -> std::io::Result<usize> {
    let mut n = 0;
    for f in files {
        let rel = f.strip_prefix(root).unwrap_or(f);
        if rel.components().any(|c| c.as_os_str() == ".oputmaze") {
            continue;
        }
        let d = dst.join(rel);
        if let Some(p) = d.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(f, &d)?;
        n += 1;
    }
    Ok(n)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
}

pub fn open_path(p: &Path) {
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(p);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(p);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(p);
        c
    };
    let _ = c.spawn();
}

fn setup_style(ctx: &egui::Context) {
    theme::install(ctx);
}

impl OpmApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> Self {
        setup_style(&cc.egui_ctx);
        let st = Settings::load();
        if (st.ui_scale - 1.0).abs() > 0.01 {
            cc.egui_ctx.set_zoom_factor(st.ui_scale);
        }
        let (bg_tx, bg_rx) = channel();
        let mut app = Self {
            st,
            ep: None,
            worker: None,
            pending: HashMap::new(),
            info: None,
            probe: Probe::default(),
            comps: vec![],
            load_error: None,
            worker_error: None,
            t: 0.0,
            playing: false,
            play_anchor: None,
            still_inflight: false,
            shown_t: -1.0,
            frame_tex: None,
            frame_img: None,
            frame_ops: vec![],
            frame_ops_t: -1.0,
            frame_stacks: HashMap::new(),
            last_still_ms: 0,
            dirty_still: true,
            layer_rows: vec![],
            layer_idx: HashMap::new(),
            layer_times: vec![],
            layer_next: 0,
            layer_gen: 0,
            layers_inflight: false,
            layer_sel: None,
            layer_hover: None,
            layers_all: false,
            sec_overview: true,
            sec_layers: true,
            grp_collapsed: HashSet::from(["Global (outside scenes)".to_string()]),
            hover_op: None,
            pick_hits: vec![],
            pick_at: None,
            basket: vec![],
            proposals: vec![],
            crop_n: 0,
            solo_tex: HashMap::new(),
            solo_queue: VecDeque::new(),
            solo_inflight: false,
            claude: None,
            session_id: None,
            claude_model: String::new(),
            chat: vec![],
            live_text: String::new(),
            busy: false,
            turn_started: None,
            input: String::new(),
            checkpoints: vec![],
            last_diff: vec![],
            claude_stderr: VecDeque::new(),
            render: None,
            render_msg: String::new(),
            audio: None,
            wave: vec![],
            wave_bins_per_sec: 50.0,
            zoom: 1.0,
            drag: None,
            right_tab: RightTab::Claude,
            bg_tx,
            bg_rx,
            show_settings: false,
            show_doctor: false,
            doctor: vec![],
            show_3d: false,
            m3d_files: vec![],
            m3d_sel: None,
            m3d_az: 32.0,
            m3d_el: 18.0,
            m3d_t: 0.0,
            m3d_tex: None,
            m3d_info: String::new(),
            m3d_busy: false,
            m3d_err: None,
            show_ref: false,
            ref_path: String::new(),
            ref_busy: false,
            ref_log: String::new(),
            ref_dirs: vec![],
            ref_sel: None,
            ref_tex: None,
            show_render: false,
            show_diff: false,
            status: String::new(),
            first_frame: true,
        };
        let target = open.or_else(|| app.st.recent.first().map(PathBuf::from).filter(|p| p.is_dir()));
        if let Some(p) = target {
            app.open_episode(&p);
        }
        app
    }

    // ------------------------------------------------------------ episode & worker
    fn open_episode(&mut self, p: &Path) {
        self.stop_play();
        self.claude = None;
        self.session_id = None;
        self.chat.clear();
        self.basket.clear();
        self.proposals.clear();
        self.checkpoints.clear();
        self.frame_tex = None;
        self.frame_img = None;
        self.frame_ops.clear();
        self.info = None;
        self.comps.clear();
        self.solo_tex.clear();
        self.probe = Probe::default();
        self.wave.clear();
        match Episode::open(p) {
            Ok(ep) => {
                self.st.push_recent(&ep.root.to_string_lossy());
                self.st.save();
                self.load_error = None;
                if let Some(a) = ep.audio() {
                    self.audio = Some(Audio::new(&a));
                    let tx = self.bg_tx.clone();
                    let bps = self.wave_bins_per_sec;
                    std::thread::spawn(move || {
                        if let Some((w, d)) = audio::waveform(&a, bps) {
                            let _ = tx.send(BgMsg::Wave(w, d));
                        }
                    });
                } else {
                    self.audio = None;
                }
                self.load_checkpoints(&ep);
                self.ep = Some(ep);
                self.restart_worker();
                self.scan_3d();
                self.scan_refs();
            }
            Err(e) => {
                self.load_error = Some(format!("{e:#}"));
                self.ep = None;
                self.worker = None;
            }
        }
    }

    fn restart_worker(&mut self) {
        self.worker = None;
        self.pending.clear();
        self.still_inflight = false;
        self.solo_inflight = false;
        let Some(ep) = &self.ep else { return };
        match Worker::spawn(ep, &self.st) {
            Ok(w) => {
                self.worker = Some(w);
                self.worker_error = None;
                self.send_load();
            }
            Err(e) => self.worker_error = Some(format!("{e:#}")),
        }
    }

    fn send_load(&mut self) {
        let Some(ep) = &self.ep else { return };
        let msg = json!({
            "cmd": "load",
            "script": ep.script().to_string_lossy(),
            "words": ep.words().map(|p| p.to_string_lossy().to_string()),
            "root": ep.root.to_string_lossy(),
            "args": ep.cfg.still_args,
            "paths": ep.python_paths(),
        });
        self.layer_gen += 1;
        self.layer_times.clear();
        self.layer_next = 0;
        self.layers_inflight = false;
        self.send(msg, Req::Load);
        self.status = "Loading episode…".into();
    }

    fn send(&mut self, v: Value, r: Req) {
        if let Some(w) = &mut self.worker {
            let id = w.send(v);
            self.pending.insert(id, r);
        }
    }

    fn reload(&mut self) {
        // modul skrip dibersihkan oleh worker pada perintah load
        self.frame_ops.clear();
        self.solo_tex.clear();
        if self.worker.is_none() {
            self.restart_worker();
        } else {
            self.send_load();
        }
    }

    fn request_still(&mut self) {
        if self.still_inflight || self.worker.is_none() || self.info.is_none() {
            return;
        }
        let trace = !self.playing && self.st.trace_hover;
        let t = self.t;
        self.send(json!({"cmd": "still", "t": t, "trace": trace}), Req::Still { t, trace });
        self.still_inflight = true;
        self.dirty_still = false;
    }

    fn pump_worker(&mut self, ctx: &egui::Context) {
        let mut msgs = vec![];
        if let Some(w) = &self.worker {
            while let Some(m) = w.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            match m {
                WMsg::Ready(_) => {}
                WMsg::Exited(e) => {
                    self.worker_error = Some(format!("The Python worker stopped.\n{e}"));
                    self.worker = None;
                    self.pending.clear();
                    self.still_inflight = false;
                }
                WMsg::Reply { id, ok, res, err, ms, img } => {
                    let Some(req) = self.pending.remove(&id) else { continue };
                    if !ok {
                        if matches!(req, Req::Layers { .. }) {
                            self.layers_inflight = false;
                            self.layer_times.clear();
                            self.layer_next = 0;
                            continue;
                        }
                        match req {
                            Req::Still { .. } => self.still_inflight = false,
                            Req::Solo(n) => {
                                self.solo_inflight = false;
                                self.solo_tex.remove(&n);
                            }
                            _ => {}
                        }
                        self.worker_error = Some(err);
                        continue;
                    }
                    self.handle_reply(ctx, req, res, ms, img);
                }
            }
        }
    }

    fn handle_reply(&mut self, ctx: &egui::Context, req: Req, res: Value, ms: u64, img: Option<image::RgbaImage>) {
        match req {
            Req::Load => {
                match serde_json::from_value::<Info>(res) {
                    Ok(info) => {
                        self.status = format!("Episode loaded ({ms} ms): {} scenes, {:.1} s", info.scenes.len(), info.end);
                        if self.t > info.end {
                            self.t = 0.0;
                        }
                        let step = (info.end / 80.0).max(0.2);
                        self.layer_times = (0..).map(|k| k as f32 * step).take_while(|t| *t < info.end).collect();
                        self.layer_rows.clear();
                        self.layer_idx.clear();
                        self.layer_sel = None;
                        self.layer_next = 0;
                        self.info = Some(info);
                        self.worker_error = None;
                    }
                    Err(e) => self.worker_error = Some(format!("Could not read episode info: {e}")),
                }
                self.dirty_still = true;
                self.send(json!({"cmd": "probe"}), Req::Probe);
                self.send(json!({"cmd": "components"}), Req::Comps);
            }
            Req::Still { t, trace } => {
                self.still_inflight = false;
                self.last_still_ms = ms;
                if let Some(im) = img {
                    let size = [im.width() as usize, im.height() as usize];
                    let ci = egui::ColorImage::from_rgba_unmultiplied(size, im.as_raw());
                    match &mut self.frame_tex {
                        Some(tex) => tex.set(ci, egui::TextureOptions::LINEAR),
                        None => self.frame_tex = Some(ctx.load_texture("frame", ci, egui::TextureOptions::LINEAR)),
                    }
                    self.frame_img = Some(im);
                    self.shown_t = t;
                }
                if trace {
                    self.frame_ops = serde_json::from_value(res["ops"].clone()).unwrap_or_default();
                    self.frame_stacks = res["stacks"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
                    self.frame_ops_t = t;
                } else {
                    self.frame_ops.clear();
                }
                if (t - self.t).abs() > 1e-4 {
                    self.dirty_still = true;
                }
            }
            Req::Pick { t, x, y } => {
                let hits: Vec<Hit> = serde_json::from_value(res["hits"].clone()).unwrap_or_default();
                self.pick_at = Some((t, x, y));
                if let Some(h) = hits.first().cloned() {
                    self.add_hit(&h, t);
                    self.status = format!("Selected: {} — {} candidate layers at this point", h.label, hits.len());
                } else {
                    self.status = "No layer at that point".into();
                }
                self.pick_hits = hits;
            }
            Req::Layers { i, epoch } => {
                if epoch != self.layer_gen {
                    return;
                }
                self.layers_inflight = false;
                self.layer_next = i + 1;
                let items: Vec<LayerItem> = serde_json::from_value(res["items"].clone()).unwrap_or_default();
                for it in items {
                    let ix = match self.layer_idx.get(&it.key) {
                        Some(ix) => *ix,
                        None => {
                            self.layer_rows.push(LayerRow { item: it.clone(), samples: vec![] });
                            self.layer_idx.insert(it.key.clone(), self.layer_rows.len() - 1);
                            self.layer_rows.len() - 1
                        }
                    };
                    self.layer_rows[ix].samples.push((i, it.bbox));
                }
            }
            Req::Probe => {
                self.probe = serde_json::from_value(res).unwrap_or_default();
            }
            Req::Comps => {
                self.comps = serde_json::from_value(res["components"].clone()).unwrap_or_default();
                self.solo_queue = self.comps.iter().map(|c| c.name.clone()).collect();
            }
            Req::Solo(name) => {
                self.solo_inflight = false;
                if let Some(im) = img {
                    let ci = egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
                    self.solo_tex.insert(name.clone(), ctx.load_texture(format!("solo_{name}"), ci, egui::TextureOptions::LINEAR));
                }
            }
        }
    }

    fn add_hit(&mut self, h: &Hit, t: f32) {
        let crop = self.save_crop(h.bbox);
        let c = Ctx::Layer { label: h.label.clone(), t, bbox: h.bbox, scene: h.scene_name(), frames: h.frames.clone(), crop };
        self.add_ctx(c);
    }

    fn save_crop(&mut self, bb: [f32; 4]) -> Option<String> {
        let ep = self.ep.as_ref()?;
        let im = self.frame_img.as_ref()?;
        let pad = 24.0;
        let x0 = (bb[0] - pad).max(0.0) as u32;
        let y0 = (bb[1] - pad).max(0.0) as u32;
        let x1 = ((bb[2] + pad) as u32).min(im.width());
        let y1 = ((bb[3] + pad) as u32).min(im.height());
        if x1 <= x0 + 2 || y1 <= y0 + 2 {
            return None;
        }
        let sub = image::imageops::crop_imm(im, x0, y0, x1 - x0, y1 - y0).to_image();
        let dir = ep.work_dir().join("context");
        let _ = std::fs::create_dir_all(&dir);
        self.crop_n += 1;
        let name = format!("sel_{:03}.png", self.crop_n);
        sub.save(dir.join(&name)).ok()?;
        Some(format!(".oputmaze/context/{name}"))
    }

    fn add_ctx(&mut self, c: Ctx) {
        if !self.basket.iter().any(|x| x.same(&c)) {
            self.basket.push(c);
        }
        self.right_tab = RightTab::Claude;
    }

    fn pump_solo(&mut self) {
        if self.solo_inflight || self.worker.is_none() || self.still_inflight || self.playing {
            return;
        }
        while let Some(n) = self.solo_queue.pop_front() {
            if self.solo_tex.contains_key(&n) {
                continue;
            }
            let t = self.t.max(1.0);
            self.send(json!({"cmd": "solo", "name": n, "t": t}), Req::Solo(n));
            self.solo_inflight = true;
            break;
        }
    }

    // ------------------------------------------------------------ playback
    fn toggle_play(&mut self) {
        if self.playing {
            self.stop_play();
        } else {
            let end = self.info.as_ref().map(|i| i.end).unwrap_or(0.0);
            if self.t >= end - 0.05 {
                self.t = 0.0;
            }
            self.playing = true;
            self.play_anchor = Some((Instant::now(), self.t));
            if let Some(a) = &mut self.audio {
                a.play_from(self.t);
            }
        }
    }

    fn stop_play(&mut self) {
        self.playing = false;
        self.play_anchor = None;
        if let Some(a) = &mut self.audio {
            a.stop();
        }
        self.dirty_still = true;
    }

    fn seek(&mut self, t: f32) {
        let end = self.info.as_ref().map(|i| i.end).unwrap_or(0.0);
        self.t = t.clamp(0.0, end.max(0.0));
        if self.playing {
            self.play_anchor = Some((Instant::now(), self.t));
            if let Some(a) = &mut self.audio {
                a.play_from(self.t);
            }
        }
        self.dirty_still = true;
    }

    // ------------------------------------------------------------ Claude
    fn load_checkpoints(&mut self, ep: &Episode) {
        self.checkpoints.clear();
        let d = ep.work_dir().join("checkpoints");
        if let Ok(rd) = std::fs::read_dir(&d) {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            v.sort();
            for p in v {
                let label = std::fs::read_to_string(p.join("label.txt")).unwrap_or_else(|_| p.file_name().unwrap().to_string_lossy().to_string());
                self.checkpoints.push(Checkpoint { dir: p, label });
            }
        }
    }

    fn make_checkpoint(&mut self, label: &str) -> Option<PathBuf> {
        let ep = self.ep.as_ref()?;
        let n = self.checkpoints.len() + 1;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let dir = ep.work_dir().join("checkpoints").join(format!("{n:03}-{stamp}"));
        let files = ep.source_files();
        if copy_tree_files(&files, &ep.root, &dir.join("files")).is_err() {
            return None;
        }
        let short: String = label.chars().take(60).collect();
        let _ = std::fs::write(dir.join("label.txt"), format!("#{n} {short}"));
        self.checkpoints.push(Checkpoint { dir: dir.clone(), label: format!("#{n} {short}") });
        Some(dir)
    }

    fn restore_checkpoint(&mut self, i: usize) {
        let Some(ep) = self.ep.clone() else { return };
        let Some(cp) = self.checkpoints.get(i) else { return };
        let src = cp.dir.join("files");
        let mut files = vec![];
        walk(&src, &mut files);
        let mut n = 0;
        for f in files {
            if let Ok(rel) = f.strip_prefix(&src) {
                let dst = ep.root.join(rel);
                if let Some(p) = dst.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if std::fs::copy(&f, &dst).is_ok() {
                    n += 1;
                }
            }
        }
        let label = cp.label.clone();
        self.chat.push(Chat::System(format!("Restored checkpoint {label} ({n} files).")));
        self.reload();
    }

    fn diff_with_last_checkpoint(&mut self) -> Vec<(String, usize, usize)> {
        let mut out = vec![];
        self.last_diff.clear();
        let (Some(ep), Some(cp)) = (self.ep.clone(), self.checkpoints.last()) else { return out };
        let base = cp.dir.join("files");
        let mut seen = std::collections::HashSet::new();
        for f in ep.source_files() {
            let Ok(rel) = f.strip_prefix(&ep.root) else { continue };
            if rel.components().any(|c| c.as_os_str() == ".oputmaze") {
                continue;
            }
            seen.insert(rel.to_path_buf());
            let new = std::fs::read_to_string(&f).unwrap_or_default();
            let old = std::fs::read_to_string(base.join(rel)).unwrap_or_default();
            if new == old {
                continue;
            }
            let d = similar::TextDiff::from_lines(&old, &new);
            let (mut a, mut r) = (0, 0);
            for ch in d.iter_all_changes() {
                match ch.tag() {
                    similar::ChangeTag::Insert => a += 1,
                    similar::ChangeTag::Delete => r += 1,
                    _ => {}
                }
            }
            let name = rel.to_string_lossy().replace('\\', "/");
            let uni = d.unified_diff().context_radius(3).header(&format!("a/{name}"), &format!("b/{name}")).to_string();
            self.last_diff.push((name.clone(), uni));
            out.push((name, a, r));
        }
        out
    }

    fn compose_context(&self) -> String {
        let Some(ep) = &self.ep else { return String::new() };
        let info = self.info.clone().unwrap_or_default();
        let mut s = String::from("[Konteks oputmaze]\n");
        s += &format!("Episode: {} ({})\n", ep.cfg.title, ep.root.display());
        s += &format!("Skrip adegan: {}\n", ep.cfg.script);
        if !ep.cfg.words.is_empty() {
            s += &format!("Kata narasi: {}\n", ep.cfg.words);
        }
        if !ep.cfg.audio.is_empty() {
            s += &format!("Audio narasi: {}\n", ep.cfg.audio);
        }
        s += &format!("Frame {}x{} @ {} fps, durasi {:.2} dtk\n", info.w, info.h, info.fps, info.end);
        let sc = info.scene_at(self.t).and_then(|i| info.scenes.get(i));
        s += &format!(
            "Playhead: {:.2} dtk{}{}\n",
            self.t,
            sc.map(|s| format!(", adegan {} ({}:{})", s.func, s.file, s.line)).unwrap_or_default(),
            info.sentence_at(self.t).map(|x| format!(", kalimat {x}")).unwrap_or_default()
        );
        if let Some(i) = info.sentence_at(self.t) {
            let sent: Vec<&str> = info.words.iter().filter(|w| w.si == Some(i)).map(|w| w.w.as_str()).collect();
            s += &format!("Kalimat narasi saat ini: \"{}\"\n", sent.join(" "));
        }
        if !self.basket.is_empty() {
            s += "Yang dipilih manusia:\n";
            for (i, c) in self.basket.iter().enumerate() {
                s += &format!("{}. {}\n", i + 1, c.describe(info.w, info.h));
            }
        }
        if !self.proposals.is_empty() {
            s += "Usulan dari timeline (terapkan di kode, ikuti kata narasi):\n";
            for p in &self.proposals {
                s += &format!("- {}\n", p.text);
            }
        }
        s
    }

    fn send_to_claude(&mut self) {
        let text = self.input.trim().to_string();
        if text.is_empty() || self.busy || self.ep.is_none() {
            return;
        }
        let ctx = self.compose_context();
        let full = format!("{ctx}\nPermintaan: {text}");
        self.make_checkpoint(&text);
        if self.claude.is_none() {
            let ep = self.ep.clone().unwrap();
            let extra = vec![crate::paths::skills_dir(), crate::paths::tools_dir()];
            match ClaudeProc::spawn(&self.st, &ep.root, self.session_id.as_deref(), &extra) {
                Ok(p) => self.claude = Some(p),
                Err(e) => {
                    self.chat.push(Chat::Error(format!("{e:#}")));
                    return;
                }
            }
        }
        let chips: Vec<String> = self.basket.iter().map(|c| c.title()).chain(self.proposals.iter().map(|p| format!("⇄ {}", p.text))).collect();
        if let Some(p) = &mut self.claude {
            if let Err(e) = p.send_user(&full) {
                self.chat.push(Chat::Error(format!("Could not send to Claude: {e}")));
                self.claude = None;
                return;
            }
        }
        self.chat.push(Chat::User { text: text.clone(), chips });
        self.input.clear();
        self.busy = true;
        self.turn_started = Some(Instant::now());
        self.live_text.clear();
        self.proposals.clear();
        self.right_tab = RightTab::Claude;
    }

    fn stop_claude(&mut self) {
        if let Some(mut p) = self.claude.take() {
            p.kill();
        }
        if self.busy {
            self.busy = false;
            self.chat.push(Chat::System("Stopped. Changes already made are kept; use a checkpoint to roll back.".into()));
            self.after_turn();
        }
    }

    fn after_turn(&mut self) {
        let files = self.diff_with_last_checkpoint();
        if !files.is_empty() {
            self.chat.push(Chat::Changes { files });
            self.reload();
            self.scan_3d();
            self.scan_refs();
        }
    }

    fn pump_claude(&mut self) {
        let mut evs = vec![];
        if let Some(p) = &self.claude {
            while let Some(e) = p.try_recv() {
                evs.push(e);
            }
        }
        for e in evs {
            match e {
                CEvent::Init { session_id, model } => {
                    if !session_id.is_empty() {
                        self.session_id = Some(session_id);
                    }
                    self.claude_model = model;
                }
                CEvent::TextDelta(t) => self.live_text.push_str(&t),
                CEvent::AssistantText(t) => {
                    self.live_text.clear();
                    if !t.trim().is_empty() {
                        self.chat.push(Chat::Assistant(t));
                    }
                }
                CEvent::ToolUse { name, summary } => self.chat.push(Chat::Tool { name, summary }),
                CEvent::ToolResult { is_error, text } => {
                    if is_error {
                        self.chat.push(Chat::ToolErr(text.chars().take(400).collect()));
                    }
                }
                CEvent::Result { ok, text, cost, session_id, .. } => {
                    if !session_id.is_empty() {
                        self.session_id = Some(session_id);
                    }
                    if !self.live_text.trim().is_empty() {
                        let t = std::mem::take(&mut self.live_text);
                        self.chat.push(Chat::Assistant(t));
                    }
                    if !ok && !text.is_empty() {
                        self.chat.push(Chat::Error(text));
                    }
                    let secs = self.turn_started.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
                    self.chat.push(Chat::Result { ok, cost, secs });
                    self.busy = false;
                    self.after_turn();
                }
                CEvent::Stderr(s) => {
                    self.claude_stderr.push_back(s);
                    while self.claude_stderr.len() > 60 {
                        self.claude_stderr.pop_front();
                    }
                }
                CEvent::Exited(_) => {
                    self.claude = None;
                    if self.busy {
                        self.busy = false;
                        let tail: Vec<String> = self.claude_stderr.iter().rev().take(8).rev().cloned().collect();
                        self.chat.push(Chat::Error(format!(
                            "Claude Code stopped before finishing.{}",
                            if tail.is_empty() { " Run `claude` once in a terminal to sign in.".to_string() } else { format!("\n{}", tail.join("\n")) }
                        )));
                        self.after_turn();
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ 3D & referensi
    fn scan_3d(&mut self) {
        self.m3d_files.clear();
        let Some(ep) = &self.ep else { return };
        let mut v = vec![];
        walk(&ep.root.join("3d"), &mut v);
        for p in v {
            if p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e, "sculta" | "bd" | "glb")) {
                self.m3d_files.push(p.strip_prefix(&ep.root).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
            }
        }
        self.m3d_files.sort();
    }

    fn scan_refs(&mut self) {
        self.ref_dirs.clear();
        let Some(ep) = &self.ep else { return };
        if let Ok(rd) = std::fs::read_dir(ep.root.join("referensi")) {
            for e in rd.flatten() {
                if e.path().join("resep.json").is_file() {
                    self.ref_dirs.push(format!("referensi/{}", e.file_name().to_string_lossy()));
                }
            }
        }
        self.ref_dirs.sort();
    }

    fn render_3d_preview(&mut self) {
        let (Some(ep), Some(sel)) = (self.ep.clone(), self.m3d_sel.clone()) else { return };
        self.m3d_busy = true;
        self.m3d_err = None;
        let tx = self.bg_tx.clone();
        let (az, el, t) = (self.m3d_az, self.m3d_el, self.m3d_t);
        let env = self.st.tool_env();
        std::thread::spawn(move || {
            let input = ep.root.join(&sel);
            let cache = ep.work_dir().join("cache3d");
            let out = ep.work_dir().join("preview3d").join(format!("{}.png", sel.replace(['/', '\\', '.'], "_")));
            let _ = std::fs::create_dir_all(out.parent().unwrap());
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("oputmaze"));
            let mut c = std::process::Command::new(exe);
            c.args(["render3d", "--in"]).arg(&input).arg("--out").arg(&out).args(["--res", "480x480", "--az", &az.to_string(), "--el", &el.to_string(), "--t", &t.to_string(), "--mode", "fast"]).arg("--cache").arg(&cache);
            for (k, v) in env {
                c.env(k, v);
            }
            crate::paths::no_window(&mut c);
            let r = c.output();
            let info = crate::three_d::inspect(&input, &cache).unwrap_or_else(|e| format!("{e:#}"));
            match r {
                Ok(o) if o.status.success() && out.is_file() => {
                    let _ = tx.send(BgMsg::Model3d { key: sel, png: Some(out), info, err: None });
                }
                Ok(o) => {
                    let _ = tx.send(BgMsg::Model3d { key: sel, png: None, info, err: Some(String::from_utf8_lossy(&o.stderr).to_string()) });
                }
                Err(e) => {
                    let _ = tx.send(BgMsg::Model3d { key: sel, png: None, info, err: Some(e.to_string()) });
                }
            }
        });
    }

    fn analyze_reference(&mut self) {
        let Some(ep) = self.ep.clone() else { return };
        let video = PathBuf::from(self.ref_path.trim().trim_matches('"'));
        if !video.is_file() {
            self.ref_log = "video file not found".into();
            return;
        }
        let stem: String = video.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("ref".into()).chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
        let out = ep.root.join("referensi").join(&stem);
        self.ref_busy = true;
        self.ref_log = "Analyzing… (cuts, camera, colors, rhythm)".into();
        let tx = self.bg_tx.clone();
        let py = self.st.python_cmd();
        let ff = self.st.ffmpeg_cmd();
        std::thread::spawn(move || {
            let script = crate::paths::tools_dir().join("ref_analyze.py");
            let mut c = std::process::Command::new(py);
            c.arg(&script).arg("analyze").arg(&video).arg("--out").arg(&out);
            if let Some(f) = ff {
                c.arg("--ffmpeg").arg(f);
            }
            c.env("PYTHONIOENCODING", "utf-8");
            crate::paths::no_window(&mut c);
            let r = c.output();
            let (ok, log) = match r {
                Ok(o) => (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
                Err(e) => (false, e.to_string()),
            };
            let _ = tx.send(BgMsg::RefDone { dir: out, log, ok });
        });
    }

    fn run_doctor(&mut self) {
        let tx = self.bg_tx.clone();
        let st = self.st.clone();
        self.doctor = vec![(crate::doctor::PENDING.into(), true, String::new())];
        std::thread::spawn(move || {
            let _ = tx.send(BgMsg::Doctor(crate::doctor::check(&st)));
        });
    }

    fn pump_bg(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.bg_rx.try_recv() {
            match m {
                BgMsg::Wave(w, _) => self.wave = w,
                BgMsg::Doctor(d) => self.doctor = d,
                BgMsg::Model3d { key, png, info, err } => {
                    self.m3d_busy = false;
                    self.m3d_info = info;
                    self.m3d_err = err;
                    if let Some(p) = png {
                        if let Ok(im) = image::open(&p) {
                            let im = im.to_rgba8();
                            let ci = egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
                            self.m3d_tex = Some(ctx.load_texture(format!("m3d_{key}"), ci, egui::TextureOptions::LINEAR));
                        }
                    }
                }
                BgMsg::RefDone { dir, log, ok } => {
                    self.ref_busy = false;
                    self.ref_log = log;
                    self.scan_refs();
                    if ok {
                        if let Some(ep) = &self.ep {
                            let rel = dir.strip_prefix(&ep.root).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
                            self.ref_sel = Some(rel);
                            self.ref_tex = None;
                        }
                    }
                }
            }
        }
    }
}

// ============================================================== UI
impl eframe::App for OpmApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.first_frame {
            self.first_frame = false;
        }
        self.pump_worker(ctx);
        self.pump_claude();
        self.pump_bg(ctx);
        if let Some(job) = &mut self.render {
            if job.poll() {
                match &job.stage {
                    Stage::Done(p) => self.render_msg = format!("Done: {} ({:.0} s)", p.display(), job.started.elapsed().as_secs_f32()),
                    Stage::Failed(e) => self.render_msg = format!("Failed: {e}"),
                    _ => {}
                }
            }
        }
        if self.playing {
            if let Some((t0, start)) = self.play_anchor {
                let end = self.info.as_ref().map(|i| i.end).unwrap_or(0.0);
                self.t = start + t0.elapsed().as_secs_f32();
                if self.t >= end {
                    self.t = end;
                    self.stop_play();
                }
                self.dirty_still = true;
            }
        }
        if self.dirty_still {
            self.request_still();
        }
        if !self.dirty_still && !self.still_inflight && !self.layers_inflight && !self.playing && self.worker.is_some() && self.layer_next < self.layer_times.len() {
            let (i, t, epoch) = (self.layer_next, self.layer_times[self.layer_next], self.layer_gen);
            self.send(json!({"cmd": "layers", "t": t}), Req::Layers { i, epoch });
            self.layers_inflight = true;
        }
        self.pump_solo();
        if self.playing || self.busy || !self.pending.is_empty() || self.render.is_some() || self.m3d_busy || self.ref_busy || self.layers_inflight || self.doctor.first().is_some_and(|d| d.0 == crate::doctor::PENDING) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        // pintasan keyboard (bila tidak sedang mengetik)
        if !ctx.egui_wants_keyboard_input() {
            let fps = self.info.as_ref().map(|i| i.fps).unwrap_or(30.0).max(1.0);
            let (space, left, right, shift, home, end) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.modifiers.shift,
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::End),
                )
            });
            if space {
                self.toggle_play();
            }
            let step = if shift { 1.0 } else { 1.0 / fps };
            if left {
                self.seek(self.t - step);
            }
            if right {
                self.seek(self.t + step);
            }
            if home {
                self.seek(0.0);
            }
            if end {
                let e = self.info.as_ref().map(|i| i.end).unwrap_or(0.0);
                self.seek(e);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.top_bar(ui);
        egui::Panel::bottom("timeline").resizable(true).default_size(300.0).min_size(150.0).max_size(520.0).show(ui, |ui| self.timeline(ui));
        egui::Panel::left("left").resizable(true).default_size(270.0).min_size(200.0).show(ui, |ui| self.left_panel(ui));
        egui::Panel::right("right").resizable(true).default_size(400.0).min_size(300.0).show(ui, |ui| self.right_panel(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG0)).show(ui, |ui| self.monitor(ui));
        self.windows(&ctx);
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.st.save();
    }
}

impl OpmApp {
    fn open_folder_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title("Choose episode folder").pick_folder() {
            self.open_episode(&p);
        }
    }

    fn open_demo(&mut self) {
        let p = crate::paths::home().join("examples").join("demo-episode");
        self.open_episode(&p);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let frame = egui::Frame::new().fill(BG1).inner_margin(egui::Margin::symmetric(12, 6)).stroke(Stroke::new(1.0, theme::STROKE));
        egui::Panel::top("top").frame(frame).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::semi("oputmaze", 16.0).color(ACCENT));
                ui.add_space(10.0);
                let has = self.ep.is_some();
                if theme::outline_button(ui, true, "Open episode").clicked() {
                    self.open_folder_dialog();
                }
                let recent = self.st.recent.clone();
                ui.menu_button("Recent", |ui| {
                    if recent.is_empty() {
                        ui.label(theme::muted("No recent episodes"));
                    }
                    for r in recent {
                        if ui.button(&r).clicked() {
                            self.open_episode(Path::new(&r));
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Example: demo-episode").clicked() {
                        self.open_demo();
                        ui.close();
                    }
                });
                ui.add_space(6.0);
                if theme::ghost_button_enabled(ui, has, "Reload").on_hover_text("Re-run the scene script").clicked() {
                    self.reload();
                }
                if theme::ghost_button_enabled(ui, has, "3D").on_hover_text("3D layers").clicked() {
                    self.show_3d = true;
                    self.scan_3d();
                    if self.m3d_sel.is_none() {
                        if let Some(f) = self.m3d_files.first().cloned() {
                            self.m3d_sel = Some(f);
                            self.render_3d_preview();
                        }
                    }
                }
                if theme::ghost_button_enabled(ui, has, "Reference").on_hover_text("Learn the style of a reference video").clicked() {
                    self.show_ref = true;
                    self.scan_refs();
                }
                theme::right_aligned(ui, |ui| {
                    if theme::primary_button(ui, has, "Render video").clicked() {
                        self.show_render = true;
                    }
                    if theme::ghost_button(ui, "Settings").clicked() {
                        self.show_settings = true;
                    }
                    if theme::ghost_button(ui, "Health check").on_hover_text("Check that Python, ffmpeg and Claude Code are installed").clicked() {
                        self.show_doctor = true;
                        self.run_doctor();
                    }
                    if let Some(ep) = &self.ep {
                        ui.add(egui::Label::new(egui::RichText::new(&ep.cfg.title).color(MUTED)).truncate());
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------ monitor
    fn monitor(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_rect_before_wrap();
        let (resp, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
        let rect = resp.rect;
        painter.rect_filled(rect, 0.0, BG0);
        if self.ep.is_none() {
            let boxr = Rect::from_center_size(rect.center(), Vec2::new(420.0_f32.min(rect.width() - 24.0), 230.0));
            let err = self.load_error.clone();
            let mut open = false;
            let mut demo = false;
            ui.put(boxr, |ui: &mut egui::Ui| {
                ui.vertical_centered(|ui| {
                    ui.label(theme::semi("Welcome to oputmaze", 22.0));
                    ui.add_space(4.0);
                    ui.label(theme::muted("Videos here are code. Open an episode, watch it on the monitor,\nthen ask Claude to change it."));
                    if let Some(e) = &err {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(format!("Could not open the episode:\n{e}")).small().color(ERR));
                    }
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 290.0).max(0.0) / 2.0);
                        if theme::primary_button(ui, true, "Open episode…").clicked() {
                            open = true;
                        }
                        if theme::outline_button(ui, true, "Try the demo").clicked() {
                            demo = true;
                        }
                    });
                })
                .response
            });
            if open {
                self.open_folder_dialog();
            }
            if demo {
                self.open_demo();
            }
            return;
        }
        let (iw, ih) = self.info.as_ref().map(|i| (i.w as f32, i.h as f32)).unwrap_or((1080.0, 1920.0));
        // reserve a strip above (time / frame info) and below (status) so text never sits on the frame
        let view = Rect::from_min_max(rect.min + Vec2::new(0.0, 30.0), rect.max - Vec2::new(0.0, 30.0));
        let scale = ((view.width() - 24.0) / iw).min((view.height() - 12.0) / ih).max(0.01);
        let size = Vec2::new(iw * scale, ih * scale);
        let img_rect = Rect::from_center_size(view.center(), size);
        if let Some(tex) = &self.frame_tex {
            painter.image(tex.id(), img_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.rect_filled(img_rect, 4.0, BG2);
            painter.text(img_rect.center(), Align2::CENTER_CENTER, "Preparing frame…", FontId::proportional(14.0), MUTED);
        }
        painter.rect_stroke(img_rect, 3.0, Stroke::new(1.0, theme::STROKE), StrokeKind::Outside);
        let to_screen = |bb: [f32; 4]| Rect::from_min_max(img_rect.min + Vec2::new(bb[0], bb[1]) * scale, img_rect.min + Vec2::new(bb[2], bb[3]) * scale);

        // layer terpilih di keranjang (pada waktu yang sama)
        for c in &self.basket {
            if let Ctx::Layer { bbox, t, label, .. } = c {
                if (t - self.shown_t).abs() < 0.02 {
                    let r = to_screen(*bbox);
                    painter.rect_stroke(r, 3.0, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
                    painter.text(r.left_top() + Vec2::new(0.0, -2.0), Align2::LEFT_BOTTOM, label, FontId::proportional(12.0), ACCENT);
                }
            }
        }

        // layer yang dipilih / disorot di timeline
        {
            let step = self.layer_times.get(1).copied().unwrap_or(0.2);
            for (key, col) in [(self.layer_sel.as_ref(), ACCENT2), (self.layer_hover.as_ref(), ACCENT)] {
                let Some(row) = key.and_then(|k| self.layer_idx.get(k)).and_then(|i| self.layer_rows.get(*i)) else { continue };
                let hit = row.samples.iter().find(|(i, _)| self.layer_times.get(*i).is_some_and(|t| *t <= self.shown_t + 1e-3 && self.shown_t < *t + step));
                if let Some((_, bb)) = hit {
                    let r = to_screen(*bb);
                    painter.rect_stroke(r, 3.0, Stroke::new(2.0, col), StrokeKind::Outside);
                    painter.text(r.left_top() + Vec2::new(0.0, -2.0), Align2::LEFT_BOTTOM, &row.item.name, FontId::proportional(12.0), col);
                }
            }
        }

        // hover → cari op teratas
        self.hover_op = None;
        let mut hover_px = None;
        if let Some(p) = resp.hover_pos() {
            if img_rect.contains(p) {
                let px = (p - img_rect.min) / scale;
                hover_px = Some((px.x, px.y));
                if (self.frame_ops_t - self.shown_t).abs() < 1e-3 {
                    let area_full = iw * ih;
                    // pilih kotak terkecil yang memuat titik (bingkai besar seperti garis tepi panggung kalah)
                    let mut best: Option<(usize, f32)> = None;
                    for (i, op) in self.frame_ops.iter().enumerate().rev() {
                        let b = op.bbox;
                        let area = (b[2] - b[0]) * (b[3] - b[1]);
                        if op.kind.starts_with("paint") && area > area_full * 0.5 {
                            continue;
                        }
                        if px.x >= b[0] && px.x <= b[2] && px.y >= b[1] && px.y <= b[3] && area < area_full * 0.9 {
                            if best.map_or(true, |(_, a)| area < a * 0.8) {
                                best = Some((i, area));
                            }
                        }
                    }
                    self.hover_op = best.map(|(i, _)| i);
                }
            }
        }
        if let Some(i) = self.hover_op {
            let op = &self.frame_ops[i];
            let r = to_screen(op.bbox);
            painter.rect_stroke(r, 2.0, Stroke::new(1.5, ACCENT2), StrokeKind::Outside);
            let lbl = if op.layer.is_empty() { op.label.clone() } else { format!("{} · {}", op.layer, op.label) };
            let g = painter.layout_no_wrap(lbl, FontId::proportional(12.0), Color32::WHITE);
            let pos = r.left_top() - Vec2::new(0.0, g.size().y + 4.0);
            painter.rect_filled(Rect::from_min_size(pos, g.size() + Vec2::new(8.0, 4.0)), 3.0, ACCENT2.linear_multiply(0.85));
            painter.galley(pos + Vec2::new(4.0, 2.0), g, Color32::WHITE);
        }
        if resp.clicked() {
            if let Some((x, y)) = hover_px {
                if self.playing {
                    self.stop_play();
                }
                let t = self.shown_t.max(0.0);
                self.send(json!({"cmd": "pick", "t": t, "x": x, "y": y}), Req::Pick { t, x, y });
                self.status = "Finding layers…".into();
            }
        }
        // info pojok
        let info_txt = format!(
            "{}  ·  frame {}  ·  {} ms{}",
            fmt_t(self.shown_t.max(0.0)),
            (self.shown_t.max(0.0) * self.info.as_ref().map(|i| i.fps).unwrap_or(30.0)).round() as i64,
            self.last_still_ms,
            if self.playing { "  ·  ▶ fast preview" } else { "" }
        );
        painter.text(rect.left_top() + Vec2::new(14.0, 15.0), Align2::LEFT_CENTER, info_txt, FontId::monospace(11.5), MUTED);
        if !self.status.is_empty() {
            painter.text(rect.left_bottom() + Vec2::new(14.0, -15.0), Align2::LEFT_CENTER, &self.status, FontId::proportional(12.0), MUTED);
        }
        if let Some(e) = &self.worker_error {
            let box_r = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 28.0), Vec2::new(rect.width() - 20.0, 150.0_f32.min(rect.height() * 0.4)));
            painter.rect_filled(box_r, 6.0, Color32::from_rgba_unmultiplied(120, 20, 20, 225));
            let short: String = e.lines().rev().take(9).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
            painter.text(box_r.left_top() + Vec2::new(8.0, 6.0), Align2::LEFT_TOP, format!("Script error:\n{short}"), FontId::monospace(11.0), Color32::WHITE);
        }
    }

    // ------------------------------------------------------------ panel kiri
    fn left_panel(&mut self, ui: &mut egui::Ui) {
        let Some(ep) = self.ep.clone() else {
            ui.add_space(8.0);
            ui.label("No episode open.");
            return;
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(&ep.cfg.title).strong().size(15.0));
            ui.label(egui::RichText::new(format!("script: {}", ep.cfg.script)).small().color(MUTED));
            ui.label(egui::RichText::new(format!("words: {}", if ep.cfg.words.is_empty() { "-" } else { &ep.cfg.words })).small().color(MUTED));
            ui.label(egui::RichText::new(format!("audio: {}", if ep.cfg.audio.is_empty() { "-" } else { &ep.cfg.audio })).small().color(MUTED));
            ui.horizontal(|ui| {
                if ui.small_button("Open folder").clicked() {
                    open_path(&ep.root);
                }
                if ui.small_button("Open script").clicked() {
                    open_path(&ep.script());
                }
            });
            ui.separator();
            let info = self.info.clone().unwrap_or_default();
            egui::CollapsingHeader::new(format!("Scenes ({})", info.scenes.len())).default_open(true).show(ui, |ui| {
                let cur = info.scene_at(self.t);
                for (i, s) in info.scenes.iter().enumerate() {
                    let sel = cur == Some(i);
                    let r = ui.selectable_label(sel, format!("{}  {}", fmt_t(s.start), s.func));
                    let r = if s.note.is_empty() { r } else { r.on_hover_text(&s.note) };
                    if r.clicked() {
                        self.seek(s.start + 0.05);
                    }
                    if r.double_clicked() {
                        self.add_ctx(Ctx::Scene { name: s.func.clone(), start: s.start, end: s.end, file: s.file.clone(), line: s.line, note: s.note.clone() });
                    }
                    r.context_menu(|ui| {
                        if ui.button("Add to Claude context").clicked() {
                            self.add_ctx(Ctx::Scene { name: s.func.clone(), start: s.start, end: s.end, file: s.file.clone(), line: s.line, note: s.note.clone() });
                            ui.close();
                        }
                    });
                }
                ui.label(egui::RichText::new("click = jump, double-click = add to context").small().color(MUTED));
            });
            egui::CollapsingHeader::new("Layers in this frame").default_open(true).show(ui, |ui| self.layers_list(ui));
            egui::CollapsingHeader::new(format!("Components ({})", self.comps.len())).default_open(true).show(ui, |ui| {
                let comps = self.comps.clone();
                let w = ui.available_width();
                let cols = ((w / 118.0).floor() as usize).max(1);
                egui::Grid::new("comps").spacing(Vec2::new(6.0, 6.0)).show(ui, |ui| {
                    for (i, c) in comps.iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.set_width(110.0);
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(110.0, 130.0), Sense::click());
                            let p = ui.painter();
                            p.rect_filled(r, 6.0, BG2);
                            if let Some(tex) = self.solo_tex.get(&c.name) {
                                let ts = tex.size_vec2();
                                let s = (r.width() / ts.x).min(r.height() / ts.y);
                                let ir = Rect::from_center_size(r.center(), ts * s);
                                p.image(tex.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            } else {
                                p.text(r.center(), Align2::CENTER_CENTER, "…", FontId::proportional(14.0), MUTED);
                            }
                            if resp.hovered() {
                                p.rect_stroke(r, 6.0, Stroke::new(1.5, ACCENT2), StrokeKind::Inside);
                            }
                            let resp = resp.on_hover_text(format!("{}({})\n{}:{}\n{}\nclick = add to context", c.name, c.params.join(", "), c.file, c.line, c.doc));
                            if resp.clicked() {
                                self.add_ctx(Ctx::Component { name: c.name.clone(), file: c.file.clone(), line: c.line, doc: c.doc.clone() });
                            }
                            ui.label(egui::RichText::new(&c.name).small());
                        });
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
            });
            egui::CollapsingHeader::new(format!("3D models ({})", self.m3d_files.len())).default_open(false).show(ui, |ui| {
                for f in self.m3d_files.clone() {
                    if ui.selectable_label(self.m3d_sel.as_deref() == Some(&f), &f).clicked() {
                        self.m3d_sel = Some(f);
                        self.show_3d = true;
                        self.render_3d_preview();
                    }
                }
                if self.m3d_files.is_empty() {
                    ui.label(egui::RichText::new("none yet; ask Claude to build a model in the 3d/ folder").small().color(MUTED));
                }
            });
        });
    }

    fn layers_list(&mut self, ui: &mut egui::Ui) {
        if self.frame_ops.is_empty() {
            ui.label(egui::RichText::new(if self.playing { "paused to inspect layers" } else { "hover the preview to inspect layers" }).small().color(MUTED));
            return;
        }
        // kelompokkan per label (komponen) dengan kotak gabungan
        let mut groups: Vec<(String, [f32; 4], usize, usize)> = vec![];
        for op in &self.frame_ops {
            let key = if op.layer.is_empty() { op.label.clone() } else { format!("{} · {}", op.layer, op.label) };
            if let Some(g) = groups.iter_mut().find(|g| g.0 == key) {
                g.1 = [g.1[0].min(op.bbox[0]), g.1[1].min(op.bbox[1]), g.1[2].max(op.bbox[2]), g.1[3].max(op.bbox[3])];
                g.2 += 1;
            } else {
                groups.push((key, op.bbox, 1, op.stack));
            }
        }
        for (key, bb, n, stack) in groups.iter().rev() {
            let r = ui.selectable_label(false, format!("{key}  ×{n}"));
            if r.hovered() {
                // sorot di monitor lewat hover_op tiruan: cari op dengan stack ini
                if let Some(i) = self.frame_ops.iter().position(|o| o.stack == *stack) {
                    self.hover_op = Some(i);
                }
            }
            if r.clicked() {
                let frames: Vec<FrameRef> = self
                    .frame_stacks
                    .get(&stack.to_string())
                    .and_then(|d| serde_json::from_value(d["frames"].clone()).ok())
                    .unwrap_or_default();
                let scene = self.frame_stacks.get(&stack.to_string()).and_then(|d| d["scene"].as_str().map(|s| s.to_string()));
                let crop = self.save_crop(*bb);
                self.add_ctx(Ctx::Layer { label: key.clone(), t: self.shown_t, bbox: *bb, scene, frames, crop });
            }
        }
    }

    // ------------------------------------------------------------ panel kanan
    fn right_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.right_tab, RightTab::Claude, "Chat");
            ui.selectable_value(&mut self.right_tab, RightTab::Lapisan, format!("Picked layers ({})", self.pick_hits.len()));
            ui.selectable_value(&mut self.right_tab, RightTab::Perubahan, format!("Checkpoints ({})", self.checkpoints.len()));
        });
        ui.separator();
        match self.right_tab {
            RightTab::Claude => self.claude_panel(ui),
            RightTab::Lapisan => self.hits_panel(ui),
            RightTab::Perubahan => self.checkpoint_panel(ui),
        }
    }

    fn hits_panel(&mut self, ui: &mut egui::Ui) {
        if self.pick_hits.is_empty() {
            ui.label(egui::RichText::new("Click an object in the preview. Every layer at that point is listed here, topmost first.").color(MUTED));
            return;
        }
        let t = self.pick_at.map(|p| p.0).unwrap_or(self.t);
        let hits = self.pick_hits.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for h in &hits {
                egui::Frame::new().fill(BG2).corner_radius(6.0).inner_margin(6.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&h.label).strong());
                        ui.label(egui::RichText::new(&h.kind).small().color(MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("+ context").clicked() {
                                self.add_hit(h, t);
                            }
                        });
                    });
                    for f in h.frames.iter().take(3) {
                        ui.label(egui::RichText::new(format!("{}:{} {}()  {}", f.file, f.line, f.func, f.code)).monospace().size(11.0).color(MUTED));
                    }
                });
            }
        });
    }

    fn checkpoint_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Before every Claude turn the episode files are copied to .oputmaze/checkpoints.").small().color(MUTED));
        if ui.add_enabled(self.ep.is_some(), egui::Button::new("Create checkpoint now")).clicked() {
            self.make_checkpoint("manual");
        }
        if !self.last_diff.is_empty() && ui.button(format!("View last changes ({} files)", self.last_diff.len())).clicked() {
            self.show_diff = true;
        }
        ui.separator();
        let mut restore = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, c) in self.checkpoints.iter().enumerate().rev() {
                ui.horizontal(|ui| {
                    ui.label(&c.label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Restore").on_hover_text("Copy this checkpoint back into the episode").clicked() {
                            restore = Some(i);
                        }
                    });
                });
            }
        });
        if let Some(i) = restore {
            self.restore_checkpoint(i);
        }
    }

    fn claude_panel(&mut self, ui: &mut egui::Ui) {
        let info = self.info.clone().unwrap_or_default();
        // ---- header
        ui.horizontal(|ui| {
            let alive = self.claude.is_some() || self.session_id.is_some();
            theme::status_dot(ui, if self.busy { ACCENT } else if alive { OK } else { MUTED });
            ui.label(theme::semi("Claude", 15.0));
            if !self.claude_model.is_empty() {
                theme::pill(ui, &self.claude_model.clone(), MUTED, BG2);
            }
            theme::right_aligned(ui, |ui| {
                if (alive || !self.chat.is_empty()) && theme::ghost_button(ui, "＋ New chat").on_hover_text("Start a fresh conversation with Claude").clicked() {
                    self.stop_claude();
                    self.session_id = None;
                    self.chat.clear();
                }
            });
        });
        ui.add_space(2.0);

        // ---- composer (bottom, fixed)
        let mut send = false;
        let mut stop = false;
        let mut remove = None;
        let mut remove_p = None;
        let mut quick_pick: Option<&'static str> = None;
        let composer_id = egui::Id::new("composer-input");
        let mut act = None;
        let elapsed = self.turn_started.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
        // transcript first, sized from the composer height measured last frame
        let h_id = egui::Id::new("composer-h");
        let last_h = ui.data(|d| d.get_temp::<f32>(h_id)).unwrap_or(190.0);
        let chat_h = (ui.available_height() - last_h - 8.0).max(80.0);
        let mut area = egui::ScrollArea::vertical().id_salt("chat-scroll").max_height(chat_h).stick_to_bottom(!self.chat.is_empty() || self.busy).auto_shrink([false, false]);
        if self.chat.is_empty() && !self.busy {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            ui.add_space(4.0);
            act = chat_ui::messages(ui, &self.chat, self.busy, &self.live_text, elapsed, self.ep.is_some(), &SUGGESTIONS);
            ui.add_space(8.0);
        });
        ui.add_space(4.0);
        let comp = ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            if !self.basket.is_empty() || !self.proposals.is_empty() {
                ui.horizontal(|ui| {
                    theme::section_label(ui, "Attached context");
                    theme::right_aligned(ui, |ui| {
                        if theme::ghost_button(ui, "Clear").clicked() {
                            self.basket.clear();
                            self.proposals.clear();
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    for (i, c) in self.basket.iter().enumerate() {
                        let r = theme::pill(ui, &format!("{}  ×", c.title()), ACCENT, theme::accent_tint(0.16)).on_hover_text(c.describe(info.w, info.h));
                        if r.clicked() {
                            remove = Some(i);
                        }
                    }
                    for (i, p) in self.proposals.iter().enumerate() {
                        let r = theme::pill(ui, &format!("⇄ {}  ×", p.text), ACCENT2, ACCENT2.gamma_multiply(0.16));
                        if r.clicked() {
                            remove_p = Some(i);
                        }
                    }
                });
            }
            ui.add_space(2.0);
            // quick actions (the empty state already offers suggestions)
            if !self.chat.is_empty() || self.busy {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                for (lbl, tmpl) in QUICK_ACTIONS {
                    let r = ui.add(egui::Button::new(egui::RichText::new(lbl).size(11.5).color(MUTED)).fill(egui::Color32::TRANSPARENT).stroke(Stroke::new(1.0, theme::STROKE)).corner_radius(CornerRadius::same(14)));
                    if r.clicked() {
                        quick_pick = Some(tmpl);
                    }
                }
            });
            }
            ui.add_space(2.0);
            // Enter sends, Shift+Enter inserts a newline.
            let focused = ui.memory(|m| m.has_focus(composer_id));
            if focused && !self.busy && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift) {
                ui.input_mut(|i| {
                    let m = i.modifiers;
                    i.consume_key(m, egui::Key::Enter)
                });
                send = true;
            }
            let frame_stroke = if focused { Stroke::new(1.0, ACCENT.gamma_multiply(0.8)) } else { Stroke::new(1.0, theme::STROKE) };
            egui::Frame::new().fill(BG2).stroke(frame_stroke).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin { left: 12, right: 8, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let hint = if self.ep.is_some() { "Describe the change you want…" } else { "Open an episode to start" };
                ui.add_enabled(
                    self.ep.is_some(),
                    egui::TextEdit::multiline(&mut self.input).id(composer_id).frame(egui::Frame::NONE).desired_rows(2).desired_width(f32::INFINITY).hint_text(hint),
                );
                ui.horizontal(|ui| {
                    ui.label(theme::muted("Enter to send · Shift+Enter for a new line"));
                    theme::right_aligned(ui, |ui| {
                        if self.busy {
                            if theme::outline_button(ui, true, "■  Stop").clicked() {
                                stop = true;
                            }
                        } else if theme::primary_button(ui, self.ep.is_some() && !self.input.trim().is_empty(), "Send  ↑").clicked() {
                            send = true;
                        }
                    });
                });
            });
        });
        ui.data_mut(|d| d.insert_temp(h_id, comp.response.rect.height()));
        if let Some(i) = remove {
            self.basket.remove(i);
        }
        if let Some(i) = remove_p {
            self.proposals.remove(i);
        }
        if let Some(t) = quick_pick {
            self.input = t.to_string();
            ui.memory_mut(|m| m.request_focus(composer_id));
        }
        if stop {
            self.stop_claude();
        }
        if send {
            self.send_to_claude();
        }

        match act {
            Some(chat_ui::ChatAction::Prompt(p)) => {
                self.input = p;
                ui.memory_mut(|m| m.request_focus(composer_id));
            }
            Some(chat_ui::ChatAction::OpenDiff) => self.show_diff = true,
            None => {}
        }
        if self.busy {
            ui.ctx().request_repaint();
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        let info = self.info.clone().unwrap_or_default();
        let end = info.end.max(0.1);
        ui.horizontal(|ui| {
            if ui.button(if self.playing { "⏸" } else { "▶" }).on_hover_text("Space").clicked() {
                self.toggle_play();
            }
            if ui.button("⏮").clicked() {
                self.seek(0.0);
            }
            if ui.button("◀").on_hover_text("back 1 frame (←)").clicked() {
                self.seek(self.t - 1.0 / info.fps.max(1.0));
            }
            if ui.button("▶|").on_hover_text("forward 1 frame (→)").clicked() {
                self.seek(self.t + 1.0 / info.fps.max(1.0));
            }
            ui.label(egui::RichText::new(format!("{} / {}", fmt_t(self.t), fmt_t(end))).monospace());
            ui.separator();
            ui.label("Zoom");
            ui.add(egui::Slider::new(&mut self.zoom, 1.0..=12.0).logarithmic(true).show_value(false));
            if ui.small_button("+ range ±1 s").on_hover_text("Add the time range around the playhead to the context").clicked() {
                self.add_ctx(Ctx::Range { t0: (self.t - 1.0).max(0.0), t1: (self.t + 1.0).min(end) });
            }
            ui.label(egui::RichText::new("Help").small().color(MUTED)).on_hover_text("Click = jump · drag a scene edge / camera key / overlay = timing proposal · double-click = add to context\nLayer rows: click = select (highlighted in the preview) · double-click or + = add to Claude's context\nBright bar = moving (box changes), dim bar = holding, diamonds = motion start/end");
            ui.checkbox(&mut self.layers_all, "All scenes").on_hover_text("Show the layers of every scene, not only the scene at the playhead");
            if self.audio.as_ref().is_some_and(|a| !a.available()) {
                ui.label(egui::RichText::new("(no audio device)").small().color(MUTED));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.proposals.is_empty() {
                    ui.label(egui::RichText::new(format!("{} timing proposals waiting to be sent to Claude", self.proposals.len())).color(ACCENT2));
                }
            });
        });
        let label_w = 150.0;
        let tracks = ["Scenes", "Camera", "Overlays", "Narration", "Audio"];
        let track_h = 26.0;
        let sec_h = 18.0;
        let n_tracks = if self.sec_overview { tracks.len() } else { 1 };
        let ruler_h = 20.0;
        let cur_scene = info.scene_at(self.t).and_then(|i| info.scenes.get(i)).map(|s| s.func.clone());
        let mut groups: Vec<(String, Vec<usize>)> = vec![];
        {
            let mut names: Vec<Option<String>> = info.scenes.iter().map(|s| Some(s.func.clone())).collect();
            names.push(None);
            for nm in names {
                if !self.layers_all && nm.is_some() && nm != cur_scene {
                    continue;
                }
                let idx: Vec<usize> = self.layer_rows.iter().enumerate().filter(|(_, r)| r.item.scene == nm).map(|(i, _)| i).collect();
                if !idx.is_empty() {
                    groups.push((nm.unwrap_or_else(|| "Global (outside scenes)".into()), idx));
                }
            }
        }
        if !self.sec_layers {
            groups.clear();
        }
        let layer_h = 24.0 + groups.iter().map(|(g, v)| 16.0 + if self.grp_collapsed.contains(g) { 0.0 } else { 20.0 * v.len() as f32 }).sum::<f32>();
        let total_h = ruler_h + sec_h + track_h * n_tracks as f32 + 6.0 + layer_h;
        egui::ScrollArea::both().auto_shrink([false, false]).max_height(ui.available_height()).show(ui, |ui| {
            let view_w = (ui.available_width() - label_w).max(100.0);
            let px_per_s = view_w / end * self.zoom;
            let width = label_w + end * px_per_s + 20.0;
            let (resp, painter) = ui.allocate_painter(Vec2::new(width, total_h), Sense::click_and_drag());
            let r = resp.rect;
            let x0 = r.left() + label_w;
            let tx = |t: f32| x0 + t * px_per_s;
            let xt = |x: f32| ((x - x0) / px_per_s).clamp(0.0, end);
            painter.rect_filled(r, 0.0, BG0);
            // ruler
            let step = [0.1f32, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0].into_iter().find(|s| s * px_per_s >= 60.0).unwrap_or(60.0);
            let mut s = 0.0;
            while s <= end + 1e-3 {
                let x = tx(s);
                painter.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.top() + 6.0)], Stroke::new(1.0, MUTED));
                painter.text(Pos2::new(x + 2.0, r.top() + 4.0), Align2::LEFT_TOP, format!("{s:.1}"), FontId::monospace(10.0), MUTED);
                painter.line_segment([Pos2::new(x, r.top() + ruler_h), Pos2::new(x, r.bottom())], Stroke::new(1.0, Color32::from_gray(32)));
                s += step;
            }
            let track_y = |i: usize| r.top() + ruler_h + sec_h + i as f32 * track_h;
            for (i, name) in tracks.iter().enumerate().take(n_tracks) {
                let y = track_y(i);
                painter.rect_filled(Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(label_w - 4.0, track_h - 2.0)), 3.0, BG2);
                painter.text(Pos2::new(r.left() + 6.0, y + track_h / 2.0), Align2::LEFT_CENTER, *name, FontId::proportional(12.0), Color32::from_gray(200));
                painter.line_segment([Pos2::new(x0, y + track_h - 1.0), Pos2::new(r.right(), y + track_h - 1.0)], Stroke::new(1.0, Color32::from_gray(30)));
            }
            // saat seret dimulai, uji tabrakan di titik tekan (penunjuk sudah bergeser beberapa piksel)
            let pointer = if resp.drag_started() {
                ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos())
            } else {
                resp.interact_pointer_pos().or(resp.hover_pos())
            };
            let mut hovered_item: Option<(DragKind, f32, String)> = None;
            let mut add: Option<Ctx> = None;
            let mut layer_tip: Option<String> = None;
            let mut layer_hover_now: Option<String> = None;
            let mut layer_click: Option<(String, Option<f32>)> = None;
            let mut hdr_click: Option<u8> = None;
            {
                let hy = r.top() + ruler_h;
                let band = Rect::from_min_size(Pos2::new(r.left(), hy), Vec2::new(r.width().max(width), sec_h));
                painter.rect_filled(band, 0.0, BG1);
                painter.text(Pos2::new(r.left() + 8.0, hy + sec_h / 2.0), Align2::LEFT_CENTER, format!("{} OVERVIEW", if self.sec_overview { "▾" } else { "▸" }), FontId::proportional(11.0), Color32::from_gray(170));
                if resp.clicked() && pointer.is_some_and(|p| band.contains(p)) {
                    hdr_click = Some(0);
                }
            }

            // adegan
            let y = track_y(0);
            for (i, sc) in info.scenes.iter().enumerate() {
                let start = match &self.drag {
                    Some(Drag { kind: DragKind::SceneStart(j), cur, .. }) if *j == i => *cur,
                    _ => sc.start,
                };
                let a = tx(start);
                let b = tx(sc.end);
                let rr = Rect::from_min_max(Pos2::new(a + 1.0, y + 3.0), Pos2::new(b - 1.0, y + track_h - 4.0));
                let cur = info.scene_at(self.t) == Some(i);
                painter.rect_filled(rr, 4.0, if cur { ACCENT.linear_multiply(0.55) } else { Color32::from_rgb(70, 58, 52) });
                painter.with_clip_rect(rr).text(rr.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, &sc.func, FontId::proportional(12.0), Color32::WHITE);
                let edge = Rect::from_min_max(Pos2::new(a - 4.0, y), Pos2::new(a + 5.0, y + track_h));
                if i > 0 {
                    painter.line_segment([Pos2::new(a, y + 2.0), Pos2::new(a, y + track_h - 2.0)], Stroke::new(2.0, Color32::from_gray(220)));
                }
                if let Some(p) = pointer {
                    if i > 0 && edge.contains(p) {
                        hovered_item = Some((DragKind::SceneStart(i), sc.start, format!("start of {} at {:.2} s — drag to propose a move", sc.func, sc.start)));
                    } else if rr.contains(p) && hovered_item.is_none() && resp.double_clicked() {
                        add = Some(Ctx::Scene { name: sc.func.clone(), start: sc.start, end: sc.end, file: sc.file.clone(), line: sc.line, note: sc.note.clone() });
                    }
                }
            }
            if n_tracks > 1 {
            // kamera
            let y = track_y(1);
            for (ci, cam) in self.probe.cameras.iter().enumerate() {
                if cam.keys.len() >= 2 {
                    let a = tx(cam.keys[0][0]);
                    let b = tx(cam.keys[cam.keys.len() - 1][0]);
                    painter.line_segment([Pos2::new(a, y + track_h / 2.0), Pos2::new(b, y + track_h / 2.0)], Stroke::new(2.0, ACCENT2.linear_multiply(0.5)));
                }
                for (ki, k) in cam.keys.iter().enumerate() {
                    let kt = match &self.drag {
                        Some(Drag { kind: DragKind::CamKey(a, b), cur, .. }) if *a == ci && *b == ki => *cur,
                        _ => k[0],
                    };
                    let c = Pos2::new(tx(kt), y + track_h / 2.0);
                    let d = 6.0;
                    painter.add(egui::Shape::convex_polygon(vec![c + Vec2::new(0.0, -d), c + Vec2::new(d, 0.0), c + Vec2::new(0.0, d), c + Vec2::new(-d, 0.0)], ACCENT2, Stroke::NONE));
                    if let Some(p) = pointer {
                        if (p - c).length() < 8.0 {
                            hovered_item = Some((DragKind::CamKey(ci, ki), k[0], format!("camera {} key {}: {:.2} s, zoom {:.2} ({}:{})", cam.scene, ki + 1, k[0], k[1], cam.file, cam.line)));
                            if resp.double_clicked() {
                                add = Some(Ctx::Camera { scene: cam.scene.clone(), file: cam.file.clone(), line: cam.line, keys: cam.keys.clone() });
                            }
                        }
                    }
                }
            }
            // stiker / teks
            let y = track_y(2);
            for (oi, ov) in self.probe.overlays.iter().enumerate() {
                let off = match &self.drag {
                    Some(Drag { kind: DragKind::Overlay(j), cur, orig }) if *j == oi => cur - orig,
                    _ => 0.0,
                };
                for sp in &ov.spans {
                    let rr = Rect::from_min_max(Pos2::new(tx(sp[0] + off), y + 4.0), Pos2::new(tx(sp[1] + off).max(tx(sp[0] + off) + 4.0), y + track_h - 5.0));
                    painter.rect_filled(rr, 3.0, Color32::from_rgb(120, 98, 30));
                    painter.with_clip_rect(rr).text(rr.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, &ov.text, FontId::proportional(11.0), Color32::WHITE);
                    if let Some(p) = pointer {
                        if rr.contains(p) {
                            hovered_item = Some((DragKind::Overlay(oi), ov.at.unwrap_or(sp[0]), format!("{} \"{}\" ({}:{}) — drag to propose a move", ov.kind, ov.text, ov.file, ov.line)));
                            if resp.double_clicked() {
                                add = Some(Ctx::Overlay { kind: ov.kind.clone(), text: ov.text.clone(), at: ov.at, file: ov.file.clone(), line: ov.line });
                            }
                        }
                    }
                }
            }
            // narasi
            let y = track_y(3);
            for (wi, w) in info.words.iter().enumerate() {
                let rr = Rect::from_min_max(Pos2::new(tx(w.s), y + 5.0), Pos2::new(tx(w.e).max(tx(w.s) + 2.0), y + track_h - 6.0));
                let odd = w.si.unwrap_or(0) % 2 == 1;
                painter.rect_filled(rr, 2.0, if odd { Color32::from_rgb(46, 70, 90) } else { Color32::from_rgb(52, 82, 66) });
                if rr.width() > 18.0 {
                    painter.with_clip_rect(rr).text(rr.left_center() + Vec2::new(2.0, 0.0), Align2::LEFT_CENTER, &w.w, FontId::proportional(10.5), Color32::from_gray(225));
                }
                if let Some(p) = pointer {
                    if rr.contains(p) {
                        hovered_item.get_or_insert((DragKind::Overlay(usize::MAX), w.s, format!("\"{}\" {:.2}–{:.2} s (sentence {})", w.w, w.s, w.e, w.si.unwrap_or(-1))));
                        if resp.double_clicked() {
                            add = Some(Ctx::Word { i: wi, w: w.w.clone(), s: w.s, e: w.e, si: w.si });
                        }
                    }
                }
            }
            // audio
            let y = track_y(4);
            if !self.wave.is_empty() {
                let mid = y + track_h / 2.0;
                let n = self.wave.len();
                let px_per_bin = px_per_s / self.wave_bins_per_sec;
                let stride = ((1.0 / px_per_bin).ceil() as usize).max(1);
                let mut i = 0;
                while i < n {
                    let v = self.wave[i..(i + stride).min(n)].iter().cloned().fold(0.0, f32::max);
                    let x = tx(i as f32 / self.wave_bins_per_sec);
                    let h = v * (track_h / 2.0 - 3.0);
                    painter.line_segment([Pos2::new(x, mid - h), Pos2::new(x, mid + h)], Stroke::new(1.0, Color32::from_rgb(110, 170, 130)));
                    i += stride;
                }
            } else if !self.ep.as_ref().is_some_and(|e| e.audio().is_some()) {
                painter.text(Pos2::new(x0 + 6.0, y + track_h / 2.0), Align2::LEFT_CENTER, "no narration audio", FontId::proportional(11.0), MUTED);
            }
            }
            // layer per komponen
            {
                let ly = track_y(n_tracks) + 6.0;
                let rows_top = ly + 24.0;
                let full_w = r.width().max(width);
                // pita adegan sebagai penanda bagian
                painter.rect_filled(Rect::from_min_size(Pos2::new(r.left(), ly), Vec2::new(full_w, 20.0)), 0.0, BG1);
                for (si, sc) in info.scenes.iter().enumerate() {
                    let band = Rect::from_min_max(Pos2::new(tx(sc.start), ly), Pos2::new(tx(sc.end), ly + 20.0));
                    painter.rect_filled(band, 0.0, if si % 2 == 0 { Color32::from_rgb(40, 34, 30) } else { Color32::from_rgb(30, 31, 38) });
                    painter.with_clip_rect(band).text(band.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, &sc.func, FontId::proportional(10.5), Color32::from_gray(150));
                }
                let head = if self.layer_next < self.layer_times.len() {
                    format!("{} LAYERS · {}/{}", if self.sec_layers { "▾" } else { "▸" }, self.layer_next, self.layer_times.len())
                } else {
                    format!("{} LAYERS · {}", if self.sec_layers { "▾" } else { "▸" }, self.layer_rows.len())
                };
                let ghead = Rect::from_min_size(Pos2::new(r.left(), ly), Vec2::new(label_w - 4.0, 20.0));
                painter.rect_filled(ghead, 0.0, BG1);
                painter.text(Pos2::new(r.left() + 8.0, ly + 10.0), Align2::LEFT_CENTER, head, FontId::proportional(11.0), Color32::from_gray(170));
                if resp.clicked() && pointer.is_some_and(|p| ghead.contains(p)) {
                    hdr_click = Some(1);
                }
                // garis putus-putus batas adegan menembus semua layer
                let guide = Stroke::new(1.0, Color32::from_gray(64));
                for sc in info.scenes.iter().skip(1) {
                    let x = tx(sc.start);
                    painter.add(egui::Shape::dashed_line(&[Pos2::new(x, ly + 20.0), Pos2::new(x, r.bottom())], guide, 4.0, 4.0));
                }
                let mut y = rows_top;
                let mut grp_toggle: Option<String> = None;
                for (gname, idxs) in &groups {
                    let collapsed = self.grp_collapsed.contains(gname);
                    let gh = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(full_w, 16.0));
                    painter.rect_filled(gh, 0.0, Color32::from_rgb(24, 25, 31));
                    painter.text(Pos2::new(r.left() + 8.0, y + 8.0), Align2::LEFT_CENTER, format!("{} {gname} · {}", if collapsed { "▸" } else { "▾" }, idxs.len()), FontId::proportional(11.0), Color32::from_gray(185));
                    if resp.clicked() && pointer.is_some_and(|p| gh.contains(p)) {
                        grp_toggle = Some(gname.clone());
                    }
                    y += 16.0;
                    if collapsed {
                        continue;
                    }
                    if let Some(sc) = info.scenes.iter().find(|s| &s.func == gname) {
                        let tint = Rect::from_min_max(Pos2::new(tx(sc.start), y), Pos2::new(tx(sc.end), y + 20.0 * idxs.len() as f32));
                        painter.rect_filled(tint, 0.0, ACCENT.linear_multiply(0.045));
                    }
                    for &ri in idxs {
                        let row = &self.layer_rows[ri];
                        let dup = self.layer_rows.iter().filter(|o| o.item.scene == row.item.scene && o.item.name == row.item.name).count() > 1;
                        let shown_name = match row.item.key.rsplit(':').next() {
                            Some(l) if dup && l.chars().all(|c| c.is_ascii_digit()) => format!("{} · L{l}", row.item.name),
                            _ => row.item.name.clone(),
                        };
                        let segs = row.segments(&self.layer_times, end);
                        let color = layer_color(&row.item.name);
                        let row_rect = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(full_w, 20.0));
                        let selected = self.layer_sel.as_deref() == Some(row.item.key.as_str());
                        let present = segs.iter().any(|s| s.t0 <= self.t && self.t < s.t1);
                        let mid = y + 10.0;
                        if selected {
                            painter.rect_filled(row_rect, 0.0, ACCENT.linear_multiply(0.12));
                        }
                        painter.line_segment([Pos2::new(r.left(), y + 19.5), Pos2::new(r.left() + full_w, y + 19.5)], Stroke::new(1.0, Color32::from_gray(26)));
                        painter.rect_filled(Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(label_w - 4.0, 20.0)), 0.0, BG2.linear_multiply(0.6));
                        painter.circle_filled(Pos2::new(r.left() + 10.0, mid), 3.5, color);
                        let gut = Rect::from_min_size(Pos2::new(r.left() + 18.0, y), Vec2::new(label_w - 40.0, 20.0));
                        painter.with_clip_rect(gut).text(Pos2::new(gut.left(), mid), Align2::LEFT_CENTER, &shown_name, FontId::proportional(11.0), if present { Color32::WHITE } else { MUTED });
                        painter.text(Pos2::new(r.left() + label_w - 14.0, mid), Align2::CENTER_CENTER, "+", FontId::proportional(14.0), if selected { ACCENT } else { MUTED });
                        // garis sambung antar keyframe animasi
                        let moving: Vec<&LayerSeg> = segs.iter().filter(|s| s.moving).collect();
                        if let (Some(f), Some(l)) = (moving.first(), moving.last()) {
                            painter.add(egui::Shape::dashed_line(&[Pos2::new(tx(f.t0), mid), Pos2::new(tx(l.t1), mid)], Stroke::new(1.0, color.linear_multiply(0.7)), 3.0, 3.0));
                        }
                        for sg in &segs {
                            let a = tx(sg.t0);
                            let rr = Rect::from_min_max(Pos2::new(a, y + 4.0), Pos2::new(tx(sg.t1).max(a + 3.0), y + 16.0));
                            painter.rect_filled(rr, 3.0, if sg.moving { color } else { color.linear_multiply(0.38) });
                            if sg.moving {
                                painter.line_segment([Pos2::new(rr.left(), mid), Pos2::new(rr.right(), mid)], Stroke::new(1.5, Color32::from_white_alpha(170)));
                                for x in [rr.left(), rr.right()] {
                                    let c = Pos2::new(x, mid);
                                    painter.add(egui::Shape::convex_polygon(vec![c + Vec2::new(0.0, -4.0), c + Vec2::new(4.0, 0.0), c + Vec2::new(0.0, 4.0), c + Vec2::new(-4.0, 0.0)], Color32::WHITE, Stroke::NONE));
                                }
                            }
                        }
                        if let Some(p) = pointer {
                            if row_rect.contains(p) {
                                layer_hover_now = Some(row.item.key.clone());
                                let (t0, t1) = row.span(&self.layer_times, end).unwrap_or((0.0, 0.0));
                                let moves: Vec<String> = segs.iter().filter(|s| s.moving).map(|s| format!("{:.1}–{:.1}", s.t0, s.t1)).collect();
                                layer_tip = Some(format!(
                                    "{} · visible {:.1}–{:.1} s · {}{}\nClick = select · double-click or + = add to Claude's context",
                                    shown_name, t0, t1,
                                    if moves.is_empty() { "static".to_string() } else { format!("animated {} s", moves.join(", ")) },
                                    row.item.frames.first().map(|f| format!(" · {}:{}", f.file, f.line)).unwrap_or_default()
                                ));
                                if resp.double_clicked() || (resp.clicked() && p.x > r.left() + label_w - 24.0 && p.x < x0) {
                                    add = Some(row.to_ctx(&self.layer_times, end));
                                } else if resp.clicked() {
                                    layer_click = Some((row.item.key.clone(), if p.x < x0 { Some(t0) } else { None }));
                                }
                            }
                        }
                        y += 20.0;
                    }
                }
                if let Some(g) = grp_toggle {
                    hdr_click = Some(2);
                    if !self.grp_collapsed.remove(&g) {
                        self.grp_collapsed.insert(g);
                    }
                }
            }
            match hdr_click {
                Some(0) => self.sec_overview = !self.sec_overview,
                Some(1) => self.sec_layers = !self.sec_layers,
                _ => {}
            }
            self.layer_hover = layer_hover_now;
            if let Some((k, seek)) = layer_click {
                self.layer_sel = Some(k);
                if let Some(t) = seek {
                    self.seek(t);
                }
            }
            // playhead
            let px = tx(self.t);
            painter.line_segment([Pos2::new(px, r.top()), Pos2::new(px, r.bottom())], Stroke::new(2.0, ACCENT));
            painter.add(egui::Shape::convex_polygon(vec![Pos2::new(px - 6.0, r.top()), Pos2::new(px + 6.0, r.top()), Pos2::new(px, r.top() + 9.0)], ACCENT, Stroke::NONE));

            // interaksi
            if resp.drag_started() {
                if let Some((kind, orig, _)) = hovered_item.take().filter(|h| !matches!(h.0, DragKind::Overlay(usize::MAX))) {
                    self.drag = Some(Drag { kind, orig, cur: orig });
                }
            }
            if let (Some(d), Some(p)) = (&mut self.drag, resp.interact_pointer_pos()) {
                d.cur = xt(p.x);
            }
            if resp.drag_stopped() {
                if let Some(d) = self.drag.take() {
                    let delta = d.cur - d.orig;
                    if delta.abs() > 0.03 {
                        let near = info.words.iter().min_by(|a, b| (a.s - d.cur).abs().total_cmp(&(b.s - d.cur).abs())).map(|w| format!(" (near word \"{}\" {:.2} s)", w.w, w.s)).unwrap_or_default();
                        let text = match d.kind {
                            DragKind::SceneStart(i) => {
                                let sc = &info.scenes[i];
                                format!("move start of scene {} from {:.2} to {:.2} s ({:+.2}){near}; {}:{}", sc.func, d.orig, d.cur, delta, sc.file, sc.line)
                            }
                            DragKind::CamKey(ci, ki) => {
                                let c = &self.probe.cameras[ci];
                                format!("move camera key #{} of scene {} from {:.2} to {:.2} s ({:+.2}){near}; {}:{}", ki + 1, c.scene, d.orig, d.cur, delta, c.file, c.line)
                            }
                            DragKind::Overlay(oi) => {
                                let o = &self.probe.overlays[oi];
                                format!("move {} \"{}\" from {:.2} to {:.2} s ({:+.2}){near}; {}:{}", o.kind, o.text, d.orig, d.cur, delta, o.file, o.line)
                            }
                        };
                        self.proposals.push(Proposal { text });
                        self.status = "Timing proposal added; send it to Claude to apply in code".into();
                    }
                }
            } else if self.drag.is_none() && hdr_click.is_none() && (resp.clicked() || (resp.dragged() && hovered_item.is_none())) {
                if let Some(p) = resp.interact_pointer_pos() {
                    if p.x >= x0 {
                        self.seek(xt(p.x));
                    }
                }
            }
            if let Some(c) = add {
                self.add_ctx(c);
            }
            if let Some((_, _, tip)) = &hovered_item {
                resp.on_hover_text(tip.clone());
            } else if let Some(tip) = layer_tip {
                resp.on_hover_text(tip);
            }
        });
    }

    // ------------------------------------------------------------ jendela
    fn windows(&mut self, ctx: &egui::Context) {
        if self.show_settings {
            let mut open = true;
            egui::Window::new("Settings").open(&mut open).default_width(520.0).show(ctx, |ui| {
                egui::Grid::new("set").num_columns(2).spacing(Vec2::new(10.0, 6.0)).show(ui, |ui| {
                    let mut row = |ui: &mut egui::Ui, l: &str, v: &mut String, hint: &str| {
                        ui.label(l);
                        ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(340.0));
                        ui.end_row();
                    };
                    row(ui, "Python", &mut self.st.python, "auto (python / py)");
                    row(ui, "Claude Code", &mut self.st.claude, "auto (claude)");
                    row(ui, "ffmpeg", &mut self.st.ffmpeg, "auto (bin/ or PATH)");
                    row(ui, "Jolteon", &mut self.st.jolteon, "auto (bin/jolteon)");
                    row(ui, "BoneDry", &mut self.st.bonedry, "auto (bin/bonedry)");
                    row(ui, "Sculta", &mut self.st.sculta, "auto (bin/sculta or npx)");
                    row(ui, "Claude model", &mut self.st.claude_model, "Claude Code default");
                    ui.label("Claude permission mode");
                    egui::ComboBox::from_id_salt("perm").selected_text(&self.st.permission_mode).show_ui(ui, |ui| {
                        for m in ["acceptEdits", "auto", "manual"] {
                            ui.selectable_value(&mut self.st.permission_mode, m.to_string(), m);
                        }
                    });
                    ui.end_row();
                    ui.label("Render workers");
                    ui.add(egui::Slider::new(&mut self.st.render_workers, 1..=16));
                    ui.end_row();
                    ui.label("UI scale");
                    if ui.add(egui::Slider::new(&mut self.st.ui_scale, 0.75..=2.0)).changed() {
                        ctx.set_zoom_factor(self.st.ui_scale);
                    }
                    ui.end_row();
                });
                ui.checkbox(&mut self.st.use_plugin_dir, "Load oputmaze skills into Claude (--plugin-dir)");
                ui.checkbox(&mut self.st.trace_hover, "Trace layers while paused (hover & layer list)");
                if let Some(ep) = &mut self.ep {
                    ui.separator();
                    ui.label(egui::RichText::new("This episode (oputmaze.json)").strong());
                    let mut paths = ep.cfg.paths.join(";");
                    ui.horizontal(|ui| {
                        ui.label("Extra PYTHONPATH");
                        if ui.add(egui::TextEdit::singleline(&mut paths).hint_text("e.g. ../../brand").desired_width(300.0)).changed() {
                            ep.cfg.paths = paths.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Script");
                        ui.text_edit_singleline(&mut ep.cfg.script);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Narration words");
                        ui.text_edit_singleline(&mut ep.cfg.words);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Audio");
                        ui.text_edit_singleline(&mut ep.cfg.audio);
                    });
                    if ui.button("Save episode & reload").clicked() {
                        let _ = ep.save_config();
                        self.restart_worker();
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        self.st.save();
                    }
                    if ui.button("Install skills to ~/.claude/skills").on_hover_text("For older Claude Code versions without --plugin-dir").clicked() {
                        self.status = match crate::doctor::install_skills() {
                            Ok(n) => format!("{n} skills installed"),
                            Err(e) => format!("Could not install skills: {e}"),
                        };
                    }
                });
            });
            if !open {
                self.st.save();
            }
            self.show_settings = open;
        }
        if self.show_doctor {
            let mut open = true;
            egui::Window::new("Tool check").open(&mut open).default_width(560.0).show(ctx, |ui| {
                for (name, ok, detail) in &self.doctor {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(if *ok { "✔" } else { "✖" }).color(if *ok { Color32::from_rgb(110, 210, 130) } else { Color32::from_rgb(240, 110, 110) }));
                        ui.label(egui::RichText::new(name).strong());
                        ui.label(egui::RichText::new(detail).small().color(MUTED));
                    });
                }
                if ui.button("Check again").clicked() {
                    self.run_doctor();
                }
                ui.label(egui::RichText::new("Windows: run scripts\\setup-windows.ps1 to install Python, pycairo, ffmpeg, Node and Claude Code.").small().color(MUTED));
            });
            self.show_doctor = open;
        }
        if self.show_render {
            let mut open = true;
            egui::Window::new("Render video").open(&mut open).default_width(460.0).show(ctx, |ui| {
                let info = self.info.clone().unwrap_or_default();
                ui.label(format!("{}x{} @ {} fps, {:.1} s → {} frames", info.w, info.h, info.fps, info.end, (info.end * info.fps) as i64));
                ui.label(format!("{} parallel workers (change in Settings)", self.st.render_workers));
                let running = self.render.as_ref().is_some_and(|j| matches!(j.stage, Stage::Frames | Stage::Mux));
                if let Some(job) = &self.render {
                    let done = job.frames_done();
                    let (frac, txt) = match &job.stage {
                        Stage::Frames => (done as f32 / job.total.max(1) as f32, format!("frame {done}/{}", job.total)),
                        Stage::Mux => (1.0, "muxing video + narration (ffmpeg)…".into()),
                        Stage::Done(_) => (1.0, "done".into()),
                        Stage::Failed(_) => (0.0, "failed".into()),
                    };
                    ui.add(egui::ProgressBar::new(frac).text(txt));
                }
                if !self.render_msg.is_empty() {
                    ui.label(egui::RichText::new(&self.render_msg).small());
                }
                ui.horizontal(|ui| {
                    if !running {
                        if ui.add_enabled(self.ep.is_some() && self.info.is_some(), egui::Button::new("Start render")).clicked() {
                            if let Some(ep) = &self.ep {
                                let name = format!("{}.mp4", ep.cfg.title.replace(' ', "_"));
                                let out = ep.root.join("export").join(name);
                                match RenderJob::start(ep, &self.st, info.fps, info.end, out) {
                                    Ok(j) => {
                                        self.render = Some(j);
                                        self.render_msg.clear();
                                    }
                                    Err(e) => self.render_msg = format!("Could not start: {e:#}"),
                                }
                            }
                        }
                    } else if ui.button("Cancel").clicked() {
                        if let Some(j) = &mut self.render {
                            j.kill();
                            j.stage = Stage::Failed("cancelled".into());
                        }
                        self.render_msg = "cancelled".into();
                    }
                    if let Some(ep) = &self.ep {
                        if ui.button("Open export folder").clicked() {
                            let d = ep.root.join("export");
                            let _ = std::fs::create_dir_all(&d);
                            open_path(&d);
                        }
                    }
                });
            });
            self.show_render = open;
        }
        if self.show_3d {
            let mut open = true;
            egui::Window::new("3D layers (Sculta · BoneDry · Jolteon)").open(&mut open).default_width(640.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(200.0);
                        ui.label(egui::RichText::new("Models in 3d/").strong());
                        for f in self.m3d_files.clone() {
                            if ui.selectable_label(self.m3d_sel.as_deref() == Some(&f), &f).clicked() {
                                self.m3d_sel = Some(f);
                                self.render_3d_preview();
                            }
                        }
                        if self.m3d_files.is_empty() {
                            ui.label(egui::RichText::new("empty").color(MUTED));
                        }
                        if ui.small_button("rescan").clicked() {
                            self.scan_3d();
                        }
                        ui.separator();
                        if ui.button("Ask Claude to build a model…").clicked() {
                            self.input = "Build a new 3D model in 3d/<name>.sculta (or .bd if it needs a rig/animation) for: ".into();
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let mut changed = false;
                        changed |= ui.add(egui::Slider::new(&mut self.m3d_az, -180.0..=180.0).text("azimuth")).drag_stopped();
                        changed |= ui.add(egui::Slider::new(&mut self.m3d_el, -30.0..=80.0).text("elevation")).drag_stopped();
                        changed |= ui.add(egui::Slider::new(&mut self.m3d_t, 0.0..=10.0).text("animation time")).drag_stopped();
                        if changed && self.m3d_sel.is_some() && !self.m3d_busy {
                            self.render_3d_preview();
                        }
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(360.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 6.0, Color32::from_rgb(120, 130, 145));
                        if let Some(tex) = &self.m3d_tex {
                            p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        if self.m3d_busy {
                            p.text(r.center(), Align2::CENTER_CENTER, "rendering…", FontId::proportional(14.0), Color32::WHITE);
                        }
                        if let Some(e) = &self.m3d_err {
                            ui.label(egui::RichText::new(e).small().color(Color32::from_rgb(240, 110, 110)));
                        }
                        ui.label(egui::RichText::new(&self.m3d_info).small().color(MUTED));
                        if let Some(sel) = self.m3d_sel.clone() {
                            if ui.button("+ Claude context").clicked() {
                                let preview = self.ep.as_ref().map(|_| format!(".oputmaze/preview3d/{}.png", sel.replace(['/', '\\', '.'], "_")));
                                self.add_ctx(Ctx::Model3d { path: sel, az: self.m3d_az, el: self.m3d_el, t: self.m3d_t, preview });
                            }
                        }
                    });
                });
            });
            self.show_3d = open;
        }
        if self.show_ref {
            let mut open = true;
            egui::Window::new("Reference video").open(&mut open).default_width(620.0).show(ctx, |ui| {
                ui.label("Provide an example video. oputmaze breaks it into scene cuts, camera moves, color palette, layout and narration rhythm. Claude then imitates the style with original assets, never copying anyone else's work.");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.ref_path).hint_text("path to a .mp4 video").desired_width(380.0));
                    if ui.button("Browse…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("video", &["mp4", "mov", "mkv", "webm"]).pick_file() {
                            self.ref_path = p.to_string_lossy().to_string();
                        }
                    }
                    if ui.add_enabled(!self.ref_busy, egui::Button::new("Analyze")).clicked() {
                        self.analyze_reference();
                    }
                });
                if self.ref_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("analyzing…");
                    });
                }
                if !self.ref_log.is_empty() {
                    egui::ScrollArea::vertical().id_salt("reflog").max_height(90.0).show(ui, |ui| {
                        ui.label(egui::RichText::new(&self.ref_log).monospace().size(10.5).color(MUTED));
                    });
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for d in self.ref_dirs.clone() {
                        if ui.selectable_label(self.ref_sel.as_deref() == Some(&d), &d).clicked() {
                            self.ref_sel = Some(d);
                            self.ref_tex = None;
                        }
                    }
                });
                if let (Some(sel), Some(ep)) = (self.ref_sel.clone(), self.ep.clone()) {
                    let dir = ep.root.join(&sel);
                    if self.ref_tex.as_ref().map(|x| &x.0) != Some(&sel) {
                        if let Ok(im) = image::open(dir.join("kontak.jpg")) {
                            let im = im.to_rgba8();
                            let ci = egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
                            self.ref_tex = Some((sel.clone(), ctx.load_texture("ref", ci, egui::TextureOptions::LINEAR)));
                        }
                    }
                    if let Some((_, tex)) = &self.ref_tex {
                        let ts = tex.size_vec2();
                        let w = ui.available_width().min(600.0);
                        ui.image((tex.id(), Vec2::new(w, w * ts.y / ts.x)));
                    }
                    let md = std::fs::read_to_string(dir.join("analisis.md")).unwrap_or_default();
                    egui::ScrollArea::vertical().id_salt("refmd").max_height(180.0).show(ui, |ui| {
                        ui.label(egui::RichText::new(md).size(12.0));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Imitate this style with Claude").clicked() {
                            self.add_ctx(Ctx::Reference { dir: sel.clone() });
                            self.input = "Imitate the rhythm, camera moves, composition and palette of this reference video for our episode (original assets only, do not copy other people's work or characters). Start from the scene at the playhead: ".into();
                        }
                        if ui.button("Open folder").clicked() {
                            open_path(&dir);
                        }
                    });
                }
            });
            self.show_ref = open;
        }
        if self.show_diff {
            let mut open = true;
            egui::Window::new("Last changes").open(&mut open).default_size([700.0, 500.0]).show(ctx, |ui| {
                egui::ScrollArea::both().show(ui, |ui| {
                    for (name, d) in &self.last_diff {
                        ui.label(egui::RichText::new(name).strong());
                        for line in d.lines() {
                            let c = if line.starts_with('+') && !line.starts_with("+++") {
                                Color32::from_rgb(120, 220, 140)
                            } else if line.starts_with('-') && !line.starts_with("---") {
                                Color32::from_rgb(240, 120, 120)
                            } else {
                                MUTED
                            };
                            ui.label(egui::RichText::new(line).monospace().size(11.0).color(c));
                        }
                        ui.separator();
                    }
                });
            });
            self.show_diff = open;
        }
    }
}
