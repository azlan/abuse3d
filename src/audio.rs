//! Synthesized sound effects.
//!
//! All sounds are generated procedurally as 16-bit PCM wav data at startup
//! (no audio assets ship with the game) and played through the system
//! `aplay` utility as short-lived subprocesses. If `aplay` is unavailable
//! (or there is no audio device), playback silently no-ops.

use std::io::Write;
use std::process::{Child, Command, Stdio};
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

pub struct Audio {
    pub volume: f32,
    children: Vec<Child>,
    last: std::collections::HashMap<Sfx, Instant>,
    available: bool,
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
        Self {
            volume,
            children: Vec::new(),
            last: std::collections::HashMap::new(),
            available,
        }
    }

    pub fn play(&mut self, sfx: Sfx) {
        if !self.available || self.volume <= 0.01 {
            return;
        }
        let now = Instant::now();
        if let Some(t) = self.last.get(&sfx) {
            if now.duration_since(*t) < Duration::from_millis(45) {
                return;
            }
        }
        self.last.insert(sfx, now);
        // Reap finished players and cap concurrency.
        self.children
            .retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        if self.children.len() >= 10 {
            return;
        }
        let wav = synth(sfx, self.volume);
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
}
