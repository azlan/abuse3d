use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

use super::character;
use super::level::{Level, TileKind};
use super::world::{PickupKind, World};
use crate::gfx::scene::{HudQuad, Instance, Light, Scene};
use crate::gfx::textures;

fn inst(model: Mat4, tex: u32, color: Vec4, emissive: f32, spec: f32) -> Instance {
    Instance {
        model,
        color,
        uv_scale: Vec2::ONE,
        uv_offset: Vec2::ZERO,
        tex,
        emissive,
        spec,
    }
}

fn hash2(x: i32, y: i32) -> u32 {
    let mut n = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    n ^= n >> 13;
    n = n.wrapping_mul(1_274_126_177);
    n ^ (n >> 16)
}

fn material_for(base: u8, c: i32, r: i32) -> u32 {
    let h = hash2(c, r);
    match base {
        0 => {
            if h % 9 == 0 {
                textures::RUST
            } else if h % 5 == 0 {
                textures::CONCRETE
            } else {
                textures::METAL
            }
        }
        1 => textures::RUST,
        2 => textures::CONCRETE,
        3 => textures::GRATE,
        4 => textures::HAZARD,
        6 => textures::PIPE,
        7 => textures::NEON,
        8 => textures::BG_WALL,
        9 => textures::CONSOLE,
        _ => textures::METAL,
    }
}

fn tile_ao(level: &Level, c: i32, r: i32) -> f32 {
    let mut n = 0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            if (dx != 0 || dy != 0) && level.is_solid(c + dx, r + dy) {
                n += 1;
            }
        }
    }
    (1.0 - n as f32 * 0.055).max(0.6)
}

fn push_level(scene: &mut Scene, world: &World) {
    let level = &world.level;

    // Deep background planes.
    let (w, h) = (level.w as f32, level.h as f32);
    scene.instances.push(inst(
        Mat4::from_scale_rotation_translation(
            Vec3::new(w, h, 0.05),
            Quat::IDENTITY,
            Vec3::new(w * 0.5, h * 0.5, -5.2),
        ),
        textures::BG_WALL,
        Vec4::new(0.8, 0.9, 1.05, 1.0),
        0.0,
        0.05,
    ));
    scene.instances.push(inst(
        Mat4::from_scale_rotation_translation(
            Vec3::new(w, h, 0.05),
            Quat::IDENTITY,
            Vec3::new(w * 0.5, h * 0.5, -2.7),
        ),
        textures::BG_WALL,
        Vec4::new(1.35, 1.45, 1.6, 1.0),
        0.0,
        0.1,
    ));
    // Structural girders receding into the dark.
    for c in (4..level.w).step_by(11) {
        scene.instances.push(inst(
            Mat4::from_scale_rotation_translation(
                Vec3::new(0.42, h, 0.3),
                Quat::IDENTITY,
                Vec3::new(c as f32 + 0.5, h * 0.5, -1.55),
            ),
            textures::METAL,
            Vec4::new(0.6, 0.65, 0.7, 1.0),
            0.0,
            0.4,
        ));
    }
    for r in [6.0, 14.0, 20.0] {
        scene.instances.push(inst(
            Mat4::from_scale_rotation_translation(
                Vec3::new(w, 0.28, 0.28),
                Quat::IDENTITY,
                Vec3::new(w * 0.5, r, -1.9),
            ),
            textures::PIPE,
            Vec4::new(0.4, 0.44, 0.48, 1.0),
            0.0,
            0.5,
        ));
    }

    // Build into the scene's existing mesh buffer (kept across frames) so the
    // per-frame vertices are neither reallocated nor copied afterwards.
    let mut mesh_verts = std::mem::take(&mut scene.mesh);
    mesh_verts.clear();
    let mut mesh = crate::gfx::mesh::MeshBuilder::new(&mut mesh_verts);
    for r in 0..level.h as i32 {
        for c in 0..level.w as i32 {
            let t = level.tile_at(c, r);
            let (min, max) = level.cell_bounds(c, r);
            let center = (min + max) * 0.5;
            match t.kind {
                TileKind::Solid => {
                    let ao = tile_ao(level, c, r);
                    scene.instances.push(inst(
                        Mat4::from_scale_rotation_translation(
                            Vec3::new(1.0, 1.0, 0.9),
                            Quat::IDENTITY,
                            Vec3::new(center.x, center.y, -0.45),
                        ),
                        material_for(t.mat, c, r),
                        Vec4::new(ao, ao, ao, 1.0),
                        0.0,
                        0.35,
                    ));
                }
                TileKind::Platform => {
                    scene.instances.push(inst(
                        Mat4::from_scale_rotation_translation(
                            Vec3::new(1.0, 0.13, 0.72),
                            Quat::IDENTITY,
                            Vec3::new(center.x, max.y - 0.065, -0.32),
                        ),
                        textures::GRATE,
                        Vec4::new(0.85, 0.85, 0.85, 1.0),
                        0.0,
                        0.5,
                    ));
                }
                TileKind::Hazard => {
                    scene.instances.push(inst(
                        Mat4::from_scale_rotation_translation(
                            Vec3::new(1.0, 0.1, 0.7),
                            Quat::IDENTITY,
                            Vec3::new(center.x, min.y + 0.05, -0.32),
                        ),
                        textures::HAZARD,
                        Vec4::ONE,
                        0.15,
                        0.4,
                    ));
                    for i in 0..4 {
                        let x = min.x + 0.18 + i as f32 * 0.22;
                        mesh.box_at(
                            Vec3::new(x, min.y + 0.16, -0.1),
                            Vec3::new(0.045, 0.16, 0.045),
                            Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
                            Vec4::new(0.55, 0.5, 0.45, 1.0),
                            0.0,
                            0.9,
                        );
                        mesh.box_at(
                            Vec3::new(x, min.y + 0.3, -0.1),
                            Vec3::new(0.02, 0.05, 0.02),
                            Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
                            Vec4::new(1.0, 0.5, 0.1, 1.0),
                            1.5,
                            0.2,
                        );
                    }
                }
                TileKind::Exit => {
                    scene.instances.push(inst(
                        Mat4::from_scale_rotation_translation(
                            Vec3::new(1.0, 1.0, 0.35),
                            Quat::IDENTITY,
                            Vec3::new(center.x, center.y, -0.2),
                        ),
                        textures::NEON,
                        Vec4::new(0.25, 1.0, 0.5, 1.0),
                        1.6,
                        0.2,
                    ));
                }
                TileKind::Decor => match t.mat {
                    6 => {
                        mesh.cylinder(
                            Mat4::from_translation(Vec3::new(center.x, min.y, 0.32)),
                            0.085,
                            0.5,
                            Vec4::new(0.4, 0.42, 0.44, 1.0),
                            0.0,
                            0.8,
                            10,
                        );
                        mesh.box_at(
                            Vec3::new(center.x, min.y + 0.08, 0.32),
                            Vec3::new(0.11, 0.05, 0.11),
                            Quat::IDENTITY,
                            Vec4::new(0.55, 0.42, 0.1, 1.0),
                            0.0,
                            0.8,
                        );
                    }
                    7 => {
                        scene.instances.push(inst(
                            Mat4::from_scale_rotation_translation(
                                Vec3::new(0.7, 0.16, 0.3),
                                Quat::IDENTITY,
                                Vec3::new(center.x, max.y - 0.2, -0.1),
                            ),
                            textures::NEON,
                            Vec4::new(0.65, 0.9, 1.0, 1.0),
                            1.4,
                            0.2,
                        ));
                    }
                    8 => {
                        scene.instances.push(inst(
                            Mat4::from_scale_rotation_translation(
                                Vec3::new(1.4, 1.4, 0.2),
                                Quat::IDENTITY,
                                Vec3::new(center.x, center.y, -1.4),
                            ),
                            textures::BG_WALL,
                            Vec4::new(1.4, 1.4, 1.5, 1.0),
                            0.0,
                            0.2,
                        ));
                    }
                    _ => {
                        scene.instances.push(inst(
                            Mat4::from_scale_rotation_translation(
                                Vec3::new(1.0, 1.0, 0.5),
                                Quat::IDENTITY,
                                Vec3::new(center.x, center.y, -0.4),
                            ),
                            textures::CONSOLE,
                            Vec4::ONE,
                            0.25,
                            0.5,
                        ));
                    }
                },
                TileKind::Ladder => {
                    let rail = Vec4::new(0.55, 0.5, 0.36, 1.0);
                    for sx in [-0.28f32, 0.28] {
                        mesh.box_at(
                            Vec3::new(center.x + sx, center.y, 0.12),
                            Vec3::new(0.035, 0.5, 0.035),
                            Quat::IDENTITY,
                            rail,
                            0.0,
                            0.8,
                        );
                    }
                    for i in 0..4 {
                        let y = min.y + 0.14 + i as f32 * 0.24;
                        mesh.box_at(
                            Vec3::new(center.x, y, 0.12),
                            Vec3::new(0.28, 0.025, 0.025),
                            Quat::IDENTITY,
                            rail,
                            0.0,
                            0.8,
                        );
                    }
                }
                TileKind::Door => {}
                TileKind::Empty => {}
            }
        }
    }
    // Sliding security doors.
    for d in &world.doors {
        for &(dc, dr) in &d.cells {
            let (min, max) = level.cell_bounds(dc, dr);
            let center = (min + max) * 0.5;
            let glow = if d.open > 0.5 {
                Vec4::new(0.3, 1.0, 0.45, 1.0)
            } else {
                Vec4::new(1.0, 0.45, 0.12, 1.0)
            };
            // Static frame posts and status lamps.
            for x in [min.x + 0.035, max.x - 0.035] {
                scene.instances.push(inst(
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(0.07, 1.0, 0.5),
                        Quat::IDENTITY,
                        Vec3::new(x, center.y, -0.12),
                    ),
                    textures::METAL,
                    Vec4::new(0.9, 0.9, 0.9, 1.0),
                    0.0,
                    0.8,
                ));
                scene.instances.push(inst(
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(0.05, 0.12, 0.4),
                        Quat::IDENTITY,
                        Vec3::new(x, max.y - 0.1, -0.05),
                    ),
                    textures::NEON,
                    glow,
                    1.2,
                    0.2,
                ));
            }
            // Retracting blast panel with a glowing lower lip; fully retracted
            // at the same 0.55 threshold where the tile stops blocking.
            if d.open < 0.55 {
                let lift = (d.open / 0.55) * 0.95;
                scene.instances.push(inst(
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(0.86, 0.98, 0.3),
                        Quat::IDENTITY,
                        Vec3::new(center.x, center.y + lift, -0.2),
                    ),
                    textures::HAZARD,
                    Vec4::new(0.9, 0.9, 0.9, 1.0),
                    0.05,
                    0.6,
                ));
                scene.instances.push(inst(
                    Mat4::from_scale_rotation_translation(
                        Vec3::new(0.86, 0.05, 0.36),
                        Quat::IDENTITY,
                        Vec3::new(center.x, min.y + lift + 0.03, -0.05),
                    ),
                    textures::NEON,
                    glow,
                    1.4,
                    0.2,
                ));
            }
        }
    }
    drop(mesh);
    scene.mesh = mesh_verts;
}

fn push_pickups(scene: &mut Scene, world: &World) {
    let mut mesh = scene.mesh_builder();
    for p in &world.pickups {
        let bob = p.bob.sin() * 0.12;
        let pos = p.pos.extend(0.05) + Vec3::new(0.0, 0.5 + bob, 0.0);
        let rot = Quat::from_rotation_y(p.bob * 1.5);
        let (outer, inner) = match p.kind {
            PickupKind::Health => (
                Vec4::new(0.18, 0.7, 0.25, 1.0),
                Vec4::new(0.3, 1.0, 0.4, 1.0),
            ),
            PickupKind::Ammo => (
                Vec4::new(0.7, 0.5, 0.1, 1.0),
                Vec4::new(1.0, 0.82, 0.25, 1.0),
            ),
        };
        mesh.box_at(pos, Vec3::new(0.2, 0.2, 0.1), rot, outer, 0.35, 0.5);
        match p.kind {
            PickupKind::Health => {
                mesh.box_at(
                    pos + Vec3::new(0.0, 0.0, 0.1),
                    Vec3::new(0.13, 0.045, 0.02),
                    rot,
                    inner,
                    1.5,
                    0.2,
                );
                mesh.box_at(
                    pos + Vec3::new(0.0, 0.0, 0.1),
                    Vec3::new(0.045, 0.13, 0.02),
                    rot,
                    inner,
                    1.5,
                    0.2,
                );
            }
            PickupKind::Ammo => {
                for i in -1..=1 {
                    mesh.box_at(
                        pos + Vec3::new(i as f32 * 0.06, 0.0, 0.1),
                        Vec3::new(0.018, 0.09, 0.02),
                        rot,
                        inner,
                        1.2,
                        0.2,
                    );
                }
            }
        }
    }
}

fn floor_top_y(level: &Level, x: f32, from_y: f32) -> f32 {
    let (c, mut r) = level.world_to_cell(Vec2::new(x, from_y));
    while r < level.h as i32 {
        let kind = level.tile_at(c, r).kind;
        if kind == TileKind::Solid || kind == TileKind::Platform || kind == TileKind::Door {
            let (_, max) = level.cell_bounds(c, r);
            return max.y;
        }
        r += 1;
    }
    from_y - 2.0
}

fn blob_shadow(mesh: &mut crate::gfx::mesh::MeshBuilder, level: &Level, pos: Vec2, width: f32) {
    let fy = floor_top_y(level, pos.x, pos.y);
    // Sits just behind the gameplay plane so the shadow never occludes boots.
    mesh.sphere(
        Vec3::new(pos.x, fy + 0.025, -0.12),
        Vec3::new(width * 0.62, 0.028, 0.06),
        Vec4::new(0.0, 0.0, 0.0, 0.42),
        0.0,
        0.0,
        8,
        4,
    );
}

fn push_entities(scene: &mut Scene, world: &World) {
    // Character and creature meshes.
    {
        let cam = scene.camera;
        // Only build creature meshes/shadows for enemies inside (or near) the
        // view; most of a level's enemies are off screen at any time.
        let half_h = cam.eye.z * (cam.fov_y * 0.5).tan() + 2.0;
        let half_w = half_h * cam.aspect + 2.0;
        let vc = cam.target.truncate();
        let mut mesh = scene.mesh_builder();
        if !world.player.dead {
            blob_shadow(
                &mut mesh,
                &world.level,
                world.player.body.pos,
                world.player.body.size.x,
            );
        }
        for e in &world.enemies {
            let c = e.center();
            if !e.dead && (c.x - vc.x).abs() <= half_w && (c.y - vc.y).abs() <= half_h {
                blob_shadow(&mut mesh, &world.level, e.body.pos, e.body.size.x);
            }
        }
        character::build_player(&mut mesh, &world.player);
        for e in &world.enemies {
            let c = e.center();
            if (c.x - vc.x).abs() <= half_w && (c.y - vc.y).abs() <= half_h {
                character::build_enemy(&mut mesh, e);
            }
        }

        // Projectiles with velocity streaks.
        for p in &world.projectiles {
            let dir = p.vel.normalize_or(Vec2::X);
            let a = (-dir.x).atan2(dir.y);
            let xf = Mat4::from_translation(p.pos.extend(p.z + 0.1))
                * Mat4::from_rotation_z(a)
                * Mat4::from_translation(Vec3::new(0.0, 0.12, 0.0));
            mesh.boxx(
                xf,
                Vec3::new(0.035, 0.16, 0.035),
                Vec4::new(p.color.x, p.color.y, p.color.z, 1.0),
                3.0,
                0.0,
            );
            mesh.sphere(
                p.pos.extend(p.z + 0.12),
                Vec3::splat(0.06),
                Vec4::new(p.color.x, p.color.y, p.color.z, 1.0),
                3.5,
                0.0,
                8,
                6,
            );
        }

        // Particles: soft round puffs/sparks that fade out (instead of lit boxes).
        for pt in &world.particles {
            let t = pt.t();
            let col = Vec4::new(pt.color.x, pt.color.y, pt.color.z, t);
            mesh.sphere(
                Vec3::new(pt.pos.x, pt.pos.y, pt.z),
                Vec3::splat(pt.size * (0.6 + (1.0 - t) * 0.6)),
                col,
                t * 0.35,
                0.05,
                6,
                4,
            );
        }
    }
}

fn push_lights(scene: &mut Scene, world: &World) {
    // Player lamp: a bright patch thrown ahead along the aim, plus a dim
    // fill around the body so the character stays readable. These always win
    // a slot in the 16-light uniform budget.
    let p = &world.player;
    let chest = p.center();
    scene.lights.push(Light {
        pos: Vec3::new(
            chest.x + p.aim_dir.x * 2.6,
            chest.y + p.aim_dir.y * 1.4,
            0.9,
        ),
        radius: 7.5,
        color: Vec3::new(1.0, 0.94, 0.82),
        intensity: 1.45,
    });
    scene.lights.push(Light {
        pos: Vec3::new(chest.x, chest.y + 0.3, 0.7),
        radius: 3.0,
        color: Vec3::new(0.75, 0.82, 1.0),
        intensity: 0.30,
    });

    // Rank the remaining lights by distance to the view center (with a bonus
    // for transient combat flashes and projectile glows) so offscreen lights
    // never evict visible level lighting when the budget is full.
    let vc = scene.camera.target.truncate();
    let mut candidates: Vec<(Light, f32)> = Vec::new();
    let mut add = |light: Light, bonus: f32| {
        let d = (light.pos.truncate() - vc).length() - bonus;
        candidates.push((light, d));
    };
    for f in &world.flashes {
        add(
            Light {
                pos: Vec3::new(f.pos.x, f.pos.y, 0.6),
                radius: f.radius,
                color: f.color,
                intensity: 1.3 * (f.ttl / f.max_ttl).min(1.0),
            },
            8.0,
        );
    }
    for (i, pr) in world.projectiles.iter().enumerate() {
        if i >= 4 {
            break;
        }
        add(
            Light {
                pos: Vec3::new(pr.pos.x, pr.pos.y, 0.4),
                radius: 3.0,
                color: pr.color,
                intensity: 0.45,
            },
            4.0,
        );
    }
    for lp in &world.static_lights {
        add(
            Light {
                pos: Vec3::new(lp.x, lp.y, 0.4),
                radius: 7.0,
                color: Vec3::new(0.55, 0.8, 1.0),
                intensity: 0.95,
            },
            0.0,
        );
    }
    for pk in &world.pickups {
        let color = match pk.kind {
            PickupKind::Health => Vec3::new(0.3, 1.0, 0.4),
            PickupKind::Ammo => Vec3::new(1.0, 0.8, 0.25),
        };
        add(
            Light {
                pos: Vec3::new(pk.pos.x, pk.pos.y + 0.5, 0.5),
                radius: 2.8,
                color,
                intensity: 0.45,
            },
            0.0,
        );
    }
    candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
    let budget = crate::gfx::renderer::MAX_LIGHTS - scene.lights.len();
    scene
        .lights
        .extend(candidates.into_iter().take(budget).map(|(l, _)| l));
}

fn hud_rect(hud: &mut Vec<HudQuad>, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]) {
    hud.push(HudQuad {
        rect: [x, y, w, h],
        color: c,
    });
}

fn push_hud(scene: &mut Scene, world: &World, aspect: f32) {
    let hud = &mut scene.hud;

    // Health readout.
    let hp = (world.player.hp as f32 / world.player.max_hp as f32).clamp(0.0, 1.0);
    hud_rect(hud, 0.024, 0.895, 0.27, 0.045, [0.0, 0.0, 0.0, 0.55]);
    hud_rect(hud, 0.027, 0.9, 0.264, 0.035, [0.10, 0.05, 0.05, 0.9]);
    let hp_col = if hp > 0.5 {
        [0.75, 0.16, 0.12, 1.0]
    } else if hp > 0.25 {
        [0.9, 0.45, 0.1, 1.0]
    } else {
        [1.0, 0.15, 0.12, 1.0]
    };
    hud_rect(hud, 0.027, 0.9, 0.264 * hp, 0.035, hp_col);
    for i in 1..10 {
        hud_rect(
            hud,
            0.027 + 0.264 * (i as f32 / 10.0),
            0.9,
            0.0012,
            0.035,
            [0.0, 0.0, 0.0, 0.5],
        );
    }
    crate::game::font::text(
        hud,
        &format!("{}", world.player.hp),
        0.298,
        0.898,
        0.0072,
        aspect,
        [0.95, 0.88, 0.82, 0.95],
    );

    // Weapon slots.
    for i in 0..super::player::WEAPONS.len() {
        let x = 0.975 - i as f32 * 0.045;
        let active = i == world.player.weapon;
        hud_rect(
            hud,
            x - 0.032,
            0.9,
            0.032,
            0.04,
            if active {
                [0.9, 0.62, 0.15, 1.0]
            } else {
                [0.2, 0.22, 0.25, 0.8]
            },
        );
        hud_rect(
            hud,
            x - 0.028,
            0.904,
            0.024,
            0.032,
            if active {
                [0.25, 0.16, 0.05, 1.0]
            } else {
                [0.1, 0.11, 0.13, 0.8]
            },
        );
    }

    // Current weapon and ammo.
    let weapon = world.player.current_weapon();
    crate::game::font::text(
        hud,
        weapon.name,
        0.755,
        0.928,
        0.0058,
        aspect,
        [0.95, 0.8, 0.42, 0.95],
    );
    let ammo = if weapon.ammo_cost > 0 {
        format!("{}", world.player.ammo[world.player.weapon])
    } else {
        "INF".to_string()
    };
    let aw = crate::game::font::width(&ammo, 0.0058, aspect);
    crate::game::font::text(
        hud,
        &ammo,
        0.97 - aw,
        0.928,
        0.0058,
        aspect,
        [0.95, 0.8, 0.42, 0.95],
    );
    if weapon.ammo_cost > 0 {
        let cap = match world.player.weapon {
            1 => 60.0,
            2 => 120.0,
            3 => 12.0,
            _ => 60.0,
        };
        let frac = (world.player.ammo[world.player.weapon] as f32 / cap).clamp(0.0, 1.0);
        hud_rect(hud, 0.80, 0.955, 0.17, 0.012, [0.0, 0.0, 0.0, 0.6]);
        hud_rect(hud, 0.80, 0.955, 0.17 * frac, 0.012, [0.95, 0.72, 0.2, 1.0]);
    }

    // Dash cooldown.
    let dash = 1.0 - (world.player.dash_cd / 0.9).clamp(0.0, 1.0);
    hud_rect(hud, 0.46, 0.955, 0.08, 0.008, [0.0, 0.0, 0.0, 0.5]);
    hud_rect(
        hud,
        0.46,
        0.955,
        0.08 * dash,
        0.008,
        [0.25, 0.65, 0.95, 1.0],
    );

    // Onboarding hint for the first seconds.
    if world.time < 8.0 {
        let a = ((8.0 - world.time) / 3.0).clamp(0.0, 1.0) * 0.85;
        crate::game::font::text_centered_fit(
            hud,
            "A D MOVE   SPACE JUMP   MOUSE AIM   LMB FIRE",
            0.5,
            0.735,
            0.0042,
            0.94,
            aspect,
            [0.85, 0.9, 1.0, a],
        );
        crate::game::font::text_centered_fit(
            hud,
            "RMB DASH   Q E WEAPON   ESC PAUSE",
            0.5,
            0.762,
            0.0042,
            0.94,
            aspect,
            [0.85, 0.9, 1.0, a],
        );
    }

    // Damage vignette.
    let hit = world
        .hit_flash
        .max(if world.player.hp < 30 && !world.player.dead {
            0.15 + (world.time * 6.0).sin().abs() * 0.12
        } else {
            0.0
        });
    if hit > 0.0 {
        let a = (hit * 0.28).min(0.38);
        let c = [0.8, 0.05, 0.05, a];
        hud_rect(hud, 0.0, 0.0, 1.0, 0.035, c);
        hud_rect(hud, 0.0, 0.965, 1.0, 0.035, c);
        hud_rect(hud, 0.0, 0.0, 0.018, 1.0, c);
        hud_rect(hud, 0.982, 0.0, 0.018, 1.0, c);
    }

    if world.player.dead {
        hud_rect(hud, 0.0, 0.0, 1.0, 1.0, [0.25, 0.0, 0.0, 0.35]);
        crate::game::font::text_centered(
            hud,
            "GAME OVER",
            0.5,
            0.40,
            0.018,
            aspect,
            [0.9, 0.15, 0.1, 0.95],
        );
        let pulse = 0.5 + 0.5 * (world.time * 4.0).sin();
        crate::game::font::text_centered(
            hud,
            "PRESS R TO RESTART",
            0.5,
            0.56,
            0.008,
            aspect,
            [0.95, 0.85, 0.3, pulse],
        );
    }

    if world.exit_reached {
        hud_rect(hud, 0.0, 0.0, 1.0, 1.0, [0.0, 0.2, 0.1, 0.28]);
        let title = if world.campaign_complete {
            "CAMPAIGN COMPLETE"
        } else {
            "MISSION COMPLETE"
        };
        crate::game::font::text_centered(
            hud,
            title,
            0.5,
            0.40,
            0.016,
            aspect,
            [0.3, 1.0, 0.5, 0.95],
        );
        let secs = world.sector_time as u64;
        let (m, sec) = (secs / 60, secs % 60);
        let rating = if secs < 90 && world.kills >= 8 {
            "S"
        } else if secs < 150 {
            "A"
        } else if secs < 240 {
            "B"
        } else {
            "C"
        };
        crate::game::font::text_centered(
            hud,
            &format!(
                "TIME {}:{:02}  KILLS {}  RANK {}",
                m, sec, world.kills, rating
            ),
            0.5,
            0.475,
            0.009,
            aspect,
            [0.85, 0.95, 0.9, 0.95],
        );
        let pulse = 0.5 + 0.5 * (world.time * 3.0).sin();
        let prompt = if world.campaign_complete {
            "PRESS R TO RESTART CAMPAIGN"
        } else {
            "PRESS R FOR NEXT SECTOR"
        };
        crate::game::font::text_centered(
            hud,
            prompt,
            0.5,
            0.59,
            0.008,
            aspect,
            [0.85, 0.95, 0.9, pulse],
        );
    }
}

/// Hit area of a pause-menu row in normalized screen coords (origin
/// top-left): 0 = Resume, 1 = Quit.
pub fn pause_item_rect(i: usize) -> [f32; 4] {
    let y = 0.475 + i as f32 * 0.085;
    // Align the highlight band with the 7-row, px=0.0065 label below.
    [0.425, y - 0.003, 0.15, 0.05]
}

/// Pause menu: Resume (default) or Quit, `sel` is the highlighted row.
pub fn pause_overlay(scene: &mut Scene, aspect: f32, sel: usize) {
    let hud = &mut scene.hud;
    hud.push(HudQuad {
        rect: [0.0, 0.0, 1.0, 1.0],
        color: [0.0, 0.0, 0.0, 0.55],
    });
    hud.push(HudQuad {
        rect: [0.36, 0.315, 0.28, 0.35],
        color: [0.02, 0.025, 0.035, 0.88],
    });
    hud.push(HudQuad {
        rect: [0.36, 0.315, 0.28, 0.0022],
        color: [0.9, 0.35, 0.1, 0.9],
    });
    crate::game::font::text_centered(
        hud,
        "PAUSED",
        0.5,
        0.375,
        0.010,
        aspect,
        [0.95, 0.6, 0.2, 1.0],
    );
    for (i, label) in ["RESUME", "QUIT"].iter().enumerate() {
        let y = 0.475 + i as f32 * 0.085;
        let selected = i == sel;
        if selected {
            hud.push(HudQuad {
                rect: pause_item_rect(i),
                color: [0.9, 0.62, 0.15, 0.22],
            });
        }
        crate::game::font::text_centered(
            hud,
            label,
            0.5,
            y,
            0.0065,
            aspect,
            if selected {
                [1.0, 0.9, 0.5, 1.0]
            } else {
                [0.55, 0.6, 0.65, 0.9]
            },
        );
    }
    crate::game::font::text_centered(
        hud,
        "ESC RESUME   ENTER OR CLICK SELECT",
        0.5,
        0.625,
        0.0045,
        aspect,
        [0.6, 0.66, 0.72, 0.8],
    );
}

/// Debug readout toggled with F1: FPS and frame times (render work with the
/// vsync wait excluded, and the full frame), averaged over the last five
/// frames, top-left.
pub fn fps_overlay(scene: &mut Scene, fps: f32, work_ms: f32, total_ms: f32, aspect: f32) {
    let hud = &mut scene.hud;
    let label = format!("{fps:.0} FPS   RENDER {work_ms:.1} MS   FRAME {total_ms:.1} MS");
    let px = 0.0045;
    let (x, y) = (0.012, 0.022);
    let w = crate::game::font::width(&label, px, aspect);
    hud_rect(
        hud,
        x - 0.005,
        y - 0.005,
        w + 0.010,
        px * 7.0 + 0.010,
        [0.0, 0.0, 0.0, 0.5],
    );
    crate::game::font::text(hud, &label, x, y, px, aspect, [0.55, 1.0, 0.65, 0.95]);
}

pub fn title_overlay(scene: &mut Scene, aspect: f32, t: f32) {
    scene.hud.clear();
    let hud = &mut scene.hud;
    hud.push(HudQuad {
        rect: [0.0, 0.0, 1.0, 1.0],
        color: [0.0, 0.0, 0.0, 0.72],
    });
    hud.push(HudQuad {
        rect: [0.08, 0.42, 0.84, 0.0022],
        color: [0.9, 0.35, 0.1, 0.9],
    });
    let pulse = 0.55 + 0.45 * (t * 3.0).sin();
    crate::game::font::text_centered(
        hud,
        "ABUSE 3D",
        0.5,
        0.19,
        0.021,
        aspect,
        [0.95, 0.55, 0.18, 1.0],
    );
    crate::game::font::text_centered(
        hud,
        "THE UNDERGROUND FACILITY",
        0.5,
        0.35,
        0.0075,
        aspect,
        [0.62, 0.72, 0.82, 0.9],
    );
    crate::game::font::text_centered_fit(
        hud,
        "CLICK OR PRESS ENTER TO DEPLOY",
        0.5,
        0.48,
        0.0085,
        0.94,
        aspect,
        [0.85, 0.95, 1.0, pulse],
    );
    crate::game::font::text_centered_fit(
        hud,
        "A D MOVE   SPACE JUMP   MOUSE AIM   LMB FIRE   RMB DASH",
        0.5,
        0.575,
        0.0048,
        0.94,
        aspect,
        [0.75, 0.8, 0.85, 0.85],
    );
    crate::game::font::text_centered_fit(
        hud,
        "Q E SWITCH WEAPON   R RESTART   ESC PAUSE",
        0.5,
        0.635,
        0.0050,
        0.94,
        aspect,
        [0.75, 0.8, 0.85, 0.85],
    );
    crate::game::font::text_centered_fit(
        hud,
        "GAMEPAD: L-STICK MOVE   R-STICK AIM   RT FIRE   A JUMP   B DASH",
        0.5,
        0.685,
        0.0046,
        0.94,
        aspect,
        [0.55, 0.62, 0.7, 0.8],
    );
    crate::game::font::text_centered_fit(
        hud,
        "F1 FPS   F2 SFX   F3 MUSIC",
        0.5,
        0.735,
        0.0046,
        0.94,
        aspect,
        [0.55, 0.62, 0.7, 0.8],
    );
    crate::game::font::text_centered_fit(
        hud,
        "F6 F7 VOLUME   F8 F9 MOUSE SENSITIVITY",
        0.5,
        0.775,
        0.0046,
        0.94,
        aspect,
        [0.55, 0.62, 0.7, 0.8],
    );
}

pub fn build(world: &World, scene: &mut Scene, screen: Vec2) {
    scene.clear();
    let aspect = screen.x / screen.y.max(1.0);
    scene.camera = world.camera(aspect);
    // Linear clear matching the tone-mapped fog color, so the sRGB surface
    // has no visible sky/fog boundary.
    scene.clear = [0.006, 0.008, 0.011, 1.0];
    scene.fog = Vec4::new(0.015, 0.02, 0.03, 0.002);
    // The original renders the world nearly black and lights it with
    // patches: keep ambient low and let the player's lamp do the work.
    scene.ambient = Vec4::new(0.13, 0.16, 0.22, 0.55);
    scene.ground = Vec4::new(0.03, 0.026, 0.022, 0.0);
    scene.sun_dir = Vec4::new(-0.35, 0.75, 0.55, 0.22);
    scene.sun_color = Vec4::new(1.0, 0.9, 0.75, 1.0);

    push_level(scene, world);
    push_entities(scene, world);
    push_pickups(scene, world);
    push_lights(scene, world);
    push_hud(scene, world, aspect);
}

#[cfg(test)]
mod bench {
    use super::*;
    use crate::game::input::InputState;

    /// Run with: cargo test --release bench_frame -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_frame() {
        let screen = Vec2::new(1280.0, 720.0);
        let mut world = World::new(crate::headless::campaign());
        let mut input = InputState::default();
        input.mouse_ndc = Vec2::new(0.3, 0.1);
        input.right = true;
        input.fire = true;
        let mut scene = Scene::new(16.0 / 9.0);
        // Warm up (also exercises capacity reuse).
        for i in 0..600 {
            input.jump = i % 40 < 10;
            world.update(1.0 / 120.0, &input, screen);
            world.events.clear();
            scene.clear();
            build(&world, &mut scene, screen);
        }
        let frames = 600;
        let t0 = std::time::Instant::now();
        for i in 0..frames {
            input.jump = i % 40 < 10;
            world.update(1.0 / 120.0, &input, screen);
            world.events.clear();
            scene.clear();
            build(&world, &mut scene, screen);
        }
        let per = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        eprintln!(
            "frame: {per:.3} ms  instances={}  mesh_verts={}  lights={}",
            scene.instances.len(),
            scene.mesh.len(),
            scene.lights.len()
        );
        // Mesh vertex memory per frame (48 bytes each).
        eprintln!(
            "mesh upload: {:.2} MB/frame",
            scene.mesh.len() as f64 * 48.0 / 1e6
        );
    }
}
