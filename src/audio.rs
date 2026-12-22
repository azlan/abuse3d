//! Synthesized sound effects.
//!
//! All sounds are generated procedurally as 16-bit PCM wav data at startup
//! (no audio assets ship with the game) and played through the system
//! `aplay` utility as short-lived subprocesses. If `aplay` is unavailable
//! (or there is no audio device), playback silently no-ops.

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    ShotPistol,
    ShotShotgun,
    ShotPlasma,
    ShotGrenade,
    EnemyShot,
    Hit,
    Kill,
    Hurt,
    Jump,
    Dash,
    Pickup,
    Door,
    Exit,
    Death,
    Switch,
    Explosion,
    Click,
}

const RATE: u32 = 22050;

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        // LCG, returns -1..1 white noise.
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.0 >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

/// Builds a wav byte stream for one effect. `volume` scales amplitude.
fn synth(sfx: Sfx, volume: f32) -> Vec<u8> {
    let (dur, kind, f0, f1, amp): (f32, u8, f32, f32, f32) = match sfx {
        Sfx::ShotPistol => (0.13, 0, 900.0, 180.0, 0.55),
        Sfx::ShotShotgun => (0.32, 0, 500.0, 60.0, 0.85),
        Sfx::ShotPlasma => (0.18, 1, 1500.0, 280.0, 0.5),
        Sfx::ShotGrenade => (0.20, 2, 220.0, 90.0, 0.6),
        Sfx::EnemyShot => (0.16, 1, 950.0, 480.0, 0.4),
        Sfx::Hit => (0.06, 0, 2000.0, 900.0, 0.4),
        Sfx::Kill => (0.35, 1, 700.0, 110.0, 0.6),
        Sfx::Hurt => (0.22, 2, 240.0, 70.0, 0.65),
        Sfx::Jump => (0.13, 1, 280.0, 620.0, 0.35),
        Sfx::Dash => (0.22, 0, 600.0, 1600.0, 0.4),
        Sfx::Pickup => (0.16, 3, 660.0, 990.0, 0.45),
        Sfx::Door => (0.38, 0, 140.0, 90.0, 0.45),
        Sfx::Exit => (0.55, 3, 440.0, 880.0, 0.5),
        Sfx::Death => (0.65, 1, 420.0, 40.0, 0.6),
        Sfx::Switch => (0.05, 2, 1200.0, 900.0, 0.35),
        Sfx::Explosion => (0.55, 0, 160.0, 34.0, 1.0),
        Sfx::Click => (0.05, 2, 900.0, 700.0, 0.4),
    };
    let n = (dur * RATE as f32) as usize;
    let mut rng = Rng(0x9e37_79b9 ^ (sfx as u32).wrapping_mul(0x85eb_ca6b));
    let mut samples: Vec<f32> = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut lp = 0.0f32; // one-pole lowpass state for noise smoothing
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let frac = i as f32 / n.max(1) as f32;
        let env = (1.0 - frac).powf(1.6);
        let freq = f0 + (f1 - f0) * frac;
        phase += freq / RATE as f32;
        let cyc = phase.fract();
        let noise = rng.next();
        let sample = match kind {
            0 => {
                // Noise burst with a low thump underneath.
                lp += (noise - lp) * (0.5 - frac * 0.3);
                let thump = (2.0 * std::f32::consts::PI * cyc).sin() * (1.0 - frac);
                (lp * 0.8 + thump * 0.5) * amp * env
            }
            1 => {
                // Sweeping square/sine lead.
                let sq = if cyc < 0.5 { 1.0 } else { -1.0 };
                let sn = (2.0 * std::f32::consts::PI * cyc).sin();
                (sq * 0.45 + sn * 0.55) * amp * env
            }
            2 => {
                // Saw-ish blip.
                let saw = cyc * 2.0 - 1.0;
                saw * amp * env
            }
            _ => {
                // Two-note chime (pickup / exit).
                let f = if frac < 0.45 { f0 } else { f1 };
                let sn = (2.0 * std::f32::consts::PI * f * t).sin();
                let harm = (2.0 * std::f32::consts::PI * f * 2.0 * t).sin() * 0.3;
                (sn + harm) * amp * (1.0 - frac * 0.5)
            }
        };
        samples.push(sample.clamp(-1.0, 1.0) * volume);
    }
    // Wrap as a mono 16-bit wav.
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    let data_len = (samples.len() * 2) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Generates a seamless 24-second dark ambient loop as mono 16-bit samples:
/// slow minor-key pads (Am - F - C - G) with a sub pulse and filtered wind.
/// The final second is crossfaded into the first so the loop wraps cleanly.
fn generate_music_loop() -> Vec<i16> {
    let total = (RATE * 24) as usize;
    let seg_len = total / 4;
    let roots = [110.0f32, 87.31, 130.81, 98.0]; // A2 F2 C3 G2
    let mut rng = Rng(0x51ab_3c9d);
    let mut lp = 0.0f32;
    let mut samples = vec![0.0f32; total];
    for i in 0..total {
        let t = i as f32 / RATE as f32;
        let seg = (i / seg_len).min(3);
        let root = roots[seg];
        let lt = (i % seg_len) as f32 / seg_len as f32;
        // Per-segment fade in/out avoids clicks between chords.
        let env = (lt * 12.0).min(1.0) * ((1.0 - lt) * 12.0).min(1.0);
        let mut v = 0.0f32;
        for (mult, amp) in [(1.0f32, 0.20f32), (1.5, 0.10), (2.0, 0.07), (3.02, 0.03)] {
            let f = root * mult;
            v += (2.0 * std::f32::consts::PI * f * t).sin() * amp;
            // Slight detune shimmer on the root.
            if mult == 1.0 {
                v += (2.0 * std::f32::consts::PI * f * 1.006 * t).sin() * amp * 0.6;
            }
        }
        // Sub pulse at half the chord rate.
        v += (2.0 * std::f32::consts::PI * root * 0.5 * t).sin()
            * 0.16
            * (0.65 + 0.35 * (2.0 * std::f32::consts::PI * 0.5 * t).sin());
        // Filtered wind noise.
        let noise = rng.next();
        lp += (noise - lp) * 0.02;
        v = v * env + lp * 0.05;
        samples[i] = v;
    }
    // Normalize to a sane peak.
    let peak = samples.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if peak > 1e-4 {
        let g = 0.75 / peak;
        for x in &mut samples {
            *x *= g;
        }
    }
    // Crossfade the tail into the head for a seamless loop.
    let fade = RATE as usize; // 1 second
    for i in 0..fade {
        let w = i as f32 / fade as f32;
        let head = samples[i];
        let tail = samples[total - fade + i];
        samples[i] = head * (1.0 - w) + tail * w * 0.5 + head * w * 0.5;
    }
    samples
        .iter()
        .map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16)
        .collect()
}

pub struct Audio {
    volume_cell: Arc<Mutex<f32>>,
    children: Vec<Child>,
    last: std::collections::HashMap<Sfx, Instant>,
    available: bool,
    music: Option<Child>,
}

impl Audio {
    pub fn new(volume: f32) -> Self {
        // Probe for aplay once; stay silent if it is missing.
        let available = Command::new("aplay")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let mut audio = Self {
            volume_cell: Arc::new(Mutex::new(volume.clamp(0.0, 1.0))),
            children: Vec::new(),
            last: std::collections::HashMap::new(),
            available,
            music: None,
        };
        audio.start_music();
        audio
    }

    pub fn volume(&self) -> f32 {
        *self.volume_cell.lock().unwrap()
    }

    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        *self.volume_cell.lock().unwrap() = v;
        if v <= 0.01 {
            if let Some(mut c) = self.music.take() {
                let _ = c.kill();
            }
        } else {
            self.start_music();
        }
    }

    /// Starts the looping ambient music stream through a persistent
    /// `aplay` process fed raw PCM by a writer thread.
    fn start_music(&mut self) {
        if !self.available || self.music.is_some() || self.volume() <= 0.01 {
            return;
        }
        let mut child = match Command::new("aplay")
            .args([
                "-q",
                "-t",
                "raw",
                "-r",
                &RATE.to_string(),
                "-f",
                "S16_LE",
                "-c",
                "1",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => {
                self.available = false;
                return;
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let cell = Arc::clone(&self.volume_cell);
            let pcm = generate_music_loop();
            std::thread::spawn(move || {
                let chunk = 4096usize;
                let mut out: Vec<u8> = Vec::with_capacity(chunk * 2);
                let mut it = pcm.iter().cycle();
                loop {
                    let vol = *cell.lock().unwrap() * 0.42;
                    out.clear();
                    if vol <= 0.001 {
                        // Muted: keep the stream open but silent.
                        out.resize(chunk * 2, 0);
                    } else {
                        for &smp in it.by_ref().take(chunk) {
                            out.extend_from_slice(&((smp as f32 * vol) as i16).to_le_bytes());
                        }
                    }
                    if stdin.write_all(&out).is_err() {
                        break;
                    }
                }
            });
        }
        self.music = Some(child);
    }

    pub fn play(&mut self, sfx: Sfx) {
        let volume = self.volume();
        if !self.available || volume <= 0.01 {
            return;
        }
        let now = Instant::now();
        if let Some(t) = self.last.get(&sfx) {
            if now.duration_since(*t) < Duration::from_millis(45) {
                return;
            }
        }
        self.last.insert(sfx, now);
        if let Some(c) = &mut self.music {
            if matches!(c.try_wait(), Ok(Some(_))) {
                self.music = None;
            }
        }
        // Reap finished players and cap concurrency.
        self.children
            .retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        if self.children.len() >= 10 {
            return;
        }
        let wav = synth(sfx, volume);
        let mut child = match Command::new("aplay")
            .args(["-q", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => {
                self.available = false;
                return;
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&wav);
            });
        }
        self.children.push(child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_produces_valid_wav() {
        for sfx in [
            Sfx::ShotPistol,
            Sfx::ShotPlasma,
            Sfx::Explosion,
            Sfx::Pickup,
        ] {
            let wav = synth(sfx, 0.8);
            assert!(wav.len() > 44, "{sfx:?} too short");
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            // At least some non-silent samples.
            assert!(wav[44..].iter().any(|b| *b != 0), "{sfx:?} is silent");
        }
        let silent = synth(Sfx::ShotPistol, 0.0);
        assert!(silent[44..].iter().all(|b| *b == 0));
    }

    #[test]
    fn music_loop_is_full_length_and_non_silent() {
        let pcm = generate_music_loop();
        assert_eq!(pcm.len(), RATE as usize * 24);
        assert!(pcm.iter().any(|s| *s != 0));
        // Seamless wrap: the faded head blends toward the tail, values bounded.
        assert!(pcm.iter().all(|s| s.abs() < 32000));
    }

    #[test]
    fn volume_cell_roundtrip() {
        let a = Audio::new(0.0);
        assert_eq!(a.volume(), 0.0);
    }
}
