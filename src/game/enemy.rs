use glam::Vec2;

use super::collision::{Body, move_body};
use super::level::Level;
use super::rng::Rng;

pub const ENEMY_W: f32 = 0.82;
pub const ENEMY_H: f32 = 1.25;

const GRAVITY: f32 = -30.0;
const WALK_SPEED: f32 = 1.8;
const CHASE_SPEED: f32 = 3.4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnemyKind {
    /// Ground-hugging alien quadruped.
    Walker,
    /// Hovering one-eyed drone.
    Flyer,
    /// Stationary gun emplacement: charges up, then fires a burst.
    Turret,
    /// Large armoured brute; slow, tough, heavy orbs.
    Brute,
    /// Boss: huge brute that fires spreads and summons drones.
    Boss,
}

pub struct Enemy {
    pub kind: EnemyKind,
    pub body: Body,
    pub hp: i32,
    pub max_hp: i32,
    pub facing: f32,
    /// Unit vector toward the last seen player (turret/boss aim).
    pub aim: Vec2,
    pub walk: f32,
    pub fire_cd: f32,
    pub hurt_t: f32,
    pub alert: f32,
    pub patrol_dir: f32,
    pub dead: bool,
    pub attack_anim: f32,
    pub death_t: f32,
    /// Turret burst shots remaining.
    pub burst_left: i32,
    /// Turret charge-up progress (seconds).
    pub charge_t: f32,
    /// Time the player has been continuously visible (drives reaction delay).
    pub seen_t: f32,
    /// Boss minion summon cooldown.
    pub summon_cd: f32,
    /// Set when the boss wants to spawn a drone this tick; drained by World.
    pub spawn_minion: bool,
}

pub struct EnemyShot {
    pub origin: Vec2,
    pub dir: Vec2,
    pub speed: f32,
    pub damage: i32,
}

impl Enemy {
    pub fn new(pos: Vec2, kind: EnemyKind) -> Self {
        let seed = ((pos.x * 131.0 + pos.y * 71.0) as u32) | 1;
        let (hp, size, fire_cd) = match kind {
            EnemyKind::Walker => (36, Vec2::new(ENEMY_W, ENEMY_H), 0.6),
            EnemyKind::Flyer => (26, Vec2::new(0.7, 0.7), 1.1),
            EnemyKind::Turret => (34, Vec2::new(0.8, 1.1), 1.6),
            EnemyKind::Brute => (150, Vec2::new(1.15, 1.95), 1.2),
            EnemyKind::Boss => (650, Vec2::new(1.7, 2.7), 2.2),
        };
        Self {
            kind,
            body: Body::new(pos, size),
            hp,
            max_hp: hp,
            facing: -1.0,
            aim: Vec2::new(-1.0, 0.15),
            walk: seed as f32 * 0.01,
            fire_cd,
            hurt_t: 0.0,
            alert: 0.0,
            patrol_dir: if seed % 2 == 0 { -1.0 } else { 1.0 },
            dead: false,
            attack_anim: 0.0,
            death_t: 0.0,
            burst_left: 0,
            charge_t: 0.0,
            seen_t: 0.0,
            summon_cd: 7.0,
            spawn_minion: false,
        }
    }

    pub fn center(&self) -> Vec2 {
        self.body.center()
    }

    pub fn eye(&self) -> Vec2 {
        match self.kind {
            EnemyKind::Walker => self.body.pos + Vec2::new(0.0, 0.92),
            EnemyKind::Flyer => self.center() + Vec2::new(self.facing * 0.2, 0.1),
            EnemyKind::Turret => self.center() + self.aim * 0.62 + Vec2::new(0.0, 0.12),
            EnemyKind::Brute | EnemyKind::Boss => {
                self.center()
                    + Vec2::new(
                        self.facing * self.body.size.x * 0.32,
                        self.body.size.y * 0.22,
                    )
            }
        }
    }

    pub fn enraged(&self) -> bool {
        self.kind == EnemyKind::Boss && self.hp > 0 && self.hp * 2 < self.max_hp
    }

    pub fn hurt(&mut self, dmg: i32, from: Vec2) {
        self.hp -= dmg;
        self.hurt_t = 0.16;
        self.alert = 3.0;
        let push = match self.kind {
            EnemyKind::Boss => 0.35,
            EnemyKind::Brute => 1.0,
            EnemyKind::Turret => 0.0,
            _ => 2.5,
        };
        let dir = (self.center() - from).normalize_or(Vec2::X);
        self.body.vel += dir * push;
        if self.hp <= 0 {
            self.dead = true;
        }
    }

    fn floor_ahead(&self, level: &Level, dir: f32) -> bool {
        let probe = Vec2::new(
            self.body.pos.x + dir * (self.body.size.x * 0.5 + 0.12),
            self.body.pos.y - 0.15,
        );
        let (c, r) = level.world_to_cell(probe);
        level.is_solid(c, r) || level.is_platform(c, r)
    }

    /// Returns a shot if the enemy fires this frame.
    pub fn update(
        &mut self,
        dt: f32,
        level: &Level,
        player_center: Vec2,
        player_dead: bool,
        on_screen: bool,
        rng: &mut Rng,
    ) -> Vec<EnemyShot> {
        self.fire_cd = (self.fire_cd - dt).max(0.0);
        self.hurt_t = (self.hurt_t - dt).max(0.0);
        if self.kind != EnemyKind::Turret {
            self.attack_anim = (self.attack_anim - dt).max(0.0);
        }
        self.summon_cd = (self.summon_cd - dt).max(0.0);

        if self.dead {
            self.death_t += dt;
            self.body.vel.y = (self.body.vel.y + GRAVITY * dt).max(-28.0);
            self.body.vel.x *= 1.0 - 3.0 * dt;
            move_body(level, &mut self.body, dt);
            return Vec::new();
        }

        let to_player = player_center - self.center();
        let dist = to_player.length();
        let can_see =
            !player_dead && dist < 16.0 && level.line_of_sight(self.center(), player_center);
        // Only react to the player when both in sight and actually on screen,
        // so enemies cannot snipe from outside the view.
        let engaged = can_see && on_screen;
        if engaged {
            self.seen_t += dt;
        } else {
            self.seen_t = 0.0;
        }
        let reaction = match self.kind {
            EnemyKind::Walker => 0.45,
            EnemyKind::Flyer => 0.40,
            EnemyKind::Turret => 0.25,
            EnemyKind::Brute => 0.55,
            EnemyKind::Boss => 0.50,
        };
        let may_fire = engaged && self.seen_t >= reaction;
        if can_see {
            self.alert = 3.0;
            self.aim = to_player.normalize_or(Vec2::X);
            if to_player.x.abs() > 0.1 {
                self.facing = to_player.x.signum();
            }
        }
        self.alert = (self.alert - dt).max(0.0);
        self.walk += dt;

        match self.kind {
            EnemyKind::Turret => {
                self.body.vel = Vec2::ZERO;
                move_body(level, &mut self.body, dt);
                if may_fire && dist < 15.0 {
                    self.charge_t += dt;
                } else {
                    self.charge_t = (self.charge_t - dt * 2.0).max(0.0);
                }
                self.attack_anim = (self.charge_t / 0.85).clamp(0.0, 1.0);
                // Burst fire: volley of three once charged.
                if self.burst_left <= 0 && self.charge_t >= 0.85 && self.fire_cd <= 0.0 {
                    self.burst_left = 3;
                    self.charge_t = 0.0;
                    self.fire_cd = 0.18;
                }
                if self.burst_left > 0 && self.fire_cd <= 0.0 && engaged {
                    self.burst_left -= 1;
                    self.fire_cd = 0.18;
                    if self.burst_left == 0 {
                        self.fire_cd = 1.5 + rng.f32() * 0.5;
                    }
                    self.attack_anim = 1.0;
                    self.charge_t = 0.0;
                    let a = self.aim.y.atan2(self.aim.x) + rng.signed() * 0.045;
                    return vec![EnemyShot {
                        origin: self.eye(),
                        dir: Vec2::new(a.cos(), a.sin()),
                        speed: 21.0,
                        damage: 6,
                    }];
                } else if self.burst_left > 0 && self.fire_cd <= 0.0 {
                    self.burst_left = 0;
                }
                return Vec::new();
            }
            EnemyKind::Walker | EnemyKind::Brute | EnemyKind::Boss => {
                let (walk_speed, chase_speed) = match self.kind {
                    EnemyKind::Walker => (WALK_SPEED, CHASE_SPEED),
                    EnemyKind::Brute => (1.1, 2.1),
                    _ => {
                        if self.enraged() {
                            (1.4, 2.7)
                        } else {
                            (1.0, 1.9)
                        }
                    }
                };
                let mut move_dir = 0.0;
                if can_see || self.alert > 0.0 {
                    let dx = player_center.x - self.body.pos.x;
                    if dx.abs() > 3.5 {
                        move_dir = dx.signum();
                    }
                    self.facing = if dx.abs() > 0.1 {
                        dx.signum()
                    } else {
                        self.facing
                    };
                } else {
                    move_dir = self.patrol_dir;
                    self.facing = self.patrol_dir;
                }
                if move_dir != 0.0 {
                    let wall_ahead = self.body.hit_x == move_dir as i32;
                    if !self.floor_ahead(level, move_dir) || wall_ahead {
                        if self.alert <= 0.0 {
                            self.patrol_dir = -self.patrol_dir;
                        }
                        move_dir = 0.0;
                    }
                }
                let speed = if can_see { chase_speed } else { walk_speed };
                self.body.vel.x = move_dir * speed;
                self.body.vel.y = (self.body.vel.y + GRAVITY * dt).max(-28.0);
                move_body(level, &mut self.body, dt);
                if self.kind == EnemyKind::Boss && self.summon_cd <= 0.0 {
                    self.spawn_minion = true;
                    self.summon_cd = if self.enraged() { 6.0 } else { 9.0 };
                }
            }
            EnemyKind::Flyer => {
                if to_player.x.abs() > 0.1 {
                    self.facing = to_player.x.signum();
                }
                let hover = Vec2::new(
                    player_center.x - to_player.x.signum() * 4.2,
                    player_center.y + 2.2 + (self.walk * 2.2).sin() * 0.6,
                );
                let desired_feet = hover - Vec2::new(0.0, self.body.size.y * 0.5);
                let dir = (desired_feet - self.body.pos).normalize_or_zero();
                let target = dir * 3.4;
                let k = 1.0 - (-6.0 * dt).exp();
                self.body.vel += (target - self.body.vel) * k;
                move_body(level, &mut self.body, dt);
                // Nudge around obstacles.
                if self.body.hit_x != 0 {
                    self.body.vel.y += 6.0 * dt;
                }
                if self.body.hit_y != 0 {
                    self.body.vel.x += 4.0 * dt * self.facing;
                }
            }
        }

        if may_fire && !player_dead && self.fire_cd <= 0.0 {
            let enraged = self.enraged();
            let (range, cd, speed, damage) = match self.kind {
                EnemyKind::Walker => (14.0, 1.15 + rng.f32() * 0.55, 15.0, 7),
                EnemyKind::Flyer => (13.0, 1.5 + rng.f32() * 0.7, 18.0, 6),
                EnemyKind::Brute => (13.0, 1.7 + rng.f32() * 0.5, 13.0, 12),
                EnemyKind::Boss => {
                    if enraged {
                        (15.0, 1.3, 16.0, 10)
                    } else {
                        (15.0, 2.0, 16.0, 10)
                    }
                }
                EnemyKind::Turret => unreachable!(),
            };
            if dist < range {
                self.fire_cd = cd;
                self.attack_anim = 0.28;
                let origin = self.eye();
                let base = (player_center - origin).normalize_or(Vec2::X);
                let base_a = base.y.atan2(base.x);
                if self.kind == EnemyKind::Boss {
                    // Three-way spread.
                    let a = base_a + rng.signed() * 0.03;
                    return [-0.16, 0.0, 0.16]
                        .iter()
                        .map(|off| EnemyShot {
                            origin,
                            dir: Vec2::new((a + off).cos(), (a + off).sin()),
                            speed,
                            damage,
                        })
                        .collect();
                }
                let lead = match self.kind {
                    EnemyKind::Walker => 0.06,
                    EnemyKind::Flyer => 0.03,
                    _ => 0.05,
                };
                let a = base_a + rng.signed() * lead;
                return vec![EnemyShot {
                    origin,
                    dir: Vec2::new(a.cos(), a.sin()),
                    speed,
                    damage,
                }];
            }
        }
        Vec::new()
    }
}
