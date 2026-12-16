//! Putar narasi (rodio) dan bentuk gelombang untuk timeline.
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Audio {
    sink: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    path: PathBuf,
}

impl Audio {
    pub fn new(path: &Path) -> Self {
        let sink = rodio::DeviceSinkBuilder::open_default_sink().ok().map(|mut s| {
            s.log_on_drop(false);
            s
        });
        Self { sink, player: None, path: path.to_path_buf() }
    }

    pub fn available(&self) -> bool {
        self.sink.is_some()
    }

    pub fn play_from(&mut self, t: f32) {
        self.stop();
        let Some(sink) = &self.sink else { return };
        let Ok(f) = std::fs::File::open(&self.path) else { return };
        let Ok(dec) = rodio::Decoder::try_from(f) else { return };
        let p = rodio::Player::connect_new(sink.mixer());
        p.append(dec);
        if t > 0.01 {
            let _ = p.try_seek(Duration::from_secs_f32(t));
        }
        p.play();
        self.player = Some(p);
    }

    pub fn stop(&mut self) {
        if let Some(p) = self.player.take() {
            p.stop();
        }
    }
}

/// Puncak amplitudo per bin (0..1), dihitung di thread terpisah.
pub fn waveform(path: &Path, bins_per_sec: f32) -> Option<(Vec<f32>, f32)> {
    use rodio::Source;
    let f = std::fs::File::open(path).ok()?;
    let dec = rodio::Decoder::try_from(f).ok()?;
    let ch = dec.channels().get() as usize;
    let sr = dec.sample_rate().get() as f32;
    let per_bin = ((sr / bins_per_sec) as usize * ch).max(1);
    let mut out = vec![];
    let mut cur = 0f32;
    let mut n = 0usize;
    for s in dec {
        let a = (s as f32).abs();
        if a > cur {
            cur = a;
        }
        n += 1;
        if n >= per_bin {
            out.push(cur.min(1.0));
            cur = 0.0;
            n = 0;
        }
    }
    if n > 0 {
        out.push(cur.min(1.0));
    }
    let dur = out.len() as f32 / bins_per_sec;
    Some((out, dur))
}
