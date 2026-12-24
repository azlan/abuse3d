use glam::{Vec2, Vec3};

use super::collision::Body;
use super::enemy::{Enemy, EnemyKind};
use super::input::InputState;
use super::level::{Level, SpawnKind, TileKind};
use super::particles::{self, Particle};
use super::player::{PLAYER_W, Player, Shot};
use super::rng::Rng;
use crate::audio::Sfx;
use crate::gfx::scene::Camera;

pub struct Projectile {
    pub pos: Vec2,
    pub z: f32,
    pub vel: Vec2,
    pub life: f32,
    pub damage: i32,
    pub from_player: bool,
    pub radius: f32,
    pub color: Vec3,
    pub gravity: f32,
    pub explosive: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickupKind {
    Health,
    Ammo,
}

pub struct Pickup {
    pub pos: Vec2,
    pub kind: PickupKind,
    pub bob: f32,
}

pub struct Flash {
    pub pos: Vec2,
    pub color: Vec3,
    pub ttl: f32,
    pub max_ttl: f32,
    pub radius: f32,
}

pub struct Door {
    pub cells: Vec<(i32, i32)>,
    pub open: f32,
}

fn aabb_overlap(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> bool {
    a0.x < b1.x && a1.x > b0.x && a0.y < b1.y && a1.y > b0.y
}

fn circle_hits_body(p: Vec2, r: f32, b: &Body) -> bool {
    let (min, max) = b.aabb();
    let closest = p.clamp(min, max);
    (p - closest).length_squared() <= r * r
}

pub struct World {
    pub levels: Vec<Level>,
    pub level_index: usize,
    pub level: Level,
    pub doors: Vec<Door>,
    pub hitstop: f32,
    pub sector_time: f32,
    pub player: Player,
    pub enemies: Vec<Enemy>,
    pub projectiles: Vec<Projectile>,
    pub particles: Vec<Particle>,
    pub pickups: Vec<Pickup>,
    pub flashes: Vec<Flash>,
    pub rng: Rng,
    pub time: f32,
    pub shake: f32,
    pub hit_flash: f32,
    pub exit_reached: bool,
    pub kills: u32,
    pub camera: Vec2,
    pub aim_target: Vec2,
    pub static_lights: Vec<Vec2>,
    /// Sound cues queued this tick; drained by the app for playback.
    pub events: Vec<Sfx>,
    /// Last touched checkpoint position (respawn point on death).
    pub checkpoint: Option<Vec2>,
    checkpoint_points: Vec<Vec2>,
    /// True once the final sector's exit has been reached.
    pub campaign_complete: bool,
}

impl World {
    pub fn new(levels: Vec<Level>) -> Self {
        assert!(!levels.is_empty(), "at least one level is required");
        let level = levels[0].clone();
        let spawn = level
            .find_spawn(SpawnKind::Player)
            .unwrap_or(Vec2::new(3.0, 3.0));
        let mut w = Self {
            levels,
            level_index: 0,
            level,
            doors: Vec::new(),
            hitstop: 0.0,
            sector_time: 0.0,
            player: Player::new(spawn),
            enemies: Vec::new(),
            projectiles: Vec::new(),
            particles: Vec::new(),
            pickups: Vec::new(),
            flashes: Vec::new(),
            rng: Rng::new(0x5eed_1234),
            time: 0.0,
            shake: 0.0,
            hit_flash: 0.0,
            exit_reached: false,
            kills: 0,
            camera: spawn + Vec2::new(0.0, 1.0),
            aim_target: spawn + Vec2::new(4.0, 1.0),
            static_lights: Vec::new(),
            events: Vec::new(),
            checkpoint: None,
            checkpoint_points: Vec::new(),
            campaign_complete: false,
        };
        w.reset();
        w
    }

    pub fn reset(&mut self) {
        self.level = self.levels[self.level_index].clone();
        self.static_lights = self
            .level
            .spawns
            .iter()
            .filter(|(k, _)| *k == SpawnKind::Light)
            .map(|(_, p)| *p)
            .collect();
        self.checkpoint_points = self
            .level
            .spawns
            .iter()
            .filter(|(k, _)| *k == SpawnKind::Checkpoint)
            .map(|(_, p)| *p)
            .collect();
        self.checkpoint = None;
        self.campaign_complete = false;
        self.events.clear();
        // Partition 4-connected door cells into single door units, merging
        // groups whenever a bridging cell connects two of them.
        let mut groups: Vec<Vec<(i32, i32)>> = Vec::new();
        for &cell in &self.level.doors {
            let adjacent = |c: (i32, i32)| (c.0 - cell.0).abs() + (c.1 - cell.1).abs() == 1;
            let mut hit = 0usize;
            while hit < groups.len() {
                if groups[hit].iter().any(|&c| adjacent(c)) {
                    break;
                }
                hit += 1;
            }
            if hit == groups.len() {
                groups.push(vec![cell]);
            } else {
                groups[hit].push(cell);
                let mut i = hit + 1;
                while i < groups.len() {
                    if groups[hit].iter().any(|&a| {
                        groups[i]
                            .iter()
                            .any(|&b| (a.0 - b.0).abs() + (a.1 - b.1).abs() == 1)
                    }) {
                        let extra = groups.remove(i);
                        groups[hit].extend(extra);
                    } else {
                        i += 1;
                    }
                }
            }
        }
        self.doors = groups
            .into_iter()
            .map(|cells| Door { cells, open: 0.0 })
            .collect();
        let spawn = self
            .level
            .find_spawn(SpawnKind::Player)
            .unwrap_or(Vec2::new(3.0, 3.0));
        self.player = Player::new(spawn);
        self.enemies = self
            .level
            .spawns
            .iter()
            .filter_map(|(k, p)| match k {
                SpawnKind::Enemy => Some(Enemy::new(*p, EnemyKind::Walker)),
                SpawnKind::Flyer => Some(Enemy::new(*p, EnemyKind::Flyer)),
                SpawnKind::Turret => Some(Enemy::new(*p, EnemyKind::Turret)),
                SpawnKind::Brute => Some(Enemy::new(*p, EnemyKind::Brute)),
                SpawnKind::Boss => Some(Enemy::new(*p, EnemyKind::Boss)),
                _ => None,
            })
            .collect();
        self.pickups = self
            .level
            .spawns
            .iter()
            .filter_map(|(k, p)| match k {
                SpawnKind::Health => Some(Pickup {
                    pos: *p,
                    kind: PickupKind::Health,
                    bob: 0.0,
                }),
                SpawnKind::Ammo => Some(Pickup {
                    pos: *p,
                    kind: PickupKind::Ammo,
                    bob: 1.3,
                }),
                _ => None,
            })
            .collect();
        self.projectiles.clear();
        self.particles.clear();
        self.flashes.clear();
        self.exit_reached = false;
        self.camera = spawn + Vec2::new(0.0, 1.0);
        self.aim_target = spawn + Vec2::new(4.0, 1.0);
        self.shake = 0.0;
        self.hit_flash = 0.0;
        self.hitstop = 0.0;
        self.sector_time = 0.0;
        self.kills = 0;
    }

    /// Respawn at the last checkpoint (keeping weapons/ammo), or fully
    /// reset the sector when no checkpoint has been touched.
    pub fn respawn(&mut self) {
        let Some(cp) = self.checkpoint else {
            self.reset();
            return;
        };
        let weapon = self.player.weapon;
        let ammo = self.player.ammo;
        self.reset();
        // Checkpoints are stored at the cell center; place the player's feet
        // on the cell floor, centered horizontally.
        self.player.body.pos = cp - Vec2::new(PLAYER_W * 0.5, 0.5);
        self.player.weapon = weapon;
        self.player.ammo = ammo;
        self.checkpoint = Some(cp);
        self.camera = self.player.center() + Vec2::new(0.0, 0.55);
        self.aim_target = self.player.center() + Vec2::new(4.0, 0.4);
    }

    fn update_doors(&mut self, dt: f32) {
        let pcenter = self.player.center();
        let prev_open: Vec<f32> = self.doors.iter().map(|d| d.open).collect();
        for d in &mut self.doors {
            let near = d.cells.iter().any(|&(c, r)| {
                let (min, max) = self.level.cell_bounds(c, r);
                (pcenter - (min + max) * 0.5).length() < 2.6
            });
            let target = if near { 1.0 } else { 0.0 };
            let step = 2.0 * dt;
            d.open = if (target - d.open).abs() <= step {
                target
            } else {
                d.open + (target - d.open).signum() * step
            };
        }
        for (d, prev) in self.doors.iter().zip(prev_open.iter()) {
            if (*prev < 0.55 && d.open >= 0.55) || (*prev > 0.55 && d.open <= 0.55) {
                self.events.push(Sfx::Door);
            }
        }
        for i in 0..self.doors.len() {
            let open = self.doors[i].open;
            for k in 0..self.doors[i].cells.len() {
                let (c, r) = self.doors[i].cells[k];
                let current = self.level.kind_at(c, r);
                if open > 0.55 && current == TileKind::Door {
                    self.level.set_kind(c, r, TileKind::Empty);
                } else if open < 0.55 && current == TileKind::Empty {
                    let (min, max) = self.level.cell_bounds(c, r);
                    let (pmin, pmax) = self.player.body.aabb();
                    if !aabb_overlap(min, max, pmin, pmax) {
                        self.level.set_kind(c, r, TileKind::Door);
                    }
                }
            }
        }
    }

    /// The 2.5D camera used both for aiming and rendering.
    pub fn camera(&self, aspect: f32) -> Camera {
        let mut cam = Camera::new(aspect);
        let eye_z = 11.5;
        let half_h = eye_z * (cam.fov_y * 0.5).tan();
        let half_w = half_h * aspect;
        let lw = self.level.w as f32;
        let lh = self.level.h as f32;
        let mut cx = self.camera.x;
        let mut cy = self.camera.y;
        cx = if lw > 2.0 * half_w {
            cx.clamp(half_w, lw - half_w)
        } else {
            lw * 0.5
        };
        cy = if lh > 2.0 * half_h {
            cy.clamp(half_h, lh - half_h)
        } else {
            lh * 0.5
        };
        let shake =
            Vec2::new((self.time * 91.0).sin(), (self.time * 73.0).cos()) * self.shake * 0.12;
        let target = Vec3::new(cx + shake.x, cy + shake.y, 0.0);
        cam.target = target;
        cam.eye = target + Vec3::new(0.0, 0.85, eye_z);
        cam
    }

    pub fn update(&mut self, dt: f32, input: &InputState, screen: Vec2) {
        if input.restart && (self.player.dead || self.exit_reached) {
            if self.player.dead {
                self.respawn();
                return;
            }
            if self.campaign_complete {
                self.level_index = 0;
                self.reset();
            } else if self.level_index + 1 < self.levels.len() {
                self.level_index += 1;
                self.reset();
            } else {
                self.campaign_complete = true;
            }
            return;
        }
        if self.hitstop > 0.0 {
            self.hitstop -= dt;
            return;
        }
        self.time += dt;
        self.sector_time += dt;
        self.shake = (self.shake - dt * 3.0).max(0.0);
        self.hit_flash = (self.hit_flash - dt * 2.2).max(0.0);
        for f in &mut self.flashes {
            f.ttl -= dt;
        }
        self.flashes.retain(|f| f.ttl > 0.0);

        // Once the exit is reached, freeze combat so the level can't be
        // failed on the way to the mission-complete screen.
        if self.exit_reached {
            return;
        }
        self.update_doors(dt);

        let aspect = screen.x / screen.y.max(1.0);
        let cam = self.camera(aspect);
        if let Some(hit) = cam.plane_hit(input.mouse_ndc, 0.0) {
            self.aim_target = hit.truncate();
        }

        // Smooth follow with a slight aim look-ahead.
        let center = self.player.center();
        let look = (self.aim_target - center).clamp_length_max(4.5) * 0.22;
        let desired = center + look + Vec2::new(0.0, 0.55);
        let k = 1.0 - (-9.0 * dt).exp();
        self.camera += (desired - self.camera) * k;

        // Player.
        let prev_weapon = self.player.weapon;
        let was_dead = self.player.dead;
        let shots = self
            .player
            .update(dt, input, &self.level, self.aim_target, &mut self.rng);
        if self.player.weapon != prev_weapon {
            self.events.push(Sfx::Switch);
        }
        if self.player.dead && !was_dead {
            self.events.push(Sfx::Death);
        }
        if self.player.just_dashed {
            self.events.push(Sfx::Dash);
        }
        if !shots.is_empty() {
            self.events.push(match self.player.weapon {
                1 => Sfx::ShotShotgun,
                2 => Sfx::ShotPlasma,
                3 => Sfx::ShotGrenade,
                _ => Sfx::ShotPistol,
            });
            let muzzle = self.player.shoulder() + self.player.aim_dir * 0.55;
            self.flashes.push(Flash {
                pos: muzzle,
                color: Vec3::new(1.0, 0.8, 0.45),
                ttl: 0.05,
                max_ttl: 0.05,
                radius: 3.5,
            });
            particles::smoke(&mut self.particles, muzzle, 0.05, &mut self.rng);
            self.shake = self.shake.max(0.35);
            for s in shots {
                self.spawn_shot(s);
            }
        }
        if self.player.just_jumped {
            self.events.push(Sfx::Jump);
            let feet = self.player.body.pos;
            particles::sparks(
                &mut self.particles,
                feet,
                0.0,
                Vec2::NEG_Y,
                Vec3::new(0.4, 0.4, 0.42),
                4,
                &mut self.rng,
            );
        }
        if self.player.dash_t > 0.0 {
            let p = self.player.center();
            let life = 0.16;
            self.particles.push(Particle {
                pos: p,
                z: 0.1,
                vel: -self.player.aim_dir * 2.0,
                vz: 0.0,
                life,
                max_life: life,
                size: 0.07,
                color: Vec3::new(0.2, 0.6, 0.9),
                gravity: 0.0,
                drag: 3.0,
            });
        }

        // Enemies.
        let pc = self.player.center();
        let pd = self.player.dead;
        // Visible world-space rectangle on the gameplay plane, used so
        // enemies only engage once they are actually on screen.
        let half_h = cam.eye.z * (cam.fov_y * 0.5).tan();
        let half_w = half_h * aspect;
        let view_center = cam.target.truncate();
        let mut enemy_shots = Vec::new();
        let mut minion_spawns: Vec<Vec2> = Vec::new();
        for e in &mut self.enemies {
            let c = e.center();
            let on_screen =
                (c.x - view_center.x).abs() <= half_w && (c.y - view_center.y).abs() <= half_h;
            enemy_shots.extend(e.update(dt, &self.level, pc, pd, on_screen, &mut self.rng));
            if e.spawn_minion {
                e.spawn_minion = false;
                if on_screen && !self.player.dead {
                    // Pick a clear, in-bounds spot near the boss to summon at.
                    let mut at = c + Vec2::new(e.facing * 1.6, e.body.size.y * 0.6);
                    for off in [
                        Vec2::ZERO,
                        Vec2::new(-e.facing * 3.2, 0.0),
                        Vec2::new(0.0, 1.2),
                        Vec2::new(0.0, -1.2),
                    ] {
                        let cand = c + Vec2::new(e.facing * 1.6, e.body.size.y * 0.6) + off;
                        let (cc, rr) = self.level.world_to_cell(cand);
                        if cc >= 1
                            && rr >= 1
                            && cc + 1 < self.level.w as i32
                            && rr + 1 < self.level.h as i32
                            && !self.level.is_solid(cc, rr)
                        {
                            at = cand;
                            break;
                        }
                    }
                    minion_spawns.push(at);
                }
            }
        }
        for at in minion_spawns {
            self.enemies.push(Enemy::new(at, EnemyKind::Flyer));
            particles::burst(
                &mut self.particles,
                at,
                0.0,
                Vec3::new(0.8, 0.4, 1.0),
                16,
                &mut self.rng,
            );
        }
        if !enemy_shots.is_empty() {
            self.events.push(Sfx::EnemyShot);
        }
        for s in enemy_shots {
            self.flashes.push(Flash {
                pos: s.origin,
                color: Vec3::new(0.9, 0.3, 1.0),
                ttl: 0.05,
                max_ttl: 0.05,
                radius: 2.8,
            });
            self.projectiles.push(Projectile {
                pos: s.origin,
                z: 0.0,
                vel: s.dir * s.speed,
                life: 4.0,
                damage: s.damage,
                from_player: false,
                radius: 0.09,
                color: Vec3::new(0.9, 0.35, 1.0),
                gravity: 0.0,
                explosive: false,
            });
        }

        // Contact damage.
        if !self.player.dead {
            for e in &self.enemies {
                if !e.dead && e.body.overlaps(&self.player.body) {
                    let from = e.center();
                    if self.player.invuln <= 0.0 {
                        let dmg = match e.kind {
                            EnemyKind::Walker => 14,
                            EnemyKind::Flyer => 10,
                            EnemyKind::Turret => 8,
                            EnemyKind::Brute => 20,
                            EnemyKind::Boss => 26,
                        };
                        self.player.hurt(dmg, from);
                        self.events.push(Sfx::Hurt);
                        self.hit_flash = 1.0;
                        self.shake = self.shake.max(0.6);
                        particles::sparks(
                            &mut self.particles,
                            self.player.center(),
                            0.0,
                            Vec2::X,
                            Vec3::new(0.9, 0.2, 0.2),
                            8,
                            &mut self.rng,
                        );
                    }
                }
            }
        }

        // Projectiles.
        let mut projs = std::mem::take(&mut self.projectiles);
        let mut survivors = Vec::with_capacity(projs.len());
        for mut p in projs.drain(..) {
            let mut hit = false;
            p.vel.y += p.gravity * dt;
            let disp = p.vel * dt;
            let steps = ((disp.length() / 0.15).ceil() as i32).max(1);
            let step = disp / steps as f32;
            for _ in 0..steps {
                p.pos += step;
                let (c, r) = self.level.world_to_cell(p.pos);
                if self.level.is_solid(c, r) {
                    let n = -step.normalize_or_zero();
                    if !p.explosive {
                        particles::sparks(
                            &mut self.particles,
                            p.pos,
                            p.z,
                            n,
                            p.color,
                            6,
                            &mut self.rng,
                        );
                    }
                    hit = true;
                    break;
                }
                if p.from_player {
                    let mut kill_at: Option<(Vec2, EnemyKind)> = None;
                    for e in &mut self.enemies {
                        if !e.dead && circle_hits_body(p.pos, p.radius, &e.body) {
                            if !p.explosive {
                                let was = e.dead;
                                e.hurt(p.damage, p.pos - p.vel.normalize_or_zero() * 0.2);
                                if e.dead && !was {
                                    kill_at = Some((e.center(), e.kind));
                                } else {
                                    self.events.push(Sfx::Hit);
                                }
                            }
                            hit = true;
                            break;
                        }
                    }
                    if let Some((at, kind)) = kill_at {
                        self.register_kill(at, kind);
                    }
                } else if circle_hits_body(p.pos, p.radius, &self.player.body) {
                    if !p.explosive && self.player.hurt(p.damage, p.pos) {
                        self.events.push(Sfx::Hurt);
                        self.hit_flash = 1.0;
                        self.shake = self.shake.max(0.5);
                        particles::sparks(
                            &mut self.particles,
                            p.pos,
                            p.z,
                            Vec2::X,
                            Vec3::new(1.0, 0.3, 0.3),
                            8,
                            &mut self.rng,
                        );
                    }
                    hit = true;
                }
                if hit {
                    break;
                }
            }
            p.life -= dt;
            // Grenades also detonate when their fuse runs out in mid-air.
            if p.explosive && (hit || p.life <= 0.0) {
                self.explode(p.pos, p.damage);
            }
            if !hit && p.life > 0.0 {
                survivors.push(p);
            }
        }
        self.projectiles = survivors;

        // Particles.
        self.particles.retain_mut(|p| p.update(dt));

        // Pickups (a dead ragdoll must not collect items or trigger progress).
        let pcenter = self.player.center();
        for p in &mut self.pickups {
            p.bob += dt * 2.5;
            if !self.player.dead && (pcenter - p.pos).length() < 0.95 {
                match p.kind {
                    PickupKind::Health => self.player.heal(30),
                    PickupKind::Ammo => {
                        self.player.ammo[1] += 16;
                        self.player.ammo[2] += 40;
                        self.player.ammo[3] += 4;
                    }
                }
                let col = match p.kind {
                    PickupKind::Health => Vec3::new(0.3, 1.0, 0.4),
                    PickupKind::Ammo => Vec3::new(1.0, 0.8, 0.25),
                };
                particles::burst(&mut self.particles, p.pos, 0.0, col, 14, &mut self.rng);
                self.events.push(Sfx::Pickup);
                p.pos = Vec2::new(-1000.0, -1000.0);
            }
        }
        self.pickups.retain(|p| p.pos.x > -500.0);

        // Checkpoints.
        for cp in &self.checkpoint_points {
            if !self.player.dead && self.checkpoint != Some(*cp) && (pcenter - *cp).length() < 1.1 {
                self.checkpoint = Some(*cp);
                self.events.push(Sfx::Pickup);
                particles::burst(
                    &mut self.particles,
                    *cp + Vec2::new(0.0, 0.5),
                    0.0,
                    Vec3::new(0.3, 0.9, 1.0),
                    20,
                    &mut self.rng,
                );
                self.flashes.push(Flash {
                    pos: *cp + Vec2::new(0.0, 0.5),
                    color: Vec3::new(0.3, 0.8, 1.0),
                    ttl: 0.2,
                    max_ttl: 0.2,
                    radius: 5.0,
                });
            }
        }

        // Exit.
        if !self.exit_reached && !self.player.dead {
            let (min, max) = self.player.body.aabb();
            if self.level.rect_overlaps_exit(min, max) {
                self.exit_reached = true;
                self.events.push(Sfx::Exit);
                let at = self.player.center();
                particles::burst(
                    &mut self.particles,
                    at,
                    0.0,
                    Vec3::new(0.3, 1.0, 0.6),
                    40,
                    &mut self.rng,
                );
            }
        }
        // Corpse cleanup.
        self.enemies.retain(|e| !(e.dead && e.death_t > 1.4));
    }

    /// Book-keeping for an enemy kill: stats, feedback particles, drops.
    fn register_kill(&mut self, at: Vec2, kind: EnemyKind) {
        self.kills += 1;
        self.hitstop = 0.03;
        self.shake = self.shake.max(0.7);
        self.events.push(Sfx::Kill);
        particles::burst(
            &mut self.particles,
            at,
            0.0,
            Vec3::new(0.6, 0.9, 0.3),
            24,
            &mut self.rng,
        );
        self.flashes.push(Flash {
            pos: at,
            color: Vec3::new(0.5, 1.0, 0.4),
            ttl: 0.12,
            max_ttl: 0.12,
            radius: 6.0,
        });
        let drop = |kind_pickup: PickupKind, off: Vec2| Pickup {
            pos: at + off,
            kind: kind_pickup,
            bob: 0.0,
        };
        match kind {
            EnemyKind::Brute => self.pickups.push(drop(PickupKind::Health, Vec2::ZERO)),
            EnemyKind::Turret => self.pickups.push(drop(PickupKind::Ammo, Vec2::ZERO)),
            EnemyKind::Boss => {
                self.pickups
                    .push(drop(PickupKind::Health, Vec2::new(-0.8, 0.0)));
                self.pickups
                    .push(drop(PickupKind::Ammo, Vec2::new(0.8, 0.0)));
                self.shake = self.shake.max(1.4);
                self.hitstop = 0.12;
            }
            _ => {}
        }
    }

    /// Area damage for explosive projectiles, with falloff. Friendly fire
    /// applies to the player as well (mind your range).
    fn explode(&mut self, at: Vec2, damage: i32) {
        let radius = 2.4f32;
        self.events.push(Sfx::Explosion);
        self.shake = self.shake.max(1.0);
        self.hitstop = self.hitstop.max(0.05);
        self.flashes.push(Flash {
            pos: at,
            color: Vec3::new(1.0, 0.6, 0.25),
            ttl: 0.16,
            max_ttl: 0.16,
            radius: 7.0,
        });
        particles::burst(
            &mut self.particles,
            at,
            0.0,
            Vec3::new(1.0, 0.55, 0.2),
            30,
            &mut self.rng,
        );
        particles::sparks(
            &mut self.particles,
            at,
            0.0,
            Vec2::Y,
            Vec3::new(1.0, 0.7, 0.3),
            14,
            &mut self.rng,
        );
        let mut kills: Vec<(Vec2, EnemyKind)> = Vec::new();
        for e in &mut self.enemies {
            if e.dead {
                continue;
            }
            let d = (e.center() - at).length();
            if d < radius {
                let fall = 1.0 - d / radius;
                let was = e.dead;
                e.hurt(((damage as f32) * fall).max(1.0) as i32, at);
                if e.dead && !was {
                    kills.push((e.center(), e.kind));
                }
            }
        }
        for (at2, kind) in kills {
            self.register_kill(at2, kind);
        }
        let d = (self.player.center() - at).length();
        if d < radius {
            let fall = 1.0 - d / radius;
            let dmg = ((damage as f32 * 0.4 * fall) as i32).max(1);
            if self.player.hurt(dmg, at) {
                self.events.push(Sfx::Hurt);
                self.hit_flash = 1.0;
            }
        }
    }

    fn spawn_shot(&mut self, s: Shot) {
        self.projectiles.push(Projectile {
            pos: s.origin,
            z: 0.0,
            vel: s.dir * s.speed,
            life: 3.0,
            damage: s.damage,
            from_player: true,
            radius: s.radius,
            color: s.color,
            gravity: s.gravity,
            explosive: s.explosive,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::input::InputState;

    const FLOOR: &str = "\
....................
....................
....................
....................
....................
....................
....................
....................
....................
..P.................
####################";

    fn screen() -> Vec2 {
        Vec2::new(1280.0, 720.0)
    }

    #[test]
    fn player_moves_and_fires() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.3, 0.0);
        input.right = true;
        let x0 = w.player.body.pos.x;
        for _ in 0..240 {
            w.update(1.0 / 120.0, &input, screen());
        }
        assert!(w.player.body.pos.x > x0 + 1.5, "x={}", w.player.body.pos.x);

        input.fire = true;
        let n0 = w.projectiles.len();
        for _ in 0..12 {
            w.update(1.0 / 120.0, &input, screen());
        }
        assert!(w.projectiles.len() > n0, "no projectile spawned");
    }

    #[test]
    fn tap_is_a_short_step_and_hold_runs() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.3, 0.0);
        let x0 = w.player.body.pos.x;
        input.right = true;
        for _ in 0..12 {
            w.update(1.0 / 120.0, &input, screen()); // ~100 ms tap
        }
        input.right = false;
        for _ in 0..60 {
            w.update(1.0 / 120.0, &input, screen());
        }
        let tap = w.player.body.pos.x - x0;
        assert!(tap > 0.1 && tap < 0.4, "tap moved {tap} tiles");
        // Holding the key still reaches full run speed.
        let x1 = w.player.body.pos.x;
        input.right = true;
        for _ in 0..120 {
            w.update(1.0 / 120.0, &input, screen());
        }
        let held = w.player.body.pos.x - x1;
        assert!(held > 5.0, "held moved only {held} tiles");
    }

    #[test]
    fn projectiles_damage_enemy() {
        let src = FLOOR.replace("....................\n..P", "........a...........\n..P");
        let mut w = World::new(vec![Level::from_ascii("t", &src)]);
        assert_eq!(w.enemies.len(), 1);
        let hp0 = w.enemies[0].hp;
        let at = w.enemies[0].center();
        w.projectiles.push(Projectile {
            pos: at - Vec2::new(0.3, 0.0),
            z: 0.0,
            vel: Vec2::new(30.0, 0.0),
            life: 1.0,
            damage: 10,
            from_player: true,
            radius: 0.1,
            color: Vec3::ONE,
            gravity: 0.0,
            explosive: false,
        });
        let input = InputState::default();
        for _ in 0..4 {
            w.update(1.0 / 120.0, &input, screen());
        }
        assert!(
            w.enemies.is_empty() || w.enemies[0].hp < hp0,
            "enemy untouched"
        );
    }

    #[test]
    fn exit_triggers() {
        let src = FLOOR.replace("....................\n..P", "..X.................\n..P");
        let mut w = World::new(vec![Level::from_ascii("t", &src)]);
        let mut input = InputState::default();
        input.right = true;
        input.mouse_ndc = Vec2::new(0.3, 0.0);
        for _ in 0..240 {
            w.update(1.0 / 120.0, &input, screen());
            if w.exit_reached {
                break;
            }
        }
        assert!(w.exit_reached);
    }

    #[test]
    fn long_random_session_stays_sane() {
        let mut w = World::new(crate::headless::campaign());
        let mut rng = Rng::new(7);
        let mut input = InputState::default();
        for i in 0..2400 {
            if i % 30 == 0 {
                input.left = rng.f32() < 0.4;
                input.right = rng.f32() < 0.6;
                input.jump = rng.f32() < 0.4;
                input.fire = rng.f32() < 0.7;
                input.down = rng.f32() < 0.1;
                input.alt = rng.f32() < 0.1;
                input.switch = if rng.f32() < 0.1 { 1 } else { 0 };
                input.mouse_ndc = Vec2::new(rng.range(-0.8, 0.8), rng.range(-0.6, 0.6));
            }
            w.update(1.0 / 120.0, &input, screen());
            let p = w.player.body.pos;
            assert!(
                p.x >= 0.0 && p.x <= w.level.w as f32 && p.y >= 0.0 && p.y <= w.level.h as f32,
                "escaped level: {p:?}"
            );
        }
    }
}

#[cfg(test)]
mod door_tests {
    use super::*;
    use crate::game::input::InputState;

    #[test]
    fn doors_open_near_player() {
        let mut w = World::new(vec![Level::from_ascii("t", "....\n.D..\n.P..\n####")]);
        assert_eq!(w.doors.len(), 1);
        let input = InputState::default();
        for _ in 0..90 {
            w.update(1.0 / 120.0, &input, Vec2::new(1280.0, 720.0));
        }
        println!("open={} kind={:?}", w.doors[0].open, w.level.kind_at(1, 1));
        assert!(w.doors[0].open > 0.9);
        assert_eq!(w.level.kind_at(1, 1), TileKind::Empty);
    }
}

#[cfg(test)]
mod ladder_tests {
    use super::*;
    use crate::game::input::InputState;

    #[test]
    fn climbs_ladder() {
        let src = "....\n....\n.H..\n.H..\n.H..\n.H..\n.H..\n.H..\n.P..\n####";
        let mut w = World::new(vec![Level::from_ascii("t", src)]);
        let y0 = w.player.body.pos.y;
        let mut input = InputState::default();
        input.up = true;
        input.jump = true; // W sets both up and jump in the real app
        for _ in 0..180 {
            w.update(1.0 / 120.0, &input, Vec2::new(1280.0, 720.0));
        }
        assert!(
            w.player.body.pos.y > y0 + 2.0,
            "y={} y0={}",
            w.player.body.pos.y,
            y0
        );
    }
}

#[cfg(test)]
mod campaign_tests {
    use super::*;
    use crate::game::input::InputState;

    #[test]
    fn exit_advances_campaign() {
        let mut w = World::new(crate::headless::campaign());
        assert_eq!(w.level_index, 0);
        w.exit_reached = true;
        let mut input = InputState::default();
        input.restart = true;
        w.update(1.0 / 120.0, &input, Vec2::new(1280.0, 720.0));
        assert_eq!(w.level_index, 1);
        assert!(!w.exit_reached);
    }
}

#[cfg(test)]
mod tests2 {
    use super::*;
    use crate::game::input::InputState;

    const FLOOR2: &str = "\
................................
................................
................................
................................
................................
................................
................................
................................
................................
..P..c........a....u....r....K
################################";

    fn scr() -> Vec2 {
        Vec2::new(1280.0, 720.0)
    }

    #[test]
    fn plasma_and_grenade_fire() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.5, 0.0);
        input.select = 2;
        w.update(1.0 / 120.0, &input, scr());
        assert_eq!(w.player.weapon, 2);
        input.select = -1;
        input.fire = true;
        w.update(1.0 / 120.0, &input, scr());
        assert!(
            w.projectiles.iter().any(|p| p.color.x < 0.5),
            "no plasma bolt"
        );
        // Grenade launcher: gravity arc + explosive flag.
        w.projectiles.clear();
        input.select = 3;
        w.update(1.0 / 120.0, &input, scr());
        assert_eq!(w.player.weapon, 3);
        input.select = -1;
        for _ in 0..40 {
            w.update(1.0 / 120.0, &input, scr());
            if w.projectiles.iter().any(|p| p.explosive) {
                break;
            }
        }
        assert!(
            w.projectiles.iter().any(|p| p.explosive),
            "no grenade spawned"
        );
    }

    #[test]
    fn grenade_explosion_damages_area() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        let at = w.enemies[0].center();
        w.projectiles.push(Projectile {
            pos: at + Vec2::new(0.4, 0.2),
            z: 0.0,
            vel: Vec2::new(0.0, -6.0),
            life: 1.0,
            damage: 45,
            from_player: true,
            radius: 0.13,
            color: Vec3::ONE,
            gravity: 0.0,
            explosive: true,
        });
        let hp0 = w.enemies[0].hp;
        let input = InputState::default();
        for _ in 0..30 {
            w.update(1.0 / 120.0, &input, scr());
            if w.events.contains(&Sfx::Explosion) {
                break;
            }
        }
        assert!(w.events.contains(&Sfx::Explosion), "no explosion event");
        assert!(
            w.enemies.is_empty() || w.enemies[0].hp < hp0,
            "explosion dealt no damage"
        );
    }

    #[test]
    fn turret_charges_and_bursts() {
        let src = "..............................\n..............................\n..............................\n..............................\n..P..........u................\n##############################";
        let mut w = World::new(vec![Level::from_ascii("t", src)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.5, 0.0);
        let mut fired = false;
        for _ in 0..400 {
            w.update(1.0 / 120.0, &input, scr());
            w.events.clear();
            if !w.projectiles.is_empty() {
                fired = true;
                break;
            }
        }
        assert!(fired, "turret never fired");
    }

    #[test]
    fn level01_exit_is_walkable() {
        // Walk in through the security door at floor level and touch the exit.
        let mut w = World::new(vec![Level::from_ascii("t", crate::headless::LEVEL1_SRC)]);
        w.player.body.pos = Vec2::new(15.5, 18.0);
        w.player.body.vel = Vec2::ZERO;
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(-0.3, 0.0);
        input.left = true;
        let mut reached = false;
        for _ in 0..600 {
            w.player.invuln = 1.0;
            w.update(1.0 / 120.0, &input, scr());
            if w.exit_reached {
                reached = true;
                break;
            }
        }
        assert!(reached, "could not walk into the level01 exit chamber");
    }

    #[test]
    fn offscreen_enemy_does_not_fire() {
        // Turret far to the right, in line of sight but outside the camera view.
        let src = "............................................................\n............................................................\n............................................................\n............................................................\n..P........................................u................\n############################################################";
        let mut w = World::new(vec![Level::from_ascii("t", src)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.5, 0.0);
        for _ in 0..400 {
            w.update(1.0 / 120.0, &input, scr());
        }
        assert!(
            w.projectiles.is_empty(),
            "offscreen turret fired {} projectile(s)",
            w.projectiles.len()
        );
        assert!(w.player.hp == w.player.max_hp, "player was hit off screen");
    }

    #[test]
    fn boss_summons_and_enrages() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        // Stand near the boss so it is on screen (summons are screen-gated).
        w.player.body.pos = Vec2::new(26.0, 1.0);
        w.camera = Vec2::new(27.0, 2.0);
        w.aim_target = Vec2::new(30.0, 2.0);
        let boss = w
            .enemies
            .iter_mut()
            .find(|e| e.kind == EnemyKind::Boss)
            .expect("boss present");
        assert!(!boss.enraged());
        boss.summon_cd = 0.01;
        boss.hp = 100;
        assert!(boss.enraged());
        let n0 = w.enemies.len();
        let input = InputState::default();
        for _ in 0..10 {
            w.update(1.0 / 120.0, &input, scr());
        }
        assert!(w.enemies.len() > n0, "boss summoned no minion");
        assert!(
            w.enemies.iter().any(|e| e.kind == EnemyKind::Flyer),
            "minion is not a flyer"
        );
    }

    #[test]
    fn checkpoint_respawn_keeps_progress() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.5, 0.0);
        input.right = true;
        for _ in 0..240 {
            w.update(1.0 / 120.0, &input, scr());
            if w.checkpoint.is_some() {
                break;
            }
        }
        let cp = w.checkpoint.expect("checkpoint touched");
        w.player.ammo[2] = 17;
        w.player.hurt(999, w.player.center());
        assert!(w.player.dead);
        let mut rst = InputState::default();
        rst.restart = true;
        w.update(1.0 / 120.0, &rst, scr());
        assert!(!w.player.dead, "did not respawn");
        assert!(
            (w.player.center().x - cp.x).abs() < 1.5,
            "respawned away from checkpoint"
        );
        assert_eq!(w.player.ammo[2], 17, "ammo not preserved");
    }

    #[test]
    fn campaign_third_sector_and_completion() {
        let mut w = World::new(crate::headless::campaign());
        assert_eq!(w.levels.len(), 3);
        w.level_index = 1;
        w.reset();
        w.exit_reached = true;
        let mut rst = InputState::default();
        rst.restart = true;
        w.update(1.0 / 120.0, &rst, scr());
        assert_eq!(w.level_index, 2);
        w.exit_reached = true;
        let mut rst = InputState::default();
        rst.restart = true;
        w.update(1.0 / 120.0, &rst, scr());
        assert_eq!(w.level_index, 2);
        assert!(w.campaign_complete);
        let mut rst = InputState::default();
        rst.restart = true;
        w.update(1.0 / 120.0, &rst, scr());
        assert_eq!(w.level_index, 0);
        assert!(!w.campaign_complete);
    }

    const DOOR_WALL: &str = "\
................
..P....D........
################";

    #[test]
    fn closed_door_blocks_player_and_projectiles() {
        let mut w = World::new(vec![Level::from_ascii("t", DOOR_WALL)]);
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.8, 0.0);
        input.right = true;
        for _ in 0..120 {
            w.update(1.0 / 120.0, &input, scr());
        }
        assert!(w.player.body.pos.x < 7.0, "player passed a closed door");
        assert_eq!(w.level.kind_at(7, 1), TileKind::Door, "door opened");

        // Enemy shot from the far side must not pass through the closed door.
        w.projectiles.push(Projectile {
            pos: Vec2::new(9.0, 1.6),
            z: 0.0,
            vel: Vec2::new(-30.0, 0.0),
            life: 1.0,
            damage: 5,
            from_player: false,
            radius: 0.1,
            color: Vec3::ONE,
            gravity: 0.0,
            explosive: false,
        });
        let hp = w.player.hp;
        for _ in 0..20 {
            w.update(1.0 / 120.0, &input, scr());
        }
        assert_eq!(w.player.hp, hp, "shot passed through closed door");
    }

    #[test]
    fn invulnerable_player_gets_no_hurt_feedback() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        w.player.invuln = 1.0;
        let hp = w.player.hp;
        w.projectiles.push(Projectile {
            pos: w.player.center(),
            z: 0.0,
            vel: Vec2::ZERO,
            life: 1.0,
            damage: 20,
            from_player: false,
            radius: 0.2,
            color: Vec3::ONE,
            gravity: 0.0,
            explosive: false,
        });
        w.events.clear();
        w.hit_flash = 0.0;
        let input = InputState::default();
        w.update(1.0 / 120.0, &input, scr());
        assert_eq!(w.player.hp, hp);
        assert!(
            !w.events.contains(&Sfx::Hurt),
            "hurt SFX while invulnerable"
        );
        assert_eq!(w.hit_flash, 0.0, "red flash while invulnerable");
    }

    #[test]
    fn releasing_ladder_keys_falls() {
        let mut w = World::new(vec![Level::from_ascii(
            "t",
            "\
................
..H.............
..H.............
..H.............
################",
        )]);
        w.player.body.pos = Vec2::new(2.5, 1.0);
        let mut input = InputState::default();
        input.up = true;
        for _ in 0..20 {
            w.update(1.0 / 120.0, &input, scr());
        }
        assert!(w.player.climbing, "did not start climbing");
        input.up = false;
        let y_top = w.player.body.pos.y;
        for _ in 0..60 {
            w.update(1.0 / 120.0, &input, scr());
        }
        assert!(!w.player.climbing, "stuck on ladder after key release");
        assert!(w.player.body.pos.y < y_top, "did not fall off ladder");
    }

    #[test]
    fn grenade_detonates_when_fuse_expires() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        w.projectiles.push(Projectile {
            pos: Vec2::new(10.0, 6.0),
            z: 0.0,
            vel: Vec2::ZERO,
            life: 0.01,
            damage: 30,
            from_player: true,
            radius: 0.12,
            color: Vec3::ONE,
            gravity: 0.0,
            explosive: true,
        });
        w.events.clear();
        for _ in 0..3 {
            w.update(1.0 / 120.0, &InputState::default(), scr());
        }
        assert!(w.events.contains(&Sfx::Explosion), "grenade vanished");
        assert!(w.projectiles.is_empty());
    }

    #[test]
    fn dead_player_does_not_collect_pickups() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        let at = w.player.center();
        w.pickups.push(Pickup {
            pos: at,
            kind: PickupKind::Health,
            bob: 0.0,
        });
        w.player.hurt(999, at);
        assert!(w.player.dead);
        w.update(1.0 / 120.0, &InputState::default(), scr());
        assert_eq!(w.player.hp, 0, "corpse was healed");
        assert!(
            w.pickups.iter().any(|p| p.pos.x > -500.0),
            "corpse took pickup"
        );
    }

    #[test]
    fn kills_reset_between_sectors() {
        let mut w = World::new(vec![Level::from_ascii("t", FLOOR2)]);
        w.kills = 9;
        w.reset();
        assert_eq!(w.kills, 0);
    }
}
