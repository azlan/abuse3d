use glam::{Vec2, Vec3};

use super::rng::Rng;

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub pos: Vec2,
    pub z: f32,
    pub vel: Vec2,
    pub vz: f32,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub color: Vec3,
    pub gravity: f32,
    pub drag: f32,
}

impl Particle {
    /// Returns false when expired.
    pub fn update(&mut self, dt: f32) -> bool {
        self.life -= dt;
        if self.life <= 0.0 {
            return false;
        }
        self.vel.y -= self.gravity * dt;
        self.vel *= 1.0 - self.drag * dt;
        self.vz *= 1.0 - self.drag * dt;
        self.pos += self.vel * dt;
        self.z += self.vz * dt;
        self.z = self.z.max(-0.4);
        true
    }

    pub fn t(&self) -> f32 {
        (self.life / self.max_life).clamp(0.0, 1.0)
    }
}

pub fn sparks(
    out: &mut Vec<Particle>,
    pos: Vec2,
    z: f32,
    normal: Vec2,
    color: Vec3,
    count: usize,
    rng: &mut Rng,
) {
    for _ in 0..count {
        let spread = Vec2::new(rng.signed(), rng.signed());
        let dir = (normal * 1.4 + spread * 0.8).normalize_or_zero();
        let speed = rng.range(2.0, 9.0);
        let life = rng.range(0.15, 0.5);
        out.push(Particle {
            pos,
            z,
            vel: dir * speed,
            vz: rng.range(-1.0, 3.0),
            life,
            max_life: life,
            size: rng.range(0.02, 0.055),
            color,
            gravity: 22.0,
            drag: 1.5,
        });
    }
}

pub fn burst(out: &mut Vec<Particle>, pos: Vec2, z: f32, color: Vec3, count: usize, rng: &mut Rng) {
    for _ in 0..count {
        let dir = Vec2::new(rng.signed(), rng.signed()).normalize_or_zero();
        let speed = rng.range(1.0, 7.0);
        let life = rng.range(0.3, 0.9);
        out.push(Particle {
            pos,
            z,
            vel: dir * speed,
            vz: rng.range(-2.0, 4.0),
            life,
            max_life: life,
            size: rng.range(0.03, 0.09),
            color,
            gravity: 10.0,
            drag: 0.8,
        });
    }
}

pub fn smoke(out: &mut Vec<Particle>, pos: Vec2, z: f32, rng: &mut Rng) {
    let life = rng.range(0.4, 0.9);
    out.push(Particle {
        pos,
        z,
        vel: Vec2::new(rng.signed() * 0.4, rng.range(0.3, 1.0)),
        vz: rng.range(0.0, 0.5),
        life,
        max_life: life,
        size: rng.range(0.08, 0.16),
        color: Vec3::new(0.32, 0.33, 0.36),
        gravity: -1.0,
        drag: 1.2,
    });
}
