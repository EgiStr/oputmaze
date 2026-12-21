// oputmaze — editor video AI-first. Lisensi GPL-3.0-or-later.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod chat_ui;
mod theme;
mod audio;
mod claude;
mod doctor;
mod episode;
mod model;
mod paths;
mod render;
mod settings;
mod three_d;
mod worker;

use std::path::PathBuf;

const HELP: &str = "oputmaze — editor video AI-first untuk Claude Code

Pakai:
  oputmaze [folder-episode]            buka aplikasi
  oputmaze check <folder-episode> [--png out.png]
                                       uji episode tanpa GUI (worker, gambar, klik, kamera), keluaran JSON
  oputmaze render <folder-episode> [--out video.mp4] [--workers N]
                                       render video penuh lewat skrip episode + ffmpeg
  oputmaze render3d --in model.(sculta|bd|glb) --out x.png [--res WxH --az --el --fill --mode fast|realtime|pt --t detik --lens mm --cache dir --opaque]
                                       render layer 3D (pose animasi pada detik t)
  oputmaze ask <folder-episode> \"permintaan\"
                                       satu giliran Claude Code tanpa GUI (untuk uji)
  oputmaze doctor                      cek Python, pycairo, Claude Code, ffmpeg, alat 3D
  oputmaze --version
";

#[cfg(windows)]
fn attach_console() {
    // exe GUI tidak punya konsol; sambungkan ke konsol induk supaya perintah CLI bisa mencetak
    // Kalau keluaran sudah diarahkan (pipa/berkas, mis. dari Claude Code atau `| Out-Host`), biarkan.
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn GetStdHandle(n: u32) -> *mut core::ffi::c_void;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() || h as isize == -1 {
            AttachConsole(0xFFFF_FFFF);
        }
    }
}
#[cfg(not(windows))]
fn attach_console() {}

fn fail(e: anyhow::Error) -> ! {
    eprintln!("error: {e:#}");
    std::process::exit(1);
}

fn opt(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn native_options(renderer: eframe::Renderer) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("oputmaze")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/brand/oputmaze-256.png")).expect("icon png"))
            .with_inner_size([1600.0, 960.0])
            .with_min_inner_size([1000.0, 640.0]),
        renderer,
        ..Default::default()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("");
    match cmd {
        "--version" | "-V" | "version" => {
            attach_console();
            println!("oputmaze {}", env!("CARGO_PKG_VERSION"));
        }
        "--help" | "-h" | "help" => {
            attach_console();
            print!("{HELP}");
        }
        "render3d" => {
            attach_console();
            if let Err(e) = three_d::parse_args(&args[1..]).and_then(|a| three_d::render3d(&a)) {
                fail(e);
            }
        }
        "doctor" => {
            attach_console();
            let st = settings::Settings::load();
            let mut bad = 0;
            for (n, ok, d) in doctor::check(&st) {
                println!("{} {n}: {d}", if ok { "OK " } else { "ERR" });
                if !ok {
                    bad += 1;
                }
            }
            std::process::exit(if bad > 0 { 2 } else { 0 });
        }
        "check" => {
            attach_console();
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| fail(anyhow::anyhow!("folder episode?")));
            match doctor::check_episode(&dir, opt(&args, "--png").map(PathBuf::from)) {
                Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap()),
                Err(e) => fail(e),
            }
        }
        "render" => {
            attach_console();
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| fail(anyhow::anyhow!("folder episode?")));
            let mut st = settings::Settings::load();
            if let Some(n) = opt(&args, "--workers").and_then(|v| v.parse().ok()) {
                st.render_workers = n;
            }
            let r = (|| -> anyhow::Result<PathBuf> {
                let ep = episode::Episode::open(&dir)?;
                let mut w = worker::Worker::spawn(&ep, &st)?;
                w.wait_ready(60)?;
                let (info, _, _) = w.call(
                    serde_json::json!({"cmd": "load", "script": ep.script().to_string_lossy(), "words": ep.words().map(|p| p.to_string_lossy().to_string()),
                        "root": ep.root.to_string_lossy(), "args": ep.cfg.still_args, "paths": ep.python_paths()}),
                    120,
                )?;
                drop(w);
                let fps = info["fps"].as_f64().unwrap_or(30.0) as f32;
                let end = info["end"].as_f64().unwrap_or(1.0) as f32;
                let out = opt(&args, "--out")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| ep.root.join("export").join(format!("{}.mp4", ep.cfg.title.replace(' ', "_"))));
                render::render_blocking(&ep, &st, fps, end, out)
            })();
            match r {
                Ok(p) => println!("{}", p.display()),
                Err(e) => fail(e),
            }
        }
        "ask" => {
            attach_console();
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| fail(anyhow::anyhow!("folder episode?")));
            let prompt = args.get(2).cloned().unwrap_or_else(|| fail(anyhow::anyhow!("permintaan?")));
            let st = settings::Settings::load();
            let r = (|| -> anyhow::Result<()> {
                let ep = episode::Episode::open(&dir)?;
                let mut p = claude::ClaudeProc::spawn(&st, &ep.root, None, &[paths::skills_dir(), paths::tools_dir()])?;
                p.send_user(&format!(
                    "[Konteks oputmaze]\nEpisode: {}\nSkrip adegan: {}\nKata narasi: {}\n\nPermintaan: {prompt}",
                    ep.root.display(),
                    ep.cfg.script,
                    ep.cfg.words
                ))?;
                loop {
                    match p.recv_timeout(std::time::Duration::from_secs(600)) {
                        Some(claude::CEvent::Result { ok, text, cost, .. }) => {
                            println!("[result ok={ok} cost={cost:.4}] {text}");
                            return Ok(());
                        }
                        Some(claude::CEvent::Exited(e)) => anyhow::bail!("claude berhenti: {e}"),
                        Some(claude::CEvent::TextDelta(_)) => {}
                        Some(ev) => println!("{ev:?}"),
                        None => anyhow::bail!("tidak ada jawaban dari claude"),
                    }
                }
            })();
            if let Err(e) = r {
                fail(e);
            }
        }
        _ => {
            let open = args.iter().find(|a| !a.starts_with('-')).map(PathBuf::from);
            let forced = std::env::var("OPUTMAZE_RENDERER").ok();
            let first = if forced.as_deref() == Some("glow") { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu };
            let o1 = open.clone();
            let r = eframe::run_native("oputmaze", native_options(first), Box::new(move |cc| Ok(Box::new(app::OpmApp::new(cc, o1)))));
            if let Err(e) = r {
                if forced.is_none() {
                    // wgpu gagal (driver lama / VM): coba OpenGL
                    if let Err(e2) = eframe::run_native("oputmaze", native_options(eframe::Renderer::Glow), Box::new(move |cc| Ok(Box::new(app::OpmApp::new(cc, open))))) {
                        eprintln!("gagal membuka jendela: {e} / {e2}");
                        std::process::exit(1);
                    }
                } else {
                    eprintln!("gagal membuka jendela: {e}");
                    std::process::exit(1);
                }
            }
        }
    }
}
