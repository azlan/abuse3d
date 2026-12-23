//! Synthesized sound effects and music.
//!
//! All sounds are generated procedurally as 16-bit PCM at startup (no audio
//! assets ship with the game) and played through the system `aplay` utility.
//! If `aplay` is unavailable (or there is no audio device), playback silently
//! no-ops.
//!
//! The sound design takes its cues from the original Abuse assets (studied,
//! not sampled): short noisy transients with a deep pitched body for weapons,
//! descending "zap" leads for alien fire, and a slow, dark, layered music bed
//! with pads, bells and a driving bass pulse.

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

/// One voice in a layered effect.
struct Layer {
    /// 0 = sine, 1 = saw, 2 = square, 3 = noise.
    wave: u8,
    f0: f32,
    f1: f32,
    /// Exponential pitch-envelope rate (higher = faster glide to `f1`).
    fdecay: f32,
    amp: f32,
    /// Exponential amplitude decay rate.
    decay: f32,
    /// Amount of white noise mixed into the oscillator.
    noise: f32,
    /// Lowpass cutoff sweep, exponentially decaying from lp0 toward lp1.
    lp0: f32,
    lp1: f32,
    lpdecay: f32,
    /// Offset in seconds before this layer starts.
    delay: f32,
}

const fn l(
    wave: u8,
    f0: f32,
    f1: f32,
    fdecay: f32,
    amp: f32,
    decay: f32,
    lp0: f32,
    lp1: f32,
    lpdecay: f32,
) -> Layer {
    Layer {
        wave,
        f0,
        f1,
        fdecay,
        amp,
        decay,
        noise: 0.0,
        lp0,
        lp1,
        lpdecay,
        delay: 0.0,
    }
}

const fn nz(amp: f32, decay: f32, lp0: f32, lp1: f32, lpdecay: f32) -> Layer {
    l(3, 0.0, 0.0, 0.0, amp, decay, lp0, lp1, lpdecay)
}

impl Layer {
    const fn then(mut self, delay: f32) -> Self {
        self.delay = delay;
        self
    }

    const fn gritty(mut self, noise: f32) -> Self {
        self.noise = noise;
        self
    }
}

/// Renders a layered effect into mono samples, with a feedback echo tail.
fn render_layers(layers: &[Layer], dur: f32, echo: Option<(f32, f32)>) -> Vec<f32> {
    let n = (dur * RATE as f32) as usize;
    let mut out = vec![0.0f32; n];
    let mut rng = Rng(0x2545_f491);
    for lay in layers {
        let start = (lay.delay * RATE as f32) as usize;
        let mut phase = 0.0f32;
        let mut lp = 0.0f32;
        let mut lp2 = 0.0f32;
        for i in start..n {
            let t = (i - start) as f32 / RATE as f32;
            let freq = lay.f1 + (lay.f0 - lay.f1) * (-t * lay.fdecay).exp();
            phase += freq / RATE as f32;
            let cyc = phase.fract();
            let osc = match lay.wave {
                0 => (2.0 * std::f32::consts::PI * cyc).sin(),
                1 => cyc * 2.0 - 1.0,
                2 => {
                    if cyc < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                _ => 0.0,
            };
            let noise = rng.next();
            let sig = if lay.wave == 3 {
                noise
            } else {
                osc * (1.0 - lay.noise) + noise * lay.noise
            };
            let cutoff = if lay.lpdecay >= 0.0 {
                lay.lp1 + (lay.lp0 - lay.lp1) * (-t * lay.lpdecay).exp()
            } else {
                // Negative rate = rising sweep toward lp1.
                lay.lp0 + (lay.lp1 - lay.lp0) * (1.0 - (t * lay.lpdecay).exp())
            }
            .max(30.0);
            let k = (1.0 - (-std::f32::consts::TAU * cutoff / RATE as f32).exp()).clamp(0.0, 1.0);
            lp += (sig - lp) * k;
            lp2 += (lp - lp2) * k;
            let env = (-t * lay.decay).exp() * lay.amp;
            out[i] += lp2 * env;
        }
    }
    if let Some((dsec, gain)) = echo {
        let d = (dsec * RATE as f32) as usize;
        if d > 0 && d < n {
            for i in d..n {
                let e = out[i - d] * gain;
                out[i] += e;
            }
        }
    }
    // Soft clip for punch, then tame the level.
    for s in &mut out {
        *s = (*s * 1.4).tanh() * 0.9;
    }
    out
}

fn sfx_samples(sfx: Sfx) -> (Vec<f32>, f32) {
    match sfx {
        Sfx::ShotPistol => (
            render_layers(
                &[
                    l(2, 950.0, 180.0, 22.0, 0.5, 22.0, 4500.0, 800.0, 20.0).gritty(0.3),
                    nz(0.5, 38.0, 3600.0, 1100.0, 26.0),
                    l(0, 140.0, 70.0, 16.0, 0.55, 14.0, 600.0, 200.0, 8.0),
                ],
                0.16,
                None,
            ),
            0.75,
        ),
        Sfx::ShotShotgun => (
            render_layers(
                &[
                    nz(0.9, 5.0, 1500.0, 260.0, 4.5),
                    l(0, 120.0, 45.0, 10.0, 0.85, 6.0, 900.0, 150.0, 5.0),
                    l(1, 240.0, 70.0, 9.0, 0.30, 9.0, 1800.0, 300.0, 6.0),
                ],
                0.45,
                Some((0.11, 0.30)),
            ),
            1.0,
        ),
        Sfx::ShotPlasma => (
            render_layers(
                &[
                    l(0, 1500.0, 300.0, 13.0, 0.5, 12.0, 6000.0, 900.0, 10.0),
                    l(2, 720.0, 200.0, 9.0, 0.22, 15.0, 3200.0, 600.0, 12.0).gritty(0.2),
                    nz(0.22, 26.0, 6500.0, 2200.0, 18.0),
                ],
                0.24,
                Some((0.055, 0.28)),
            ),
            0.8,
        ),
        Sfx::ShotGrenade => (
            render_layers(
                &[
                    l(0, 190.0, 60.0, 12.0, 0.7, 10.0, 900.0, 180.0, 8.0),
                    nz(0.45, 16.0, 1600.0, 350.0, 12.0),
                    nz(0.18, 40.0, 2600.0, 1200.0, 30.0),
                ],
                0.22,
                None,
            ),
            0.9,
        ),
        Sfx::EnemyShot => (
            render_layers(
                &[
                    l(1, 1050.0, 380.0, 9.0, 0.34, 9.0, 2800.0, 700.0, 8.0),
                    nz(0.2, 22.0, 3400.0, 900.0, 16.0),
                ],
                0.20,
                Some((0.07, 0.22)),
            ),
            0.6,
        ),
        Sfx::Hit => (
            render_layers(
                &[
                    nz(0.5, 55.0, 4200.0, 2000.0, 40.0),
                    l(2, 1800.0, 900.0, 40.0, 0.25, 40.0, 4000.0, 1500.0, 30.0),
                ],
                0.06,
                None,
            ),
            0.55,
        ),
        Sfx::Kill => (
            render_layers(
                &[
                    l(1, 820.0, 110.0, 7.0, 0.5, 7.0, 2600.0, 400.0, 6.0),
                    nz(0.5, 8.0, 2400.0, 380.0, 7.0),
                ],
                0.40,
                Some((0.09, 0.30)),
            ),
            0.8,
        ),
        Sfx::Hurt => (
            render_layers(
                &[
                    l(1, 250.0, 80.0, 5.0, 0.6, 8.0, 1000.0, 300.0, 6.0),
                    nz(0.25, 11.0, 900.0, 350.0, 9.0),
                ],
                0.30,
                None,
            ),
            0.85,
        ),
        Sfx::Jump => (
            render_layers(
                &[l(0, 260.0, 640.0, 16.0, 0.35, 15.0, 2200.0, 1400.0, 10.0)],
                0.13,
                None,
            ),
            0.5,
        ),
        Sfx::Dash => (
            render_layers(
                &[nz(0.9, 7.0, 300.0, 3200.0, -7.0)],
                0.25,
                Some((0.04, 0.2)),
            ),
            0.55,
        ),
        Sfx::Pickup => (
            render_layers(
                &[
                    l(0, 660.0, 660.0, 1.0, 0.4, 6.0, 8000.0, 5000.0, 2.0),
                    l(0, 990.0, 990.0, 1.0, 0.32, 5.0, 8000.0, 5000.0, 2.0).then(0.09),
                ],
                0.35,
                Some((0.10, 0.30)),
            ),
            0.6,
        ),
        Sfx::Door => (
            render_layers(
                &[
                    nz(0.45, 3.0, 420.0, 120.0, 2.5),
                    l(1, 92.0, 70.0, 1.5, 0.28, 2.8, 500.0, 200.0, 2.0),
                ],
                0.5,
                None,
            ),
            0.95,
        ),
        Sfx::Exit => (
            render_layers(
                &[
                    l(0, 440.0, 880.0, 2.0, 0.4, 3.0, 9000.0, 6000.0, 1.5),
                    l(0, 554.0, 1108.0, 2.0, 0.3, 3.0, 9000.0, 6000.0, 1.5),
                    l(0, 660.0, 1320.0, 2.0, 0.24, 2.5, 9000.0, 6000.0, 1.5),
                ],
                0.8,
                Some((0.12, 0.32)),
            ),
            0.7,
        ),
        Sfx::Death => (
            render_layers(
                &[
                    l(1, 430.0, 40.0, 4.0, 0.6, 3.0, 1600.0, 300.0, 3.0),
                    nz(0.3, 4.0, 1200.0, 250.0, 3.0),
                ],
                0.8,
                Some((0.1, 0.25)),
            ),
            0.9,
        ),
        Sfx::Switch => (
            render_layers(
                &[l(2, 1200.0, 820.0, 50.0, 0.3, 60.0, 4000.0, 2000.0, 40.0)],
                0.05,
                None,
            ),
            0.5,
        ),
        Sfx::Explosion => (
            render_layers(
                &[
                    nz(1.0, 3.4, 2400.0, 300.0, 2.2),
                    l(0, 95.0, 30.0, 5.0, 0.9, 2.4, 500.0, 90.0, 2.0),
                    nz(0.30, 8.0, 2600.0, 900.0, 5.0),
                ],
                0.9,
                Some((0.13, 0.35)),
            ),
            1.0,
        ),
        Sfx::Click => (
            render_layers(
                &[l(2, 900.0, 700.0, 80.0, 0.3, 85.0, 4500.0, 3000.0, 60.0)],
                0.04,
                None,
            ),
            0.45,
        ),
    }
}

/// Builds a wav byte stream for one effect. `volume` scales amplitude.
fn synth(sfx: Sfx, volume: f32) -> Vec<u8> {
    let (samples, gain) = sfx_samples(sfx);
    wav(&samples, volume * gain)
}

fn wav(samples: &[f32], volume: f32) -> Vec<u8> {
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
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * volume * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Seamless 24-second music loop (80 BPM, 8 bars): dark pads over an
/// Am-F-C-G progression, a pulsing bass, a quiet arp, soft kick and hats,
/// and a sparse bell motif - the same brooding, layered feel as the original
/// soundtrack, generated from scratch.
fn generate_music_loop() -> Vec<i16> {
    const BPM: f32 = 80.0;
    const BARS: usize = 8;
    let beat = 60.0 / BPM; // 0.75s
    let bar = beat * 4.0; // 3s
    let loop_secs = bar * BARS as f32; // 24s
    let fade = 1.0f32;
    let total = ((loop_secs + fade) * RATE as f32) as usize;
    let loop_n = (loop_secs * RATE as f32) as usize;
    let mut out = vec![0.0f32; total];

    // Chords (two bars each): Am, F, C, G.
    let chords: [(f32, [f32; 3]); 4] = [
        (110.00, [110.00, 130.81, 164.81]), // A2 C3 E3
        (87.31, [87.31, 110.00, 130.81]),   // F2 A2 C3
        (130.81, [130.81, 164.81, 196.00]), // C3 E3 G3
        (98.00, [98.00, 123.47, 146.83]),   // G2 B2 D3
    ];

    fn add_note(out: &mut [f32], start: f32, dur: f32, f: f32, amp: f32, decay: f32, wave: u8) {
        let s0 = (start * RATE as f32) as usize;
        let nlen = ((dur + 0.35) * RATE as f32) as usize; // let the tail ring
        let mut phase = 0.0f32;
        let mut lp = 0.0f32;
        for i in 0..nlen {
            let idx = s0 + i;
            if idx >= out.len() {
                break;
            }
            let t = i as f32 / RATE as f32;
            phase += f / RATE as f32;
            let cyc = phase.fract();
            let raw = match wave {
                0 => (2.0 * std::f32::consts::PI * cyc).sin(),
                1 => cyc * 2.0 - 1.0,
                _ => {
                    if cyc < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
            };
            // Gentle lowpass keeps the mix dark instead of buzzy.
            lp += (raw - lp) * 0.25;
            let osc = if wave == 0 { raw } else { lp };
            // Fast attack, exponential decay, and a release at the end.
            let attack = (t / 0.012).min(1.0);
            let release = ((dur + 0.35 - t) / 0.3).clamp(0.0, 1.0);
            out[idx] += osc * amp * attack * release * (-t * decay).exp();
        }
    }

    for b in 0..BARS {
        let (root, chord) = chords[(b / 2) % 4];
        let t0 = b as f32 * bar;
        // Pad: sustained chord tones with slow swell.
        for (k, f) in chord.iter().enumerate() {
            let amp = 0.055 - k as f32 * 0.008;
            add_note(&mut out, t0, bar - 0.1, *f, amp, 0.4, 0);
            add_note(&mut out, t0, bar - 0.1, f * 1.004, amp * 0.7, 0.4, 0);
        }
        // Bass: driving eighths on the root with an octave lift.
        for e in 0..8 {
            let f = if e % 4 == 3 { root * 2.0 } else { root };
            add_note(
                &mut out,
                t0 + e as f32 * beat * 0.5,
                beat * 0.4,
                f,
                0.16,
                5.0,
                1,
            );
        }
        // Arp: quiet sixteenths through the chord, second bar only.
        if b % 2 == 1 {
            for i in 0..16 {
                let f = chord[i % 3] * 4.0;
                add_note(
                    &mut out,
                    t0 + i as f32 * beat * 0.25,
                    beat * 0.18,
                    f,
                    0.035,
                    9.0,
                    0,
                );
            }
        }
        // Percussion: kick on beats 1 and 3, hats on the offbeats.
        for k in [0usize, 2] {
            add_note(&mut out, t0 + k as f32 * beat, 0.12, 52.0, 0.30, 14.0, 0);
        }
        for h in 0..8 {
            let s0 = (t0 + h as f32 * beat * 0.5 + beat * 0.25) * RATE as f32;
            let s0 = s0 as usize;
            let mut rng = Rng(0x1234_5678 ^ (b * 8 + h) as u32);
            for i in 0..(RATE as f32 * 0.05) as usize {
                if s0 + i >= out.len() {
                    break;
                }
                let t = i as f32 / RATE as f32;
                out[s0 + i] += rng.next() * 0.016 * (-t * 90.0).exp();
            }
        }
        // Bell motif: root + fifth, two octaves up, on odd bars.
        if b % 2 == 0 {
            add_note(&mut out, t0 + beat * 2.0, 1.6, root * 4.0, 0.05, 2.2, 0);
            add_note(&mut out, t0 + beat * 2.5, 1.4, root * 6.0, 0.035, 2.5, 0);
        }
    }

    // Normalize.
    let peak = out.iter().take(loop_n).fold(0.0f32, |m, x| m.max(x.abs()));
    if peak > 1e-4 {
        let g = 0.8 / peak;
        for x in &mut out {
            *x *= g;
        }
    }
    // Fold the ring-out tail over the head so the loop wraps seamlessly.
    let fade_n = (fade * RATE as f32) as usize;
    for i in 0..fade_n {
        let w = i as f32 / fade_n as f32;
        out[i] = out[i] * w + out[loop_n + i] * (1.0 - w);
    }
    out.truncate(loop_n);
    out.iter()
        .map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16)
        .collect()
}

pub struct Audio {
    volume_cell: Arc<Mutex<f32>>,
    children: Vec<Child>,
    last: std::collections::HashMap<Sfx, Instant>,
    available: bool,
    music: Option<Child>,
    sfx_on: bool,
    music_on: bool,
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
            sfx_on: true,
            music_on: true,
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

    /// F2: toggles sound effects. Returns whether they are now on.
    pub fn toggle_sfx(&mut self) -> bool {
        self.sfx_on = !self.sfx_on;
        if !self.sfx_on {
            for c in &mut self.children {
                let _ = c.kill();
            }
            self.children.clear();
        }
        self.sfx_on
    }

    /// F3: toggles the music loop. Returns whether it is now on.
    pub fn toggle_music(&mut self) -> bool {
        self.music_on = !self.music_on;
        if self.music_on {
            self.start_music();
        } else if let Some(mut c) = self.music.take() {
            let _ = c.kill();
        }
        self.music_on
    }

    /// Starts the looping ambient music stream through a persistent
    /// `aplay` process fed raw PCM by a writer thread.
    fn start_music(&mut self) {
        if !self.available || !self.music_on || self.music.is_some() || self.volume() <= 0.01 {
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
        if !self.sfx_on {
            return;
        }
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
            Sfx::ShotShotgun,
            Sfx::ShotPlasma,
            Sfx::Explosion,
            Sfx::Pickup,
            Sfx::Door,
            Sfx::Death,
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
        // Bounded and free of clicks at the loop point (compare the seam
        // against the typical adjacent-sample difference).
        assert!(pcm.iter().all(|s| s.abs() < 32000));
        let seam = (pcm[0] as i32 - pcm[pcm.len() - 1] as i32).abs();
        let mut diffs = 0i64;
        let mut n = 0i64;
        for w in pcm.windows(2) {
            diffs += (w[1] as i32 - w[0] as i32).abs() as i64;
            n += 1;
        }
        let avg = diffs / n.max(1);
        assert!(
            seam as i64 <= avg * 10 + 200,
            "audible seam: {seam} vs avg {avg}"
        );
    }

    /// Writes every effect and the music loop to /tmp/opencode/audio_preview
    /// for listening / analysis: cargo test --release write_previews -- --ignored
    #[test]
    #[ignore]
    fn write_previews() {
        let dir = std::path::Path::new("/tmp/opencode/audio_preview");
        std::fs::create_dir_all(dir).unwrap();
        let all = [
            ("pistol", Sfx::ShotPistol),
            ("shotgun", Sfx::ShotShotgun),
            ("plasma", Sfx::ShotPlasma),
            ("grenade", Sfx::ShotGrenade),
            ("enemy", Sfx::EnemyShot),
            ("hit", Sfx::Hit),
            ("kill", Sfx::Kill),
            ("hurt", Sfx::Hurt),
            ("jump", Sfx::Jump),
            ("dash", Sfx::Dash),
            ("pickup", Sfx::Pickup),
            ("door", Sfx::Door),
            ("exit", Sfx::Exit),
            ("death", Sfx::Death),
            ("switch", Sfx::Switch),
            ("explosion", Sfx::Explosion),
            ("click", Sfx::Click),
        ];
        for (name, sfx) in all {
            std::fs::write(dir.join(format!("{name}.wav")), synth(sfx, 0.9)).unwrap();
        }
        let pcm = generate_music_loop();
        let samples: Vec<f32> = pcm.iter().map(|p| *p as f32 / 32767.0).collect();
        std::fs::write(dir.join("music.wav"), wav(&samples, 1.0)).unwrap();
    }

    #[test]
    fn volume_cell_roundtrip() {
        let a = Audio::new(0.0);
        assert_eq!(a.volume(), 0.0);
    }
}
