use glam::Vec2;

use super::level::{Level, TileKind};

/// Axis-aligned physics body. `pos` is the center of the feet.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub pos: Vec2,
    pub vel: Vec2,
    pub size: Vec2,
    pub on_ground: bool,
    pub hit_x: i32,
    pub hit_y: i32,
}

impl Body {
    pub fn new(pos: Vec2, size: Vec2) -> Self {
        Self {
            pos,
            vel: Vec2::ZERO,
            size,
            on_ground: false,
            hit_x: 0,
            hit_y: 0,
        }
    }

    pub fn aabb(&self) -> (Vec2, Vec2) {
        let half = Vec2::new(self.size.x * 0.5, 0.0);
        (
            self.pos - half,
            self.pos + half + Vec2::new(0.0, self.size.y),
        )
    }

    pub fn center(&self) -> Vec2 {
        self.pos + Vec2::new(0.0, self.size.y * 0.5)
    }

    pub fn overlaps(&self, other: &Body) -> bool {
        let (a0, a1) = self.aabb();
        let (b0, b1) = other.aabb();
        a0.x < b1.x && a1.x > b0.x && a0.y < b1.y && a1.y > b0.y
    }
}

fn is_blocking(level: &Level, c: i32, r: i32, dy: f32, feet_before: f32) -> bool {
    match level.kind_at(c, r) {
        TileKind::Solid | TileKind::Door => true,
        TileKind::Platform => dy < 0.0 && feet_before >= level.cell_bounds(c, r).1.y - 0.06,
        _ => false,
    }
}

fn move_x(level: &Level, b: &mut Body, dx: f32) {
    if dx == 0.0 {
        return;
    }
    b.pos.x += dx;
    let (min, max) = b.aabb();
    let r0 = level.world_to_cell(max - Vec2::new(0.0, 1e-4)).1;
    let r1 = level.world_to_cell(min + Vec2::new(0.0, 1e-4)).1;
    let c0 = min.x.floor() as i32;
    let c1 = (max.x - 1e-4).floor() as i32;
    for r in r0..=r1 {
        // Check columns in the direction of travel so the first solid column
        // hit is the one that stops the body.
        for k in 0..=(c1 - c0) {
            let c = if dx > 0.0 { c0 + k } else { c1 - k };
            if level.is_solid(c, r) {
                if dx > 0.0 {
                    b.pos.x = c as f32 - b.size.x * 0.5 - 1e-4;
                } else {
                    b.pos.x = (c + 1) as f32 + b.size.x * 0.5 + 1e-4;
                }
                b.vel.x = 0.0;
                b.hit_x = if dx > 0.0 { 1 } else { -1 };
                return;
            }
        }
    }
}

fn move_y(level: &Level, b: &mut Body, dy: f32) {
    if dy == 0.0 {
        return;
    }
    let feet_before = b.pos.y;
    b.pos.y += dy;
    let (min, max) = b.aabb();
    let c0 = min.x.floor() as i32;
    let c1 = (max.x - 1e-4).floor() as i32;
    let r0 = level.world_to_cell(max - Vec2::new(0.0, 1e-4)).1;
    let r1 = level.world_to_cell(min + Vec2::new(0.0, 1e-4)).1;
    for k in 0..=(r1 - r0) {
        // Rows ascend downward, so falling checks r0..=r1 and rising r1..=r0.
        let r = if dy < 0.0 { r0 + k } else { r1 - k };
        for c in c0..=c1 {
            if is_blocking(level, c, r, dy, feet_before) {
                let (tmin, tmax) = level.cell_bounds(c, r);
                if dy < 0.0 {
                    b.pos.y = tmax.y + 1e-4;
                    b.on_ground = true;
                } else {
                    b.pos.y = tmin.y - b.size.y - 1e-4;
                }
                b.vel.y = 0.0;
                b.hit_y = if dy > 0.0 { 1 } else { -1 };
                return;
            }
        }
    }
}

/// Integrate a body against the tile grid, resolving one axis at a time.
pub fn move_body(level: &Level, b: &mut Body, dt: f32) {
    b.on_ground = false;
    b.hit_x = 0;
    b.hit_y = 0;
    let disp = b.vel * dt;
    let steps = ((disp.length() / 0.35).ceil() as i32).max(1);
    let step = disp / steps as f32;
    for _ in 0..steps {
        if b.hit_x == 0 {
            move_x(level, b, step.x);
        }
        if b.hit_y == 0 {
            move_y(level, b, step.y);
        }
    }
    // Never let a body escape the level.
    b.pos.x = b
        .pos
        .x
        .clamp(b.size.x * 0.5, level.w as f32 - b.size.x * 0.5);
    b.pos.y = b.pos.y.clamp(0.0, level.h as f32 - b.size.y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::level::Level;

    fn level() -> Level {
        Level::from_ascii(
            "t",
            "\
....
....
....
....
####",
        )
    }

    #[test]
    fn falls_and_lands() {
        let l = level();
        let mut b = Body::new(Vec2::new(1.5, 3.0), Vec2::new(0.6, 1.0));
        for _ in 0..240 {
            b.vel.y -= 30.0 * (1.0 / 60.0);
            move_body(&l, &mut b, 1.0 / 60.0);
        }
        assert!(b.on_ground || (b.pos.y - 1.0).abs() < 0.01, "y={}", b.pos.y);
        assert!((b.pos.y - 1.0).abs() < 0.01);
    }

    #[test]
    fn wall_stops_horizontal() {
        let l = Level::from_ascii("t", "....\n..#.\n....\n....");
        let mut b = Body::new(Vec2::new(0.5, 2.0), Vec2::new(0.6, 1.6));
        b.vel.x = 10.0;
        for _ in 0..60 {
            move_body(&l, &mut b, 1.0 / 60.0);
        }
        assert!(b.pos.x < 2.0, "pos={:?}", b.pos);
    }

    #[test]
    fn platform_is_one_way() {
        let l = Level::from_ascii(
            "t",
            "........\n........\n........\n..--....\n........\n........\n........\n........",
        );
        // Falling from above lands on the platform.
        let mut b = Body::new(Vec2::new(2.5, 6.0), Vec2::new(0.6, 1.0));
        for _ in 0..120 {
            b.vel.y -= 30.0 * (1.0 / 60.0);
            move_body(&l, &mut b, 1.0 / 60.0);
        }
        assert!((b.pos.y - 5.0).abs() < 0.05, "y={}", b.pos.y);
        // Jumping from below passes through.
        let mut b = Body::new(Vec2::new(2.5, 2.0), Vec2::new(0.6, 1.0));
        b.vel.y = 12.0;
        move_body(&l, &mut b, 1.0 / 60.0);
        assert!(b.pos.y > 2.1);
    }
}
