//! Layer 3D: .sculta (Sculta) / .bd (BoneDry) / .glb → pose pada waktu t → render Jolteon.
//!
//! Jolteon hanya merender gambar diam dan tidak menjalankan skinning, jadi oputmaze:
//! 1. mengambil sampel animasi glTF pada detik t (translation/rotation/scale per node),
//! 2. "memanggang" skinning ke posisi verteks,
//! 3. menaruh kamera tetap (dari batas gabungan seluruh animasi) supaya tidak goyang antar frame,
//! 4. menulis glb statis lalu memanggil `jolteon render`.
use anyhow::{Context, Result, anyhow, bail};
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths;

#[derive(Debug, Clone)]
pub struct Render3dArgs {
    pub input: PathBuf,
    pub out: PathBuf,
    pub w: u32,
    pub h: u32,
    pub az: f32,
    pub el: f32,
    pub fill: f32,
    pub mode: String,
    pub t: Option<f32>,
    pub lens: Option<f32>,
    pub cache: Option<PathBuf>,
    pub anim: Option<String>,
    pub transparent: bool,
}

impl Default for Render3dArgs {
    fn default() -> Self {
        Self {
            input: PathBuf::new(),
            out: PathBuf::from("out.png"),
            w: 512,
            h: 512,
            az: 32.0,
            el: 18.0,
            fill: 0.72,
            mode: "fast".into(),
            t: None,
            lens: None,
            cache: None,
            anim: None,
            transparent: true,
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<Render3dArgs> {
    let mut a = Render3dArgs::default();
    let mut i = 0;
    let next = |i: &mut usize| -> Result<String> {
        *i += 1;
        args.get(*i).cloned().ok_or_else(|| anyhow!("argumen kurang setelah {}", args[*i - 1]))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--in" => a.input = PathBuf::from(next(&mut i)?),
            "--out" => a.out = PathBuf::from(next(&mut i)?),
            "--res" => {
                let v = next(&mut i)?;
                let (w, h) = v.split_once('x').ok_or_else(|| anyhow!("--res harus WxH"))?;
                a.w = w.parse()?;
                a.h = h.parse()?;
            }
            "--az" => a.az = next(&mut i)?.parse()?,
            "--el" => a.el = next(&mut i)?.parse()?,
            "--fill" => a.fill = next(&mut i)?.parse()?,
            "--mode" => a.mode = next(&mut i)?,
            "--t" => a.t = Some(next(&mut i)?.parse()?),
            "--lens" => a.lens = Some(next(&mut i)?.parse()?),
            "--cache" => a.cache = Some(PathBuf::from(next(&mut i)?)),
            "--anim" => a.anim = Some(next(&mut i)?),
            "--opaque" => a.transparent = false,
            other if a.input.as_os_str().is_empty() && !other.starts_with("--") => a.input = PathBuf::from(other),
            other => bail!("argumen tidak dikenal: {other}"),
        }
        i += 1;
    }
    if a.input.as_os_str().is_empty() {
        bail!("pakai: oputmaze render3d --in model.(sculta|bd|glb) --out x.png [--res WxH --az --el --fill --mode --t detik --lens mm --cache dir]");
    }
    Ok(a)
}

fn sha1_hex(bytes: &[u8]) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(bytes);
    h.digest().to_string()
}

fn cache_dir(a: &Render3dArgs) -> PathBuf {
    let d = a.cache.clone().unwrap_or_else(|| std::env::temp_dir().join("oputmaze-cache3d"));
    let _ = std::fs::create_dir_all(&d);
    d
}

fn run(cmd: &mut Command, what: &str) -> Result<String> {
    paths::no_window(cmd);
    let out = cmd.output().with_context(|| format!("gagal menjalankan {what}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        bail!("{what} gagal ({}):\n{}", out.status, tail(&text, 1500));
    }
    Ok(text)
}

fn tail(s: &str, n: usize) -> String {
    if s.len() <= n { s.to_string() } else { s[s.len() - n..].to_string() }
}

/// Sumber (.sculta/.bd/.glb) → path glb (dibuat & di-cache bila perlu).
pub fn to_glb(input: &Path, cache: &Path) -> Result<PathBuf> {
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "glb" {
        return Ok(input.to_path_buf());
    }
    let src = std::fs::read(input).with_context(|| format!("tidak bisa membaca {}", input.display()))?;
    let key = sha1_hex(&[src.as_slice(), ext.as_bytes(), input.to_string_lossy().as_bytes()].concat());
    let out = cache.join(format!("{key}.glb"));
    if out.is_file() {
        return Ok(out);
    }
    let abs_in = std::fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    let abs_out = std::path::absolute(&out).unwrap_or(out.clone());
    match ext.as_str() {
        "sculta" => {
            let mut cmd = if let Some(exe) = paths::find_tool("sculta", &std::env::var("OPUTMAZE_SCULTA").unwrap_or_default()) {
                Command::new(exe)
            } else {
                let npx = which::which("npx").map_err(|_| anyhow!("Sculta tidak ditemukan: taruh sculta di bin/ atau pasang Node.js (npx)"))?;
                let mut c = Command::new(npx);
                c.args(["-y", "-p", "sculta-3d", "sculta"]);
                c
            };
            cmd.args(["eval", "--strict", "--scene", "--out"]).arg(&abs_out).arg(&abs_in);
            if let Some(d) = abs_in.parent() {
                cmd.current_dir(d);
            }
            run(&mut cmd, "sculta")?;
        }
        "bd" => {
            let exe = paths::find_tool("bonedry", &std::env::var("OPUTMAZE_BONEDRY").unwrap_or_default())
                .ok_or_else(|| anyhow!("BoneDry tidak ditemukan (bin/bonedry)"))?;
            let mut cmd = Command::new(exe);
            cmd.args(["eval", "--out"]).arg(&abs_out).args(["--format", "glb"]).arg(&abs_in);
            if let Some(d) = abs_in.parent() {
                cmd.current_dir(d);
            }
            run(&mut cmd, "bonedry")?;
        }
        "gltf" => bail!("pakai .glb (glTF biner); .gltf dengan berkas terpisah belum didukung"),
        _ => bail!("format 3D tidak dikenal: .{ext} (pakai .sculta, .bd, atau .glb)"),
    }
    if !out.is_file() {
        bail!("alat 3D selesai tetapi {} tidak dibuat", out.display());
    }
    Ok(out)
}

// ------------------------------------------------------------------ glb mentah
struct Glb {
    json: Value,
    bin: Vec<u8>,
}

fn read_glb(bytes: &[u8]) -> Result<Glb> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        bail!("bukan berkas glb");
    }
    let mut off = 12;
    let mut json = None;
    let mut bin = Vec::new();
    while off + 8 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[off..off + 4].try_into()?) as usize;
        let ty = &bytes[off + 4..off + 8];
        let data = bytes.get(off + 8..off + 8 + len).ok_or_else(|| anyhow!("chunk glb terpotong"))?;
        if ty == b"JSON" {
            json = Some(serde_json::from_slice(data)?);
        } else if ty == b"BIN\0" {
            bin = data.to_vec();
        }
        off += 8 + len;
    }
    Ok(Glb { json: json.ok_or_else(|| anyhow!("glb tanpa JSON"))?, bin })
}

fn write_glb(g: &Glb) -> Vec<u8> {
    let mut js = serde_json::to_vec(&g.json).unwrap();
    while js.len() % 4 != 0 {
        js.push(b' ');
    }
    let mut bin = g.bin.clone();
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + js.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(js.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&js);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
    }
    out
}

// ------------------------------------------------------------------ pose
#[derive(Clone, Copy, Debug)]
struct Trs {
    t: Vec3,
    r: Quat,
    s: Vec3,
}

impl Trs {
    fn mat(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s, self.r, self.t)
    }
}

struct Model {
    doc: gltf::Document,
    buffers: Vec<gltf::buffer::Data>,
    rest: Vec<Trs>,
    parents: Vec<Option<usize>>,
    roots: Vec<usize>,
}

impl Model {
    fn load(bytes: &[u8]) -> Result<Self> {
        let (doc, buffers, _images) = gltf::import_slice(bytes).context("glb tidak valid")?;
        let n = doc.nodes().count();
        let mut rest = Vec::with_capacity(n);
        let mut parents = vec![None; n];
        for node in doc.nodes() {
            let (t, r, s) = node.transform().decomposed();
            rest.push(Trs { t: Vec3::from(t), r: Quat::from_array(r), s: Vec3::from(s) });
            for c in node.children() {
                parents[c.index()] = Some(node.index());
            }
        }
        let roots: Vec<usize> = match doc.default_scene().or_else(|| doc.scenes().next()) {
            Some(sc) => sc.nodes().map(|n| n.index()).collect(),
            None => (0..n).filter(|i| parents[*i].is_none()).collect(),
        };
        Ok(Self { doc, buffers, rest, parents, roots })
    }

    fn anim_index(&self, name: Option<&str>) -> Option<usize> {
        let anims: Vec<_> = self.doc.animations().collect();
        if anims.is_empty() {
            return None;
        }
        if let Some(nm) = name {
            if let Some(a) = anims.iter().find(|a| a.name() == Some(nm)) {
                return Some(a.index());
            }
            if let Ok(i) = nm.parse::<usize>() {
                if i < anims.len() {
                    return Some(i);
                }
            }
        }
        Some(0)
    }

    fn duration(&self, ai: usize) -> f32 {
        let anim = self.doc.animations().nth(ai).unwrap();
        let mut d: f32 = 0.0;
        for ch in anim.channels() {
            let r = ch.reader(|b| Some(&self.buffers[b.index()]));
            if let Some(inp) = r.read_inputs() {
                for v in inp {
                    d = d.max(v);
                }
            }
        }
        d
    }

    fn pose(&self, ai: Option<usize>, t: f32) -> Vec<Trs> {
        let mut p = self.rest.clone();
        let Some(ai) = ai else { return p };
        let anim = self.doc.animations().nth(ai).unwrap();
        let dur = self.duration(ai);
        let t = if dur > 0.0 { t.rem_euclid(dur + 1e-6).min(dur) } else { 0.0 };
        for ch in anim.channels() {
            let node = ch.target().node().index();
            let r = ch.reader(|b| Some(&self.buffers[b.index()]));
            let Some(inp) = r.read_inputs() else { continue };
            let times: Vec<f32> = inp.collect();
            if times.is_empty() {
                continue;
            }
            let interp = ch.sampler().interpolation();
            let cubic = interp == gltf::animation::Interpolation::CubicSpline;
            let step = interp == gltf::animation::Interpolation::Step;
            // indeks & faktor
            let (i0, i1, f) = {
                let mut k = 0;
                while k + 1 < times.len() && times[k + 1] <= t {
                    k += 1;
                }
                if t <= times[0] {
                    (0, 0, 0.0)
                } else if k + 1 >= times.len() {
                    (k, k, 0.0)
                } else {
                    let span = (times[k + 1] - times[k]).max(1e-9);
                    (k, k + 1, if step { 0.0 } else { (t - times[k]) / span })
                }
            };
            let pick = |v: &Vec<[f32; 4]>, i: usize| -> [f32; 4] { if cubic { v[i * 3 + 1] } else { v[i] } };
            let pick3 = |v: &Vec<[f32; 3]>, i: usize| -> [f32; 3] { if cubic { v[i * 3 + 1] } else { v[i] } };
            use gltf::animation::util::ReadOutputs;
            match r.read_outputs() {
                Some(ReadOutputs::Translations(it)) => {
                    let v: Vec<[f32; 3]> = it.collect();
                    if v.len() >= times.len() {
                        p[node].t = Vec3::from(pick3(&v, i0)).lerp(Vec3::from(pick3(&v, i1)), f);
                    }
                }
                Some(ReadOutputs::Scales(it)) => {
                    let v: Vec<[f32; 3]> = it.collect();
                    if v.len() >= times.len() {
                        p[node].s = Vec3::from(pick3(&v, i0)).lerp(Vec3::from(pick3(&v, i1)), f);
                    }
                }
                Some(ReadOutputs::Rotations(it)) => {
                    let v: Vec<[f32; 4]> = it.into_f32().collect();
                    if v.len() >= times.len() {
                        let a = Quat::from_array(pick(&v, i0)).normalize();
                        let b = Quat::from_array(pick(&v, i1)).normalize();
                        p[node].r = a.slerp(b, f).normalize();
                    }
                }
                _ => {}
            }
        }
        p
    }

    fn world(&self, local: &[Trs]) -> Vec<Mat4> {
        let n = local.len();
        let mut w = vec![Mat4::IDENTITY; n];
        let mut done = vec![false; n];
        fn go(i: usize, m: &Model, local: &[Trs], w: &mut Vec<Mat4>, done: &mut Vec<bool>) -> Mat4 {
            if done[i] {
                return w[i];
            }
            let pm = match m.parents[i] {
                Some(p) => go(p, m, local, w, done),
                None => Mat4::IDENTITY,
            };
            w[i] = pm * local[i].mat();
            done[i] = true;
            w[i]
        }
        for i in 0..n {
            go(i, self, local, &mut w, &mut done);
        }
        w
    }

    /// Posisi & normal hasil skinning dalam ruang lokal node mesh. Untuk mesh tanpa skin: None.
    fn skinned_prim(
        &self,
        node: &gltf::Node,
        prim: &gltf::Primitive,
        world: &[Mat4],
    ) -> Option<(Vec<[f32; 3]>, Option<Vec<[f32; 3]>>)> {
        let skin = node.skin()?;
        let sr = skin.reader(|b| Some(&self.buffers[b.index()]));
        let ibms: Vec<Mat4> = match sr.read_inverse_bind_matrices() {
            Some(it) => it.map(|m| Mat4::from_cols_array_2d(&m)).collect(),
            None => vec![Mat4::IDENTITY; skin.joints().count()],
        };
        let joints: Vec<Mat4> = skin.joints().zip(ibms.iter()).map(|(j, ibm)| world[j.index()] * *ibm).collect();
        let inv_node = world[node.index()].inverse();
        let pr = prim.reader(|b| Some(&self.buffers[b.index()]));
        let pos: Vec<[f32; 3]> = pr.read_positions()?.collect();
        let nrm: Option<Vec<[f32; 3]>> = pr.read_normals().map(|i| i.collect());
        let js: Vec<[u16; 4]> = pr.read_joints(0)?.into_u16().collect();
        let ws: Vec<[f32; 4]> = pr.read_weights(0)?.into_f32().collect();
        let mut out_p = Vec::with_capacity(pos.len());
        let mut out_n = nrm.as_ref().map(|n| Vec::with_capacity(n.len()));
        for (vi, p) in pos.iter().enumerate() {
            let jj = js.get(vi).copied().unwrap_or([0; 4]);
            let ww = ws.get(vi).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]);
            let mut m = Mat4::ZERO;
            let mut sum = 0.0;
            for k in 0..4 {
                if ww[k] > 0.0 {
                    if let Some(jm) = joints.get(jj[k] as usize) {
                        m += *jm * ww[k];
                        sum += ww[k];
                    }
                }
            }
            if sum <= 0.0 {
                m = world[node.index()];
            } else if (sum - 1.0).abs() > 1e-3 {
                m = m * (1.0 / sum);
            }
            let local = inv_node * m;
            out_p.push(local.transform_point3(Vec3::from(*p)).to_array());
            if let (Some(on), Some(nn)) = (out_n.as_mut(), nrm.as_ref()) {
                let v = local.transform_vector3(Vec3::from(nn[vi])).normalize_or_zero();
                on.push(v.to_array());
            }
        }
        Some((out_p, out_n))
    }

    /// AABB dunia untuk satu pose.
    fn bounds(&self, local: &[Trs]) -> (Vec3, Vec3) {
        let world = self.world(local);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for node in self.doc.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            for prim in mesh.primitives() {
                let pts: Vec<Vec3> = if let Some((p, _)) = self.skinned_prim(&node, &prim, &world) {
                    p.into_iter().map(|q| world[node.index()].transform_point3(Vec3::from(q))).collect()
                } else {
                    let pr = prim.reader(|b| Some(&self.buffers[b.index()]));
                    match pr.read_positions() {
                        Some(it) => it.map(|q| world[node.index()].transform_point3(Vec3::from(q))).collect(),
                        None => vec![],
                    }
                };
                for q in pts {
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
            }
        }
        if !lo.is_finite() {
            return (Vec3::splat(-0.5), Vec3::splat(0.5));
        }
        (lo, hi)
    }
}

fn push_vec3_accessor(g: &mut Glb, data: &[[f32; 3]], with_minmax: bool) -> usize {
    while g.bin.len() % 4 != 0 {
        g.bin.push(0);
    }
    let off = g.bin.len();
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in data {
        for k in 0..3 {
            g.bin.extend_from_slice(&v[k].to_le_bytes());
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let bvs = g.json["bufferViews"].as_array_mut().unwrap();
    bvs.push(json!({"buffer": 0, "byteOffset": off, "byteLength": data.len() * 12, "target": 34962}));
    let bv = bvs.len() - 1;
    let mut acc = json!({"bufferView": bv, "componentType": 5126, "count": data.len(), "type": "VEC3"});
    if with_minmax && !data.is_empty() {
        acc["min"] = json!(lo);
        acc["max"] = json!(hi);
    }
    let accs = g.json["accessors"].as_array_mut().unwrap();
    accs.push(acc);
    accs.len() - 1
}

/// Buat glb statis: pose pada t, skin dipanggang, animasi dibuang, kamera tetap ditambahkan.
pub fn posed_glb(bytes: &[u8], t: Option<f32>, anim: Option<&str>, az: f32, el: f32, fill: f32, aspect: f32, lens: Option<f32>) -> Result<Vec<u8>> {
    let model = Model::load(bytes)?;
    let mut g = read_glb(bytes)?;
    let ai = model.anim_index(anim);
    let local = model.pose(ai, t.unwrap_or(0.0));
    let world = model.world(&local);

    // batas gabungan seluruh animasi → kamera tidak goyang
    let (mut lo, mut hi) = model.bounds(&model.rest);
    if let Some(ai) = ai {
        let d = model.duration(ai);
        for k in 0..=8 {
            let (a, b) = model.bounds(&model.pose(Some(ai), d * k as f32 / 8.0));
            lo = lo.min(a);
            hi = hi.max(b);
        }
    }

    if g.json.get("bufferViews").is_none() {
        g.json["bufferViews"] = json!([]);
    }
    if g.json.get("accessors").is_none() {
        g.json["accessors"] = json!([]);
    }

    // node TRS
    for (i, trs) in local.iter().enumerate() {
        let n = &mut g.json["nodes"][i];
        if let Some(o) = n.as_object_mut() {
            o.remove("matrix");
            o.insert("translation".into(), json!(trs.t.to_array()));
            o.insert("rotation".into(), json!(trs.r.to_array()));
            o.insert("scale".into(), json!(trs.s.to_array()));
        }
    }
    // skin → verteks dipanggang
    let mut cloned: HashMap<usize, usize> = HashMap::new();
    for node in model.doc.nodes() {
        let (Some(mesh), Some(_)) = (node.mesh(), node.skin()) else { continue };
        let mut mesh_json = g.json["meshes"][mesh.index()].clone();
        for (pi, prim) in mesh.primitives().enumerate() {
            let Some((p, n)) = model.skinned_prim(&node, &prim, &world) else { continue };
            let pa = push_vec3_accessor(&mut g, &p, true);
            let attrs = &mut mesh_json["primitives"][pi]["attributes"];
            attrs["POSITION"] = json!(pa);
            if let Some(n) = n {
                let na = push_vec3_accessor(&mut g, &n, false);
                attrs["NORMAL"] = json!(na);
            }
            if let Some(o) = attrs.as_object_mut() {
                o.retain(|k, _| !k.starts_with("JOINTS_") && !k.starts_with("WEIGHTS_") && k != "TANGENT");
            }
        }
        let meshes = g.json["meshes"].as_array_mut().unwrap();
        meshes.push(mesh_json);
        let mi = meshes.len() - 1;
        cloned.insert(node.index(), mi);
    }
    for (ni, mi) in &cloned {
        let n = g.json["nodes"][*ni].as_object_mut().unwrap();
        n.insert("mesh".into(), json!(mi));
        n.remove("skin");
    }
    if let Some(o) = g.json.as_object_mut() {
        o.remove("animations");
        o.remove("skins");
    }

    // kamera tetap
    let center = (lo + hi) * 0.5;
    let radius = ((hi - lo) * 0.5).length().max(1e-3);
    let lens_mm = lens.unwrap_or(50.0);
    let sensor_h = if aspect >= 1.0 { 36.0 / aspect } else { 36.0 };
    let yfov = 2.0 * (sensor_h * 0.5 / lens_mm).atan();
    let half_min = if aspect >= 1.0 { yfov * 0.5 } else { (aspect * (yfov * 0.5).tan()).atan() };
    let dist = radius / (half_min.sin() * fill.clamp(0.1, 1.0));
    let (az_r, el_r) = (az.to_radians(), el.to_radians());
    let dir = Vec3::new(az_r.sin() * el_r.cos(), el_r.sin(), az_r.cos() * el_r.cos());
    let eye = center + dir * dist;
    let view = Mat4::look_at_rh(eye, center, Vec3::Y);
    let cam_world = view.inverse();
    let (_, rot, _) = cam_world.to_scale_rotation_translation();
    let cams = g.json.as_object_mut().unwrap().entry("cameras").or_insert(json!([]));
    let cams = cams.as_array_mut().unwrap();
    cams.clear();
    cams.push(json!({"type": "perspective", "perspective": {"yfov": yfov, "aspectRatio": aspect, "znear": (dist * 0.01).max(0.001), "zfar": dist * 20.0 + radius * 4.0}}));
    // buang kamera lama dari node
    for n in g.json["nodes"].as_array_mut().unwrap() {
        if let Some(o) = n.as_object_mut() {
            o.remove("camera");
        }
    }
    let nodes = g.json["nodes"].as_array_mut().unwrap();
    nodes.push(json!({"name": "oputmaze_cam", "camera": 0, "translation": eye.to_array(), "rotation": rot.to_array()}));
    let cam_node = nodes.len() - 1;
    let scene_ix = g.json.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    if let Some(sc) = g.json["scenes"].get_mut(scene_ix) {
        sc["nodes"].as_array_mut().map(|a| a.push(json!(cam_node)));
    }
    let blen = g.bin.len();
    if let Some(b) = g.json["buffers"].get_mut(0) {
        b["byteLength"] = json!(blen);
    } else if blen > 0 {
        g.json["buffers"] = json!([{"byteLength": blen}]);
    }
    let _ = &model.roots;
    Ok(write_glb(&g))
}

pub fn render3d(a: &Render3dArgs) -> Result<()> {
    let cache = cache_dir(a);
    let glb = to_glb(&a.input, &cache)?;
    let bytes = std::fs::read(&glb)?;
    let aspect = a.w as f32 / a.h.max(1) as f32;
    let posed = posed_glb(&bytes, a.t, a.anim.as_deref(), a.az, a.el, a.fill, aspect, a.lens)?;
    let key = sha1_hex(&posed);
    let posed_path = cache.join(format!("pose_{key}.glb"));
    std::fs::write(&posed_path, &posed)?;
    let jolteon = paths::find_tool("jolteon", &std::env::var("OPUTMAZE_JOLTEON").unwrap_or_default())
        .ok_or_else(|| anyhow!("Jolteon tidak ditemukan (bin/jolteon)"))?;
    if let Some(p) = a.out.parent() {
        if !p.as_os_str().is_empty() {
            std::fs::create_dir_all(p)?;
        }
    }
    let mut cmd = Command::new(jolteon);
    cmd.arg("render").arg(&posed_path).args(["--mode", &a.mode, "--res", &format!("{}x{}", a.w, a.h), "--no-strict"]);
    if a.transparent {
        cmd.arg("--transparent");
    }
    cmd.arg("--out").arg(&a.out);
    run(&mut cmd, "jolteon")?;
    let _ = std::fs::remove_file(&posed_path);
    if !a.out.is_file() {
        bail!("jolteon tidak menulis {}", a.out.display());
    }
    Ok(())
}

/// Info singkat model untuk panel 3D.
pub fn inspect(path: &Path, cache: &Path) -> Result<String> {
    let glb = to_glb(path, cache)?;
    let bytes = std::fs::read(&glb)?;
    let m = Model::load(&bytes)?;
    let anims: Vec<String> = m
        .doc
        .animations()
        .map(|a| format!("{} ({:.2} dtk)", a.name().unwrap_or("anim"), m.duration(a.index())))
        .collect();
    let (lo, hi) = m.bounds(&m.rest);
    Ok(format!(
        "{} node, {} mesh, {} skin, animasi: {}\nukuran: {:.2} x {:.2} x {:.2}",
        m.doc.nodes().count(),
        m.doc.meshes().count(),
        m.doc.skins().count(),
        if anims.is_empty() { "-".into() } else { anims.join(", ") },
        hi.x - lo.x,
        hi.y - lo.y,
        hi.z - lo.z
    ))
}
