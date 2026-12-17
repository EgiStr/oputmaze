//! Struktur data dari worker dan isi "keranjang konteks" untuk Claude.
use serde::Deserialize;

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Word {
    pub w: String,
    pub s: f32,
    pub e: f32,
    pub si: Option<i64>,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct SceneInfo {
    #[serde(rename = "fn")]
    pub func: String,
    pub si: Option<i64>,
    pub transition: Option<String>,
    pub start: f32,
    pub end: f32,
    pub note: String,
    pub file: String,
    pub line: u32,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Info {
    pub w: u32,
    pub h: u32,
    pub fps: f32,
    pub end: f32,
    pub words: Vec<Word>,
    pub scenes: Vec<SceneInfo>,
    pub script: String,
}

impl Info {
    pub fn scene_at(&self, t: f32) -> Option<usize> {
        self.scenes.iter().rposition(|s| s.start <= t + 1e-4)
    }
    pub fn sentence_at(&self, t: f32) -> Option<i64> {
        self.words.iter().rev().find(|w| w.s <= t).and_then(|w| w.si)
    }
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct CamInfo {
    pub file: String,
    pub line: u32,
    pub scene: String,
    pub keys: Vec<[f32; 4]>,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct OverlayInfo {
    pub file: String,
    pub line: u32,
    pub kind: String,
    pub scene: String,
    pub text: String,
    pub at: Option<f32>,
    pub spans: Vec<[f32; 2]>,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Probe {
    pub cameras: Vec<CamInfo>,
    pub overlays: Vec<OverlayInfo>,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Op {
    pub kind: String,
    pub bbox: [f32; 4],
    pub stack: usize,
    pub label: String,
    pub layer: String,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Comp {
    pub name: String,
    pub file: String,
    pub line: u32,
    pub params: Vec<String>,
    pub doc: String,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct FrameRef {
    pub file: String,
    pub line: u32,
    pub func: String,
    pub def_line: u32,
    pub code: String,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Hit {
    pub kind: String,
    pub bbox: [f32; 4],
    pub label: String,
    pub layer: String,
    pub frames: Vec<FrameRef>,
    pub scene: Option<serde_json::Value>,
    pub component: Option<String>,
}

impl Hit {
    pub fn scene_name(&self) -> Option<String> {
        match &self.scene {
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(v) => v.get("func").and_then(|f| f.as_str()).map(|s| s.to_string()),
            None => None,
        }
    }
}

/// Satu layer pada satu waktu cuplikan (hasil perintah `layers` worker).
#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct LayerItem {
    pub key: String,
    pub name: String,
    pub scene: Option<String>,
    pub component: Option<String>,
    pub layer: String,
    pub kind: String,
    pub n: usize,
    pub bbox: [f32; 4],
    pub frames: Vec<FrameRef>,
}

/// Satu baris timeline per-layer: kapan layer tampil dan bergerak.
#[derive(Clone, Debug)]
pub struct LayerRow {
    pub item: LayerItem,
    /// (indeks cuplikan, bbox) dalam urutan waktu.
    pub samples: Vec<(usize, [f32; 4])>,
}

/// Segmen waktu layer: tampil terus-menerus; `moving` bila kotaknya berubah.
#[derive(Clone, Copy, Debug)]
pub struct LayerSeg {
    pub t0: f32,
    pub t1: f32,
    pub moving: bool,
}

impl LayerRow {
    /// Pecah menjadi segmen (cuplikan berurutan digabung); `times` = waktu tiap cuplikan.
    pub fn segments(&self, times: &[f32], end: f32) -> Vec<LayerSeg> {
        let mut out: Vec<LayerSeg> = vec![];
        for (k, (i, bb)) in self.samples.iter().enumerate() {
            let t0 = times[*i];
            let t1 = times.get(i + 1).copied().unwrap_or(end).min(end).max(t0);
            let consecutive = k > 0 && self.samples[k - 1].0 + 1 == *i;
            let moving = consecutive && self.samples[k - 1].1.iter().zip(bb).any(|(a, b)| (a - b).abs() > 1.5);
            match out.last_mut() {
                Some(last) if consecutive && last.moving == moving => last.t1 = t1,
                _ => out.push(LayerSeg { t0, t1, moving }),
            }
        }
        out
    }

    pub fn to_ctx(&self, times: &[f32], end: f32) -> Ctx {
        let (t0, t1) = self.span(times, end).unwrap_or((0.0, 0.0));
        let mut bbox = self.samples.first().map(|s| s.1).unwrap_or_default();
        for (_, b) in &self.samples {
            bbox = [bbox[0].min(b[0]), bbox[1].min(b[1]), bbox[2].max(b[2]), bbox[3].max(b[3])];
        }
        let moves = self.segments(times, end).iter().filter(|s| s.moving).map(|s| [s.t0, s.t1]).collect();
        Ctx::LayerSpan { name: self.item.name.clone(), scene: self.item.scene.clone(), t0, t1, moves, bbox, frames: self.item.frames.clone() }
    }

    pub fn span(&self, times: &[f32], end: f32) -> Option<(f32, f32)> {
        let a = self.samples.first()?.0;
        let b = self.samples.last()?.0;
        Some((times[a], times.get(b + 1).copied().unwrap_or(end).min(end)))
    }
}

/// Satu butir konteks yang ikut ke pesan Claude.
#[derive(Clone, Debug)]
pub enum Ctx {
    Layer { label: String, t: f32, bbox: [f32; 4], scene: Option<String>, frames: Vec<FrameRef>, crop: Option<String> },
    Scene { name: String, start: f32, end: f32, file: String, line: u32, note: String },
    Range { t0: f32, t1: f32 },
    Camera { scene: String, file: String, line: u32, keys: Vec<[f32; 4]> },
    Overlay { kind: String, text: String, at: Option<f32>, file: String, line: u32 },
    Word { i: usize, w: String, s: f32, e: f32, si: Option<i64> },
    Component { name: String, file: String, line: u32, doc: String },
    LayerSpan { name: String, scene: Option<String>, t0: f32, t1: f32, moves: Vec<[f32; 2]>, bbox: [f32; 4], frames: Vec<FrameRef> },
    Model3d { path: String, az: f32, el: f32, t: f32, preview: Option<String> },
    Reference { dir: String },
}

fn fr(f: &str, l: u32) -> String {
    format!("{f}:{l}")
}

impl Ctx {
    pub fn title(&self) -> String {
        match self {
            Ctx::Layer { label, t, .. } => format!("◈ {label} @{t:.2}"),
            Ctx::Scene { name, .. } => format!("▭ {name}"),
            Ctx::Range { t0, t1 } => format!("⟷ {t0:.2}–{t1:.2} s"),
            Ctx::Camera { scene, .. } => format!("🎥 camera {scene}"),
            Ctx::Overlay { kind, text, .. } => format!("🏷 {kind}: {}", text.chars().take(18).collect::<String>()),
            Ctx::Word { w, s, .. } => format!("“{w}” {s:.2}"),
            Ctx::Component { name, .. } => format!("🔧 {name}()"),
            Ctx::LayerSpan { name, t0, t1, .. } => format!("◈ {name} {t0:.1}–{t1:.1}s"),
            Ctx::Model3d { path, .. } => format!("📦 {path}"),
            Ctx::Reference { dir } => format!("🎞 reference {dir}"),
        }
    }

    pub fn same(&self, o: &Ctx) -> bool {
        self.title() == o.title()
    }

    /// Ringkasan untuk Claude (Markdown).
    pub fn describe(&self, img_w: u32, img_h: u32) -> String {
        match self {
            Ctx::Layer { label, t, bbox, scene, frames, crop } => {
                let mut s = format!(
                    "Layer `{label}` pada t={t:.2} dtk{}; kotak x={:.0}..{:.0}, y={:.0}..{:.0} (frame {img_w}x{img_h})",
                    scene.as_ref().map(|s| format!(" (adegan {s})")).unwrap_or_default(),
                    bbox[0], bbox[2], bbox[1], bbox[3]
                );
                for (i, f) in frames.iter().take(4).enumerate() {
                    let role = if i == 0 { "digambar di" } else { "dipanggil dari" };
                    s += &format!("\n   - {role} {} dalam {}(): `{}`", fr(&f.file, f.line), f.func, f.code);
                }
                if let Some(c) = crop {
                    s += &format!("\n   - potongan gambar layer: {c} (bisa dibaca dengan Read)");
                }
                s
            }
            Ctx::Scene { name, start, end, file, line, note } => {
                format!("Adegan `{name}` ({start:.2}–{end:.2} dtk), definisi {}{}", fr(file, *line), if note.is_empty() { String::new() } else { format!(" — {note}") })
            }
            Ctx::Range { t0, t1 } => format!("Rentang waktu {t0:.2}–{t1:.2} dtk"),
            Ctx::Camera { scene, file, line, keys } => {
                let k: Vec<String> = keys.iter().map(|k| format!("({:.2} dtk, zoom {:.2}, x {:.0}, y {:.0})", k[0], k[1], k[2], k[3])).collect();
                format!("Kamera adegan `{scene}` di {}: kunci {}", fr(file, *line), k.join(", "))
            }
            Ctx::Overlay { kind, text, at, file, line } => {
                format!("{kind} \"{text}\"{} di {}", at.map(|a| format!(" muncul {a:.2} dtk")).unwrap_or_default(), fr(file, *line))
            }
            Ctx::Word { i, w, s, e, si } => {
                format!("Kata narasi #{i} \"{w}\" ({s:.2}–{e:.2} dtk{})", si.map(|x| format!(", kalimat {x}")).unwrap_or_default())
            }
            Ctx::Component { name, file, line, doc } => {
                format!("Komponen `{name}()` di {}{}", fr(file, *line), if doc.is_empty() { String::new() } else { format!(" — {doc}") })
            }
            Ctx::LayerSpan { name, scene, t0, t1, moves, bbox, frames } => {
                let mut s = format!(
                    "Layer `{name}`{} tampil {t0:.2}–{t1:.2} dtk; kotak x={:.0}..{:.0}, y={:.0}..{:.0} (frame {img_w}x{img_h})",
                    scene.as_ref().map(|s| format!(" (adegan {s})")).unwrap_or_default(),
                    bbox[0], bbox[2], bbox[1], bbox[3]
                );
                if moves.is_empty() {
                    s += "; diam (tidak beranimasi)";
                } else {
                    let m: Vec<String> = moves.iter().map(|m| format!("{:.2}–{:.2}", m[0], m[1])).collect();
                    s += &format!("; beranimasi (kotaknya berubah) pada {} dtk", m.join(", "));
                }
                for (i, f) in frames.iter().take(4).enumerate() {
                    let role = if i == 0 { "digambar di" } else { "dipanggil dari" };
                    s += &format!("\n   - {role} {} dalam {}(): `{}`", fr(&f.file, f.line), f.func, f.code);
                }
                s
            }
            Ctx::Model3d { path, az, el, t, preview } => format!(
                "Model 3D `{path}` (az {az:.0}°, el {el:.0}°, t {t:.2}){}",
                preview.as_ref().map(|p| format!("; pratinjau: {p}")).unwrap_or_default()
            ),
            Ctx::Reference { dir } => format!("Video referensi: baca {dir}/resep.json dan {dir}/analisis.md (lembar kontak: {dir}/kontak.jpg)"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Proposal {
    pub text: String,
}
