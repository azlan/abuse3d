//! Procedural HD-ish material textures. Everything is generated at startup, so
//! the project ships no bitmap assets and every material is original.

pub const SIZE: u32 = 64;

pub const METAL: u32 = 0;
pub const RUST: u32 = 1;
pub const CONCRETE: u32 = 2;
pub const GRATE: u32 = 3;
pub const HAZARD: u32 = 4;
pub const ORGANIC: u32 = 5;
pub const PIPE: u32 = 6;
pub const NEON: u32 = 7;
pub const BG_WALL: u32 = 8;
pub const CONSOLE: u32 = 9;
pub const LAYER_COUNT: u32 = 10;

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    n ^= n >> 13;
    n = n.wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0xffff) as f32 / 65535.0
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Periodic value noise in [0,1].
fn noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = smooth(x - xi as f32);
    let yf = smooth(y - yi as f32);
    let wrap = |v: i32| ((v % period) + period) % period;
    let a = hash(wrap(xi), wrap(yi), seed);
    let b = hash(wrap(xi + 1), wrap(yi), seed);
    let c = hash(wrap(xi), wrap(yi + 1), seed);
    let d = hash(wrap(xi + 1), wrap(yi + 1), seed);
    let ab = a + (b - a) * xf;
    let cd = c + (d - c) * xf;
    ab + (cd - ab) * yf
}

/// Tileable fbm over the unit square.
fn fbm(u: f32, v: f32, base: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut freq = base;
    for o in 0..octaves {
        sum += noise(u * freq as f32, v * freq as f32, freq, seed + o * 131) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2;
    }
    sum / norm
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn encode(c: [f32; 3], a: f32) -> [u8; 4] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        (a.clamp(0.0, 1.0) * 255.0) as u8,
    ]
}

fn pixel(layer: u32, u: f32, v: f32) -> [f32; 3] {
    match layer {
        METAL => {
            let n = fbm(u, v, 4, 4, 11);
            let mut c = lerp3([0.16, 0.19, 0.23], [0.30, 0.35, 0.40], n);
            // panel seams
            let sx = (u * 2.0).fract();
            let sy = (v * 2.0).fract();
            if sx < 0.035 || sy < 0.035 {
                c = lerp3(c, [0.06, 0.07, 0.09], 0.8);
            }
            // rivets near panel corners
            let rx = (u * 2.0 - 0.12)
                .fract()
                .min((0.12 - (u * 2.0).fract()).abs());
            let ry = (v * 2.0 - 0.12)
                .fract()
                .min((0.12 - (v * 2.0).fract()).abs());
            if rx < 0.03 && ry < 0.03 {
                c = lerp3(c, [0.55, 0.60, 0.66], 0.9);
            }
            // grime streaks
            let grime = fbm(u * 1.0, v * 0.25, 8, 3, 77);
            c = lerp3(c, [0.10, 0.11, 0.12], (grime - 0.5).max(0.0) * 0.7);
            c
        }
        RUST => {
            let n = fbm(u, v, 5, 5, 23);
            let mut c = lerp3([0.22, 0.12, 0.07], [0.55, 0.30, 0.12], n);
            let pit = fbm(u, v, 16, 3, 41);
            if pit > 0.62 {
                c = lerp3(c, [0.14, 0.08, 0.05], (pit - 0.62) * 2.5);
            }
            let edge = (u * 3.0).fract().min((v * 3.0).fract());
            if edge < 0.02 {
                c = lerp3(c, [0.09, 0.07, 0.06], 0.6);
            }
            c
        }
        CONCRETE => {
            let n = fbm(u, v, 6, 4, 5);
            let spec = hash((u * 64.0) as i32, (v * 64.0) as i32, 9);
            let mut c = lerp3([0.24, 0.24, 0.23], [0.40, 0.40, 0.38], n);
            if spec > 0.85 {
                c = lerp3(c, [0.15, 0.15, 0.14], 0.5);
            }
            if spec < 0.06 {
                c = lerp3(c, [0.55, 0.54, 0.50], 0.4);
            }
            c
        }
        GRATE => {
            let slat = (v * 8.0).fract();
            let mut c = if slat < 0.55 {
                lerp3([0.10, 0.12, 0.13], [0.30, 0.33, 0.34], 1.0 - (slat / 0.55))
            } else {
                [0.045, 0.05, 0.055]
            };
            // cross supports
            if (u * 4.0).fract() < 0.08 {
                c = lerp3(c, [0.34, 0.36, 0.36], 0.7);
            }
            let n = fbm(u, v, 8, 3, 3);
            c = lerp3(c, [0.08, 0.09, 0.09], n * 0.3);
            c
        }
        HAZARD => {
            // Even stripe count so the pattern tiles seamlessly at u=1 -> 0.
            let stripe = ((u + v) * 8.0).floor() as i32;
            let mut c = if stripe.rem_euclid(2) == 0 {
                [0.78, 0.62, 0.08]
            } else {
                [0.10, 0.10, 0.09]
            };
            let wear = fbm(u, v, 8, 4, 61);
            c = lerp3(c, [0.16, 0.15, 0.13], (wear - 0.45).max(0.0) * 1.4);
            // grime at edges
            let e = (v * 1.0).min(1.0 - v);
            if e < 0.06 {
                c = lerp3(c, [0.08, 0.08, 0.07], 0.5);
            }
            c
        }
        ORGANIC => {
            let n = fbm(u, v, 4, 5, 99);
            let mut c = lerp3([0.10, 0.06, 0.14], [0.30, 0.12, 0.34], n);
            let vein = (n * 14.0).sin().abs();
            if vein < 0.12 {
                c = lerp3(c, [0.20, 0.55, 0.32], 1.0 - vein / 0.12);
            }
            let glow = fbm(u, v, 10, 3, 7);
            if glow > 0.72 {
                c = lerp3(c, [0.15, 0.45, 0.25], (glow - 0.72) * 3.0);
            }
            c
        }
        PIPE => {
            let band = (u * 3.0).fract();
            let cyl = ((band - 0.5) * 2.0).abs();
            let mut c = lerp3([0.42, 0.44, 0.46], [0.12, 0.13, 0.14], cyl);
            // highlight
            let hl = 1.0 - ((band - 0.35).abs() * 8.0).min(1.0);
            c = lerp3(c, [0.72, 0.76, 0.78], hl * 0.8);
            // rings
            if (v * 4.0).fract() < 0.08 {
                c = lerp3(c, [0.55, 0.42, 0.10], 0.5);
            }
            let rust = fbm(u, v, 8, 3, 31);
            c = lerp3(c, [0.25, 0.12, 0.06], (rust - 0.6).max(0.0));
            c
        }
        NEON => {
            let core = 1.0 - ((v - 0.5).abs() * 2.6).min(1.0);
            let line = 1.0 - ((u * 6.0).fract() - 0.5).abs() * 2.0;
            // Integer number of full periods makes the pulse wrap cleanly.
            let pulse = 0.75 + 0.25 * (u * std::f32::consts::TAU * 2.0).sin();
            let k = (core * pulse).max(line * 0.15);
            [0.15 * k + 0.02, 0.85 * k, k]
        }
        BG_WALL => {
            let n = fbm(u, v, 3, 4, 17);
            let mut c = lerp3([0.035, 0.045, 0.06], [0.08, 0.10, 0.13], n);
            // big dim panels
            let gx = (u * 4.0).fract();
            let gy = (v * 4.0).fract();
            if gx < 0.03 || gy < 0.03 {
                c = lerp3(c, [0.02, 0.025, 0.035], 0.8);
            }
            // faint lights
            let h = hash((u * 16.0) as i32, (v * 16.0) as i32, 5);
            if h > 0.94 {
                c = lerp3(c, [0.15, 0.30, 0.35], 0.6);
            }
            c
        }
        CONSOLE => {
            let n = fbm(u, v, 5, 3, 13);
            let mut c = lerp3([0.12, 0.16, 0.21], [0.22, 0.28, 0.34], n);
            if u < 0.66 && v > 0.20 && v < 0.62 {
                let scan = ((v * 40.0).sin() * 0.5 + 0.5) * 0.15;
                c = [0.05 + scan, 0.20 + scan, 0.18 + scan];
                let blink = hash((u * 24.0) as i32, (v * 24.0) as i32, 2);
                if blink > 0.9 {
                    c = [0.20, 0.85, 0.65];
                }
            }
            let led = hash((u * 8.0) as i32, (v * 8.0) as i32, 44);
            if v > 0.72 && u > 0.75 && led > 0.7 {
                c = if led > 0.85 {
                    [0.9, 0.15, 0.1]
                } else {
                    [0.9, 0.65, 0.1]
                };
            }
            c
        }
        _ => [0.5, 0.5, 0.5],
    }
}

pub fn generate_layers() -> Vec<Vec<u8>> {
    (0..LAYER_COUNT)
        .map(|layer| {
            let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let u = x as f32 / SIZE as f32;
                    let v = y as f32 / SIZE as f32;
                    let c = pixel(layer, u, v);
                    data.extend_from_slice(&encode(c, 1.0));
                }
            }
            data
        })
        .collect()
}
