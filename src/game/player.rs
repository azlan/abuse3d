use glam::{Vec2, Vec3};

use super::collision::{Body, move_body};
use super::input::InputState;
use super::level::Level;
use super::rng::Rng;

pub const PLAYER_W: f32 = 0.62;
pub const PLAYER_H: f32 = 1.7;
pub const PLAYER_CROUCH_H: f32 = 1.14;

const RUN_SPEED: f32 = 7.4;
/// Speed for a fresh tap; ramps up to RUN_SPEED while the key is held.
const WALK_SPEED: f32 = 2.6;
/// Seconds of holding a direction before full run speed is reached.
const RUN_RAMP: f32 = 0.18;
const CROUCH_SPEED: f32 = 3.0;
const GROUND_ACCEL: f32 = 85.0;
const AIR_ACCEL: f32 = 42.0;
const FRICTION: f32 = 150.0;
const GRAVITY: f32 = -32.0;
const JUMP_VEL: f32 = 11.6;
const MAX_FALL: f32 = -30.0;
const COYOTE: f32 = 0.1;
const JUMP_BUFFER: f32 = 0.12;

#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    #[allow(dead_code)]
    pub name: &'static str,
    pub cooldown: f32,
    pub damage: i32,
    pub speed: f32,
    pub pellets: u32,
    pub spread: f32,
    pub ammo_cost: i32,
    pub color: Vec3,
    pub radius: f32,
    pub kick: f32,
    /// Gravity applied to the projectile (0 for hitscan-like bolts).
    pub gravity: f32,
    /// Explodes on impact with area damage.
    pub explosive: bool,
}

pub const WEAPONS: [Weapon; 4] = [
    Weapon {
        name: "PISTOL",
        cooldown: 0.15,
        damage: 11,
        speed: 36.0,
        pellets: 1,
        spread: 0.012,
        ammo_cost: 0,
        color: Vec3::new(1.0, 0.86, 0.45),
        radius: 0.07,
        kick: 1.1,
        gravity: 0.0,
        explosive: false,
    },
    Weapon {
        name: "SHOTGUN",
        cooldown: 0.72,
        damage: 7,
        speed: 28.0,
        pellets: 7,
        spread: 0.14,
        ammo_cost: 1,
        color: Vec3::new(1.0, 0.5, 0.18),
        radius: 0.06,
        kick: 6.5,
        gravity: 0.0,
        explosive: false,
    },
    Weapon {
        name: "PLASMA",
        cooldown: 0.11,
        damage: 9,
        speed: 46.0,
        pellets: 1,
        spread: 0.02,
        ammo_cost: 1,
        color: Vec3::new(0.35, 0.85, 1.0),
        radius: 0.09,
        kick: 0.6,
        gravity: 0.0,
        explosive: false,
    },
    Weapon {
        name: "GRENADE",
        cooldown: 0.55,
        damage: 45,
        speed: 21.0,
        pellets: 1,
        spread: 0.01,
        ammo_cost: 1,
        color: Vec3::new(1.0, 0.55, 0.15),
        radius: 0.13,
        kick: 3.0,
        gravity: -13.0,
        explosive: true,
    },
];

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub origin: Vec2,
    pub dir: Vec2,
    pub damage: i32,
    pub speed: f32,
    pub color: Vec3,
    pub radius: f32,
    pub gravity: f32,
    pub explosive: bool,
}

pub struct Player {
    pub body: Body,
    pub hp: i32,
    pub max_hp: i32,
    pub aim_dir: Vec2,
    pub aim_angle: f32,
    pub facing: f32,
    pub weapon: usize,
    pub ammo: [i32; 4],
    pub cooldown: f32,
    pub invuln: f32,
    pub walk_phase: f32,
    pub coyote: f32,
    pub jump_buffer: f32,
    pub prev_jump: bool,
    pub crouching: bool,
    pub dead: bool,
    pub muzzle: f32,
    pub dash_cd: f32,
    pub dash_t: f32,
    pub hurt_t: f32,
    pub just_jumped: bool,
    pub just_dashed: bool,
    pub climbing: bool,
    /// Seconds the current direction has been held (tap = walk, hold = run).
    pub dir_t: f32,
    last_dir: f32,
}

fn move_towards(v: f32, target: f32, max_delta: f32) -> f32 {
    if (target - v).abs() <= max_delta {
        target
    } else {
        v + (target - v).signum() * max_delta
    }
}

impl Player {
    pub fn new(pos: Vec2) -> Self {
        Self {
            body: Body::new(pos, Vec2::new(PLAYER_W, PLAYER_H)),
            hp: 100,
            max_hp: 100,
            aim_dir: Vec2::X,
            aim_angle: 0.0,
            facing: 1.0,
            weapon: 0,
            ammo: [0, 30, 60, 6],
            cooldown: 0.0,
            invuln: 0.0,
            walk_phase: 0.0,
            coyote: 0.0,
            jump_buffer: 0.0,
            prev_jump: false,
            crouching: false,
            dead: false,
            muzzle: 0.0,
            dash_cd: 0.0,
            dash_t: 0.0,
            hurt_t: 0.0,
            just_jumped: false,
            just_dashed: false,
            climbing: false,
            dir_t: 0.0,
            last_dir: 0.0,
        }
    }

    pub fn center(&self) -> Vec2 {
        self.body.center()
    }

    pub fn shoulder(&self) -> Vec2 {
        self.body.pos + Vec2::new(0.0, if self.crouching { 0.72 } else { 1.28 })
    }

    pub fn current_weapon(&self) -> Weapon {
        WEAPONS[self.weapon]
    }

    pub fn update(
        &mut self,
        dt: f32,
        input: &InputState,
        level: &Level,
        aim_target: Vec2,
        rng: &mut Rng,
    ) -> Vec<Shot> {
        self.just_jumped = false;
        self.just_dashed = false;
        if self.dead {
            // limp ragdoll-ish fall
            self.body.vel.y = (self.body.vel.y + GRAVITY * dt).max(MAX_FALL);
            move_body(level, &mut self.body, dt);
            return Vec::new();
        }

        // timers
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        self.muzzle = (self.muzzle - dt).max(0.0);
        self.dash_cd = (self.dash_cd - dt).max(0.0);
        self.dash_t = (self.dash_t - dt).max(0.0);
        self.hurt_t = (self.hurt_t - dt).max(0.0);

        // aim
        let shoulder = self.shoulder();
        let d = aim_target - shoulder;
        if d.length_squared() > 1e-4 {
            self.aim_dir = d.normalize();
            self.aim_angle = self.aim_dir.y.atan2(self.aim_dir.x);
            self.facing = if self.aim_dir.x >= -0.02 { 1.0 } else { -1.0 };
        }

        // crouch / stand with headroom check
        let want_crouch = input.down && self.body.on_ground;
        if want_crouch && !self.crouching {
            self.body.size.y = PLAYER_CROUCH_H;
            self.crouching = true;
        } else if !want_crouch && self.crouching {
            let half = PLAYER_W * 0.5;
            let min = self.body.pos - Vec2::new(half, 0.0);
            let max = self.body.pos + Vec2::new(half, PLAYER_H);
            if !level.rect_overlaps_solid(min, max) {
                self.body.size.y = PLAYER_H;
                self.crouching = false;
            }
        }

        // ladders
        let (pmin, pmax) = self.body.aabb();
        let on_ladder =
            level.rect_overlaps_kind(pmin, pmax, |k| k == super::level::TileKind::Ladder);
        // Releasing the climb keys lets go of the ladder and falls normally.
        self.climbing = on_ladder && (input.up || input.down);
        if self.climbing {
            let climb_speed = 4.6;
            self.body.vel.y = if input.up { climb_speed } else { -climb_speed };
            // Space hops off; W/Up is reserved for climbing.
            if input.jump && !self.prev_jump && !input.up {
                self.climbing = false;
                self.body.vel.y = JUMP_VEL * 0.85;
                self.body.vel.x += self.facing * 3.0;
                self.jump_buffer = 0.0;
                self.coyote = 0.0;
            }
        }

        // horizontal motion: a tap is a short step, holding ramps up to a run
        let dir = (input.right as i32 - input.left as i32) as f32;
        if dir != 0.0 && dir == self.last_dir {
            self.dir_t += dt;
        } else {
            self.dir_t = 0.0;
        }
        self.last_dir = dir;
        let max_speed = if self.crouching {
            CROUCH_SPEED
        } else if self.body.on_ground {
            WALK_SPEED + (self.dir_t / RUN_RAMP).min(1.0) * (RUN_SPEED - WALK_SPEED)
        } else {
            RUN_SPEED
        };
        if dir.abs() > 0.0 {
            let accel = if self.body.on_ground {
                GROUND_ACCEL
            } else {
                AIR_ACCEL
            };
            self.body.vel.x = move_towards(self.body.vel.x, dir * max_speed, accel * dt);
        } else if self.body.on_ground {
            self.body.vel.x = move_towards(self.body.vel.x, 0.0, FRICTION * dt);
        } else {
            self.body.vel.x *= 1.0 - 0.25 * dt;
        }

        // jump with buffer + coyote time
        if input.jump && !self.prev_jump {
            self.jump_buffer = JUMP_BUFFER;
        }
        self.prev_jump = input.jump;
        self.jump_buffer = (self.jump_buffer - dt).max(0.0);
        if self.body.on_ground {
            self.coyote = COYOTE;
        } else {
            self.coyote = (self.coyote - dt).max(0.0);
        }
        if !self.climbing && self.jump_buffer > 0.0 && self.coyote > 0.0 {
            self.body.vel.y = JUMP_VEL;
            self.jump_buffer = 0.0;
            self.coyote = 0.0;
            self.just_jumped = true;
        }
        // short hop: cut upward velocity when jump is released
        if !input.jump && self.body.vel.y > 3.0 {
            self.body.vel.y -= 50.0 * dt;
        }

        // dash (right mouse / special)
        if input.alt && self.dash_cd <= 0.0 {
            self.body.vel.x = self.facing * 17.0;
            self.dash_cd = 0.9;
            self.dash_t = 0.16;
            self.invuln = self.invuln.max(0.2);
            self.just_dashed = true;
        }

        // gravity (suspended while on a ladder)
        if !self.climbing {
            self.body.vel.y = (self.body.vel.y + GRAVITY * dt).max(MAX_FALL);
        }
        if self.dash_t > 0.0 {
            self.body.vel.y *= 1.0 - 8.0 * dt;
        }

        move_body(level, &mut self.body, dt);
        self.walk_phase += self.body.vel.x.abs() * dt * 1.6;

        // hazards
        if self.invuln <= 0.0 {
            let (min, max) = self.body.aabb();
            if level.rect_overlaps_hazard(min, max) {
                self.hurt(12, self.center() - Vec2::Y);
            }
        }

        // weapon switching
        if input.select >= 0 && (input.select as usize) < WEAPONS.len() {
            self.weapon = input.select as usize;
        }
        if input.switch != 0 {
            let n = WEAPONS.len() as i32;
            self.weapon = ((self.weapon as i32 + input.switch).rem_euclid(n)) as usize;
        }

        // shooting
        let mut shots = Vec::new();
        if input.fire && self.cooldown <= 0.0 {
            let w = WEAPONS[self.weapon];
            if w.ammo_cost == 0 || self.ammo[self.weapon] >= w.ammo_cost {
                self.ammo[self.weapon] -= w.ammo_cost;
                for _ in 0..w.pellets {
                    let a = self.aim_angle + rng.signed() * w.spread;
                    let dir = Vec2::new(a.cos(), a.sin());
                    shots.push(Shot {
                        origin: shoulder + dir * 0.5,
                        dir,
                        damage: w.damage,
                        speed: w.speed,
                        color: w.color,
                        radius: w.radius,
                        gravity: w.gravity,
                        explosive: w.explosive,
                    });
                }
                self.cooldown = w.cooldown;
                self.muzzle = 0.07;
                self.body.vel.x -= self.aim_dir.x * w.kick;
            } else {
                self.cooldown = 0.3;
            }
        }
        shots
    }

    /// Returns true if damage was actually applied (false while invulnerable
    /// or dead), so callers can gate hurt feedback on it.
    pub fn hurt(&mut self, dmg: i32, from: Vec2) -> bool {
        if self.invuln > 0.0 || self.dead {
            return false;
        }
        self.hp -= dmg;
        self.invuln = 0.55;
        self.hurt_t = 0.35;
        let dir = (self.center() - from).normalize_or(Vec2::X);
        self.body.vel += dir * 5.0 + Vec2::new(0.0, 2.5);
        if self.hp <= 0 {
            self.hp = 0;
            self.dead = true;
        }
        true
    }

    pub fn heal(&mut self, amount: i32) {
        self.hp = (self.hp + amount).min(self.max_hp);
    }
}
