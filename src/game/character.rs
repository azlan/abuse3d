use glam::{Mat3, Mat4, Quat, Vec3, Vec4};

use super::enemy::{Enemy, EnemyKind};
use super::player::Player;
use crate::gfx::mesh::MeshBuilder;

fn part(mb: &mut MeshBuilder, center: Vec3, half: Vec3, rot: Quat, color: Vec4, spec: f32) {
    mb.boxx(
        Mat4::from_rotation_translation(rot, center),
        half,
        color,
        0.0,
        spec,
    );
}

fn flash_color(c: Vec4, t: f32) -> Vec4 {
    let mix = Vec4::new(1.0, 0.25, 0.2, 1.0);
    c * (1.0 - t) + mix * t
}

#[derive(Clone, Copy)]
struct Pal {
    skin: Vec4,
    skin_dk: Vec4,
    tusk: Vec4,
    hair: Vec4,
    hair_lit: Vec4,
    hair_dk: Vec4,
    vest: Vec4,
    vest_hi: Vec4,
    strap: Vec4,
    metal: Vec4,
    metal_hi: Vec4,
    metal_dk: Vec4,
    trouser: Vec4,
    trouser_dk: Vec4,
    boot: Vec4,
    boot_dk: Vec4,
    gunmetal: Vec4,
    gun_hi: Vec4,
    wood: Vec4,
    amber: Vec4,
    dark: Vec4,
}

/// Palette in linear space, derived from the original protagonist sprites and
/// the HD remaster art: tan skin, wild swept-back dark/tan mane, violet-black
/// chest armour with silver trim and pauldrons, bare arms with steel bracers,
/// brown trousers and dark boots, blue-steel weapons.
fn palette(hurt: f32) -> Pal {
    let f = |r: f32, g: f32, b: f32| flash_color(Vec4::new(r, g, b, 1.0), hurt);
    Pal {
        skin: f(0.60, 0.40, 0.245),
        skin_dk: f(0.30, 0.19, 0.11),
        tusk: f(0.46, 0.36, 0.22),
        hair: f(0.12, 0.075, 0.028),
        hair_lit: f(0.25, 0.165, 0.060),
        hair_dk: f(0.045, 0.028, 0.012),
        vest: f(0.028, 0.026, 0.048),
        vest_hi: f(0.068, 0.060, 0.125),
        strap: f(0.18, 0.135, 0.06),
        metal: f(0.30, 0.33, 0.38),
        metal_hi: f(0.52, 0.55, 0.60),
        metal_dk: f(0.075, 0.085, 0.105),
        trouser: f(0.105, 0.070, 0.032),
        trouser_dk: f(0.048, 0.032, 0.016),
        boot: f(0.095, 0.040, 0.016),
        boot_dk: f(0.026, 0.016, 0.010),
        gunmetal: f(0.030, 0.040, 0.080),
        gun_hi: f(0.13, 0.17, 0.30),
        wood: f(0.12, 0.065, 0.03),
        amber: f(0.95, 0.58, 0.14),
        dark: Vec4::new(0.010, 0.008, 0.008, 1.0),
    }
}

fn ball(mb: &mut MeshBuilder, center: Vec3, radii: Vec3, rot: Quat, color: Vec4, spec: f32) {
    mb.ellipsoid(center, radii, rot, color, 0.0, spec, 14, 10);
}

fn capsule(
    mb: &mut MeshBuilder,
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
    color: Vec4,
    spec: f32,
    segs: usize,
) {
    mb.capsule(a, b, ra, rb, color, 0.0, spec, segs);
}

/// 3D two-bone IK: returns the middle joint position. `bend` selects which
/// side of the root-target line the joint bends toward.
fn ik3(root: Vec3, target: Vec3, l1: f32, l2: f32, bend: Vec3) -> Vec3 {
    let v = target - root;
    let d = v.length().clamp((l1 - l2).abs() + 1e-3, l1 + l2 - 1e-3);
    let dir = v.normalize_or(Vec3::NEG_Y);
    let a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let h = (l1 * l1 - a * a).max(0.0).sqrt();
    let mut bd = bend - dir * bend.dot(dir);
    if bd.length_squared() < 1e-6 {
        bd = dir.cross(Vec3::X);
    }
    let bd = bd.normalize_or(Vec3::X);
    root + dir * a + bd * h
}

// Player rig modelled on the original 1995 protagonist: an alien-hunter type
// with a wild swept-back mane, heavy brow, amber eyes and mandible tusks,
// violet-black armour with large silver pauldrons and belt, bare tan arms with
// steel bracers, brown trousers, steel greaves and dark boots.
pub fn build_player(mb: &mut MeshBuilder, p: &Player) {
    let origin = p.body.pos.extend(0.0);
    let f = p.facing;
    let hurt = if p.hurt_t > 0.0 {
        (p.hurt_t / 0.35).min(1.0) * 0.45
    } else {
        0.0
    };
    let pal = palette(hurt);

    if p.dead {
        build_dead(mb, origin, f, &pal);
        return;
    }

    let climb = p.climbing;
    let cf: f32 = if p.crouching { 0.60 } else { 1.0 };
    let moving = p.body.vel.x.abs() > 0.4 && p.body.on_ground;
    let sw = p.walk_phase * 1.9;
    let bob = if moving {
        (p.walk_phase * 3.8).sin().abs() * 0.035
    } else {
        0.0
    };
    let air = !p.body.on_ground && !climb;
    let mut lean = (p.body.vel.x * 0.016).clamp(-0.16, 0.16);
    if p.dash_t > 0.0 {
        lean += f * 0.14;
    }
    if p.crouching {
        lean += f * 0.08;
    }
    let climb_phase = origin.y * 2.6 + origin.x * 1.9;
    let cs = climb_phase.sin();

    // Body orientation: turned partway toward the camera (3/4 view), or
    // facing away from the camera toward the ladder while climbing. Climbers
    // stand on the near side of the ladder (the rails sit at z ~ 0.12).
    let origin = if climb {
        origin + Vec3::new(0.0, 0.0, 0.34)
    } else {
        origin
    };
    let turn = 0.42f32;
    let ct = turn.cos();
    let (front, right) = if climb {
        (Vec3::new(0.0, 0.0, -1.0), Vec3::new(1.0, 0.0, 0.0))
    } else {
        let (st, ct) = turn.sin_cos();
        let front = Vec3::new(f * ct, 0.0, st);
        (front, front.cross(Vec3::Y))
    };
    let b = Quat::from_mat3(&Mat3::from_cols(front, Vec3::Y, right));
    let q = Quat::from_rotation_z(-lean) * b;
    // Local +Z is the character's right side; `vis` picks the camera side.
    let vis = if climb { 1.0 } else { f };

    // Skeleton anchors.
    let hip_w = origin + Vec3::new(lean * 0.22, 0.86 * cf + bob, 0.0);
    let pelvis = hip_w + q * Vec3::new(0.0, 0.07, 0.0);
    let waist = hip_w + q * Vec3::new(0.0, 0.19 * cf, 0.0);
    let chest = hip_w + q * Vec3::new(0.0, 0.42 * cf, 0.0);
    let neck = chest + q * Vec3::new(0.0, 0.175 * cf, 0.0);
    let head = neck + q * Vec3::new(0.012, 0.10 * cf + 0.025, 0.0);
    let shoulder_up = 0.105 * cf.max(0.85);
    let sh_near = chest + q * Vec3::new(0.005, shoulder_up, 0.232 * vis);
    let sh_far = chest + q * Vec3::new(0.005, shoulder_up, -0.232 * vis);
    let hip_near = hip_w + q * Vec3::new(0.0, 0.0, 0.105 * vis);
    let hip_far = hip_w + q * Vec3::new(0.0, 0.0, -0.105 * vis);

    // --- Torso ---------------------------------------------------------------
    ball(
        mb,
        pelvis,
        Vec3::new(0.14, 0.125, 0.175),
        q,
        pal.trouser,
        0.22,
    );
    // Silver belt, buckle, hip pouch.
    ball(
        mb,
        waist,
        Vec3::new(0.150, 0.038, 0.186),
        q,
        pal.metal,
        0.65,
    );
    part(
        mb,
        waist + q * Vec3::new(0.135, 0.0, 0.02 * vis),
        Vec3::new(0.026, 0.044, 0.05),
        q,
        pal.metal_hi,
        0.7,
    );
    part(
        mb,
        waist + q * Vec3::new(-0.03, -0.025, 0.168 * vis),
        Vec3::new(0.045, 0.055, 0.028),
        q,
        pal.strap,
        0.25,
    );
    // Armour: abdomen, chest, shoulder yoke, collar, silver waist hem.
    ball(
        mb,
        waist + q * Vec3::new(0.0, 0.085 * cf, 0.0),
        Vec3::new(0.125, 0.135 * cf, 0.165),
        q,
        pal.vest,
        0.32,
    );
    ball(
        mb,
        chest,
        Vec3::new(0.155, 0.175 * cf, 0.225),
        q,
        pal.vest,
        0.34,
    );
    let yoke_r = 0.096 * cf.max(0.85);
    capsule(
        mb,
        chest + q * Vec3::new(0.0, 0.095 * cf, -0.15),
        chest + q * Vec3::new(0.0, 0.095 * cf, 0.15),
        yoke_r,
        yoke_r,
        pal.vest,
        0.34,
        14,
    );
    ball(
        mb,
        chest + q * Vec3::new(0.0, 0.168 * cf, 0.0),
        Vec3::new(0.108, 0.036, 0.122),
        q,
        pal.vest_hi,
        0.4,
    );
    ball(
        mb,
        chest + q * Vec3::new(0.0, -0.152 * cf, 0.0),
        Vec3::new(0.152, 0.034, 0.168),
        q,
        pal.metal_dk,
        0.45,
    );
    // Layered violet breastplate with silver trim and rib plate.
    ball(
        mb,
        chest + q * Vec3::new(0.100, 0.005 * cf, 0.0),
        Vec3::new(0.078, 0.145 * cf, 0.165),
        q,
        pal.vest_hi,
        0.42,
    );
    let trim_r = 0.020 * cf.max(0.8);
    capsule(
        mb,
        chest + q * Vec3::new(0.130, 0.108 * cf, -0.125),
        chest + q * Vec3::new(0.130, 0.108 * cf, 0.125),
        trim_r,
        trim_r,
        pal.metal,
        0.7,
        10,
    );
    capsule(
        mb,
        waist + q * Vec3::new(0.098, 0.085 * cf, -0.10),
        waist + q * Vec3::new(0.098, 0.085 * cf, 0.10),
        0.034,
        0.034,
        pal.metal,
        0.65,
        10,
    );
    ball(
        mb,
        chest + q * Vec3::new(0.155, 0.02 * cf, 0.085 * vis),
        Vec3::new(0.022, 0.05, 0.05),
        q,
        pal.metal_hi,
        0.7,
    );

    // --- Neck & head ---------------------------------------------------------
    capsule(
        mb,
        chest + q * Vec3::new(0.0, 0.13 * cf, 0.0),
        head - q * Vec3::new(0.0, 0.055, 0.0),
        0.058,
        0.056,
        pal.skin,
        0.25,
        12,
    );
    if climb {
        // Back of the head: hair and mane only, ears peek out.
        mb.ellipsoid(
            head,
            Vec3::new(0.132, 0.155, 0.130),
            q,
            pal.hair_dk,
            0.0,
            0.2,
            16,
            10,
        );
    } else {
        let hp = |lx: f32, ly: f32, lz: f32| head + q * Vec3::new(lx, ly, lz);
        // Skull, jaw and heavy brow ridge.
        mb.ellipsoid(
            head,
            Vec3::new(0.130, 0.155, 0.128),
            q,
            pal.skin,
            0.0,
            0.2,
            18,
            12,
        );
        ball(
            mb,
            hp(0.045, -0.062, 0.0),
            Vec3::new(0.098, 0.078, 0.098),
            q,
            pal.skin,
            0.2,
        );
        mb.ellipsoid(
            hp(0.075, 0.058, 0.0),
            Vec3::new(0.072, 0.030, 0.122),
            q,
            pal.skin_dk,
            0.0,
            0.22,
            14,
            8,
        );
        // Deep-set, slanted eye sockets with glowing amber eyes.
        for s in [-1.0f32, 1.0] {
            let tilt = Quat::from_rotation_x(-s * 0.45) * q;
            mb.ellipsoid(
                hp(0.096, 0.016, s * 0.064),
                Vec3::new(0.030, 0.026, 0.044),
                tilt,
                pal.dark,
                0.0,
                0.1,
                12,
                7,
            );
            mb.ellipsoid(
                hp(0.114, 0.017, s * 0.068),
                Vec3::new(0.014, 0.015, 0.028),
                tilt,
                pal.amber,
                0.8,
                0.4,
                12,
                7,
            );
        }
        // Mandible tusks flanking the mouth.
        for s in [-1.0f32, 1.0] {
            capsule(
                mb,
                hp(0.082, -0.070, s * 0.044),
                hp(0.132, -0.092, s * 0.054),
                0.017,
                0.007,
                pal.tusk,
                0.4,
                8,
            );
            capsule(
                mb,
                hp(0.056, -0.052, s * 0.086),
                hp(0.098, -0.070, s * 0.106),
                0.016,
                0.007,
                pal.tusk,
                0.4,
                8,
            );
        }
        // Ears.
        for s in [-1.0f32, 1.0] {
            ball(
                mb,
                hp(-0.005, -0.01, s * 0.126),
                Vec3::new(0.028, 0.042, 0.018),
                q,
                pal.skin_dk,
                0.2,
            );
        }
    }
    // Hair cap and the swept-back mane (drawn front and back).
    let hp = |lx: f32, ly: f32, lz: f32| head + q * Vec3::new(lx, ly, lz);
    mb.ellipsoid(
        hp(-0.022, 0.062, 0.0),
        Vec3::new(0.136, 0.118, 0.138),
        q,
        pal.hair,
        0.0,
        0.22,
        18,
        12,
    );
    let strand = |mb: &mut MeshBuilder, a: Vec3, b: Vec3, ra: f32, rb: f32, col: Vec4| {
        capsule(
            mb,
            hp(a.x, a.y, a.z),
            hp(b.x, b.y, b.z),
            ra,
            rb,
            col,
            0.25,
            10,
        );
    };
    let mane = [
        // (start, end, r0, r1, lit)
        (
            Vec3::new(0.070, 0.130, 0.0),
            Vec3::new(-0.110, 0.190, 0.0),
            0.048,
            0.013,
            true,
        ),
        (
            Vec3::new(0.060, 0.140, 0.0),
            Vec3::new(-0.265, 0.090, 0.0),
            0.058,
            0.015,
            true,
        ),
        (
            Vec3::new(0.045, 0.135, 0.062 * vis),
            Vec3::new(-0.235, 0.045, 0.120 * vis),
            0.052,
            0.014,
            false,
        ),
        (
            Vec3::new(0.045, 0.135, -0.062 * vis),
            Vec3::new(-0.235, 0.045, -0.120 * vis),
            0.052,
            0.014,
            false,
        ),
        (
            Vec3::new(0.020, 0.115, 0.095 * vis),
            Vec3::new(-0.195, -0.020, 0.165 * vis),
            0.046,
            0.013,
            true,
        ),
        (
            Vec3::new(0.020, 0.115, -0.095 * vis),
            Vec3::new(-0.195, -0.020, -0.165 * vis),
            0.046,
            0.013,
            false,
        ),
        (
            Vec3::new(-0.030, 0.055, 0.090 * vis),
            Vec3::new(-0.205, -0.105, 0.135 * vis),
            0.044,
            0.013,
            false,
        ),
        (
            Vec3::new(-0.030, 0.055, -0.090 * vis),
            Vec3::new(-0.205, -0.105, -0.135 * vis),
            0.044,
            0.013,
            true,
        ),
        (
            Vec3::new(-0.045, 0.010, 0.0),
            Vec3::new(-0.215, -0.165, 0.0),
            0.046,
            0.014,
            true,
        ),
    ];
    for (a, b, ra, rb, lit) in mane {
        strand(mb, a, b, ra, rb, if lit { pal.hair_lit } else { pal.hair });
    }
    // Leather band across the brow, tying the mane back.
    mb.ellipsoid(
        hp(0.012, 0.072, 0.0),
        Vec3::new(0.150, 0.026, 0.142),
        q,
        pal.strap,
        0.0,
        0.3,
        16,
        6,
    );

    // --- Legs ----------------------------------------------------------------
    let ground_ankle_y = origin.y + 0.13;
    let leg = |mb: &mut MeshBuilder, hip_j: Vec3, ankle: Vec3, pitch: f32, far: bool| {
        let knee = ik3(hip_j, ankle, 0.42, 0.40, q * Vec3::X);
        let cloth = if far { pal.trouser_dk } else { pal.trouser };
        capsule(mb, hip_j, knee, 0.102, 0.088, cloth, 0.24, 14);
        ball(mb, knee, Vec3::splat(0.088), q, cloth, 0.24);
        // Steel knee guard with a dark strap.
        ball(
            mb,
            knee,
            Vec3::new(0.055, 0.094, 0.094),
            q,
            pal.metal_dk,
            0.45,
        );
        ball(
            mb,
            knee + q * Vec3::new(0.058, 0.002, 0.0),
            Vec3::new(0.036, 0.062, 0.060),
            q,
            pal.metal,
            0.7,
        );
        capsule(mb, knee, ankle, 0.084, 0.068, cloth, 0.24, 14);
        if !far {
            // Leather pouch on the near thigh.
            let mid = hip_j.lerp(knee, 0.50);
            ball(
                mb,
                mid + q * Vec3::new(0.0, 0.0, 0.088 * vis),
                Vec3::new(0.05, 0.07, 0.032),
                q,
                pal.strap,
                0.22,
            );
        }
        // Armoured boot top: leather shaft, dark cuff, steel greave ring.
        let shin = (knee - ankle).normalize_or(Vec3::Y);
        let cuff = ankle + shin * 0.17;
        capsule(
            mb,
            ankle + shin * 0.02,
            cuff,
            0.086,
            0.098,
            pal.boot,
            0.32,
            14,
        );
        capsule(
            mb,
            cuff,
            cuff + shin * 0.035,
            0.102,
            0.102,
            pal.metal_dk,
            0.55,
            14,
        );
        capsule(
            mb,
            cuff + shin * 0.04,
            cuff + shin * 0.075,
            0.099,
            0.094,
            pal.metal,
            0.65,
            14,
        );
        // Foot, toe cap and sole.
        let fq = q * Quat::from_rotation_z(pitch);
        mb.ellipsoid(
            ankle + fq * Vec3::new(0.075, -0.052, 0.0),
            Vec3::new(0.128, 0.062, 0.08),
            fq,
            pal.boot,
            0.0,
            0.34,
            14,
            9,
        );
        ball(
            mb,
            ankle + fq * Vec3::new(0.168, -0.056, 0.0),
            Vec3::new(0.055, 0.056, 0.075),
            fq,
            pal.metal_dk,
            0.5,
        );
        part(
            mb,
            ankle + fq * Vec3::new(0.068, -0.112, 0.0),
            Vec3::new(0.138, 0.022, 0.08),
            fq,
            pal.boot_dk,
            0.25,
        );
    };
    let ankle_for = |s: f32| -> (Vec3, f32) {
        let lz = 0.105 * vis * s;
        if climb {
            let ly = -0.42 + 0.09 * cs * s;
            let lx = 0.17 + 0.03 * s;
            (hip_w + q * Vec3::new(lx, ly, lz * 0.9), -0.35)
        } else if air {
            let (lx, ly, pitch) = if s > 0.0 {
                (0.19, -0.36, 0.18)
            } else {
                (-0.15, -0.63, -0.45)
            };
            (hip_w + q * Vec3::new(lx, ly, lz), pitch)
        } else {
            let stride = if moving { sw.sin() * 0.20 } else { 0.0 };
            let lift = if moving {
                (s * sw.cos()).max(0.0) * 0.11
            } else {
                0.0
            };
            let base_x = if p.crouching { 0.06 * s } else { 0.045 * s };
            let lx = base_x + s * stride;
            let fy = ground_ankle_y + lift;
            let p = Vec3::new(hip_w.x + f * lx, fy, hip_w.z + ct * lz);
            (p, -0.30 * (lift / 0.11))
        }
    };
    let (an_near, pitch_near) = ankle_for(1.0);
    let (an_far, pitch_far) = ankle_for(-1.0);
    leg(mb, hip_far, an_far, pitch_far, true);
    leg(mb, hip_near, an_near, pitch_near, false);

    // --- Arms & weapon -------------------------------------------------------
    // Bare deltoids under big layered silver pauldrons.
    ball(mb, sh_near, Vec3::splat(0.082), q, pal.skin, 0.3);
    ball(mb, sh_far, Vec3::splat(0.078), q, pal.skin_dk, 0.28);
    let pauldron = |mb: &mut MeshBuilder, sh: Vec3, side: f32, far: bool| {
        let base = if far { pal.metal_dk } else { pal.metal };
        let hi = if far { pal.metal } else { pal.metal_hi };
        // Flattened dome, dark lower rim band and a raised top plate.
        mb.ellipsoid(
            sh + q * Vec3::new(-0.005, 0.052, side * 0.02),
            Vec3::new(0.118, 0.082, 0.122),
            q,
            base,
            0.0,
            0.7,
            16,
            9,
        );
        mb.ellipsoid(
            sh + q * Vec3::new(0.0, -0.012, side * 0.028),
            Vec3::new(0.122, 0.036, 0.128),
            q,
            pal.metal_dk,
            0.0,
            0.6,
            16,
            7,
        );
        mb.ellipsoid(
            sh + q * Vec3::new(0.015, 0.088, side * 0.035),
            Vec3::new(0.082, 0.038, 0.088),
            q * Quat::from_rotation_z(-0.18 * side),
            hi,
            0.0,
            0.85,
            14,
            7,
        );
    };
    pauldron(mb, sh_far, -vis, true);
    pauldron(mb, sh_near, vis, false);

    let aim = p.aim_dir;
    let aimv = Vec3::new(aim.x, aim.y, 0.0);
    let grip = Vec3::new(
        sh_near.x + aim.x * 0.42,
        sh_near.y + aim.y * 0.42,
        chest.z + 0.055,
    );
    let support_along = match p.weapon {
        1 => 0.30,
        2 => 0.26,
        3 => 0.34,
        _ => 0.20,
    };
    let support = grip + aimv * support_along + Vec3::new(0.0, 0.0, -0.015);

    let (hand_near, hand_far, elbow_near, elbow_far) = if climb {
        let hn = chest + q * Vec3::new(0.24, 0.43 + 0.075 * cs, 0.11 * vis);
        let hf = chest + q * Vec3::new(0.24, 0.43 - 0.075 * cs, -0.11 * vis);
        let en = ik3(
            sh_near,
            hn,
            0.26,
            0.26,
            q * Vec3::new(0.10, -1.0, 0.35 * vis),
        );
        let ef = ik3(
            sh_far,
            hf,
            0.26,
            0.26,
            q * Vec3::new(0.10, -1.0, -0.35 * vis),
        );
        (hn, hf, en, ef)
    } else {
        let en = ik3(
            sh_near,
            grip,
            0.255,
            0.255,
            q * Vec3::new(0.0, -1.0, 0.1 * vis),
        );
        let ef = ik3(
            sh_far,
            support,
            0.255,
            0.255,
            q * Vec3::new(0.0, -1.0, 0.05 * vis),
        );
        (grip, support, en, ef)
    };

    let draw_arm = |mb: &mut MeshBuilder, root: Vec3, elbow: Vec3, hand: Vec3, far: bool| {
        let c = if far { pal.skin_dk } else { pal.skin };
        capsule(mb, root, elbow, 0.082, 0.068, c, 0.3, 14);
        ball(mb, elbow, Vec3::splat(0.068), q, c, 0.3);
        capsule(mb, elbow, hand, 0.066, 0.052, c, 0.3, 14);
        // Steel bracer with a dark strap at the wrist.
        let bracer0 = elbow.lerp(hand, 0.54);
        let bracer1 = elbow.lerp(hand, 0.84);
        capsule(mb, bracer0, bracer1, 0.067, 0.059, pal.metal, 0.65, 12);
        capsule(
            mb,
            bracer1,
            elbow.lerp(hand, 0.92),
            0.060,
            0.054,
            pal.metal_dk,
            0.5,
            12,
        );
        ball(mb, hand, Vec3::new(0.058, 0.058, 0.056), q, c, 0.3);
    };
    draw_arm(mb, sh_far, elbow_far, hand_far, true);
    draw_arm(mb, sh_near, elbow_near, hand_near, false);

    if climb {
        // Rifle slung low across the back, muzzle toward the near shoulder.
        let sq = q * Quat::from_rotation_x(0.42);
        let base = chest + q * Vec3::new(-0.175, -0.16, 0.03);
        part(
            mb,
            base,
            Vec3::new(0.036, 0.25, 0.036),
            sq,
            pal.gunmetal,
            0.5,
        );
        part(
            mb,
            base + sq * Vec3::new(0.0, 0.27, 0.0),
            Vec3::new(0.024, 0.09, 0.026),
            sq,
            pal.gun_hi,
            0.6,
        );
        part(
            mb,
            base + sq * Vec3::new(0.0, -0.29, 0.0),
            Vec3::new(0.042, 0.10, 0.044),
            sq,
            pal.wood,
            0.3,
        );
        part(
            mb,
            base + sq * Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(0.044, 0.045, 0.04),
            sq,
            pal.strap,
            0.3,
        );
        // Dorsal armour plate with a silver spine strip.
        ball(
            mb,
            chest + q * Vec3::new(-0.115, 0.0, 0.0),
            Vec3::new(0.052, 0.145, 0.17),
            q,
            pal.vest_hi,
            0.42,
        );
        capsule(
            mb,
            chest + q * Vec3::new(-0.158, -0.11 * cf, 0.0),
            chest + q * Vec3::new(-0.158, 0.11 * cf, 0.0),
            0.020,
            0.020,
            pal.metal,
            0.65,
            10,
        );
    } else {
        let upg = Vec3::new(-aim.y * f, aim.x * f, 0.0);
        let gun_rot = Quat::from_mat3(&Mat3::from_cols(aimv, upg, Vec3::new(0.0, 0.0, f)));
        let gp = |along: f32, up: f32, side: f32| grip + gun_rot * Vec3::new(along, up, side);
        let gl = |rot: f32| gun_rot * Quat::from_rotation_z(rot);
        if p.weapon == 2 {
            // Plasma rifle: long blue-steel barrel, glowing cyan cell, cooling fins.
            part(
                mb,
                gp(-0.03, -0.05, 0.0),
                Vec3::new(0.05, 0.10, 0.042),
                gl(-0.28),
                pal.wood,
                0.35,
            );
            part(
                mb,
                gp(0.06, 0.05, 0.0),
                Vec3::new(0.17, 0.055, 0.048),
                gun_rot,
                pal.gunmetal,
                0.6,
            );
            part(
                mb,
                gp(0.28, 0.07, 0.0),
                Vec3::new(0.20, 0.040, 0.040),
                gun_rot,
                pal.gun_hi,
                0.65,
            );
            part(
                mb,
                gp(0.48, 0.07, 0.0),
                Vec3::new(0.035, 0.030, 0.030),
                gun_rot,
                pal.metal,
                0.65,
            );
            part(
                mb,
                gp(0.08, 0.085, 0.049 * vis),
                Vec3::new(0.14, 0.022, 0.008),
                gun_rot,
                Vec4::new(0.30, 0.85, 1.05, 1.0),
                0.3,
            );
            for i in 0..3 {
                part(
                    mb,
                    gp(0.30 + i as f32 * 0.09, 0.125, 0.0),
                    Vec3::new(0.014, 0.030, 0.050),
                    gun_rot,
                    pal.metal_dk,
                    0.45,
                );
            }
            part(
                mb,
                gp(0.20, 0.135, 0.0),
                Vec3::new(0.016, 0.016, 0.016),
                gun_rot,
                pal.metal_dk,
                0.4,
            );
        } else if p.weapon == 3 {
            // Grenade launcher: fat tube, drum magazine, wooden stock.
            part(
                mb,
                gp(-0.16, -0.02, 0.0),
                Vec3::new(0.12, 0.055, 0.045),
                gl(0.28),
                pal.wood,
                0.32,
            );
            part(
                mb,
                gp(-0.28, -0.05, 0.0),
                Vec3::new(0.025, 0.075, 0.045),
                gl(0.28),
                pal.metal_dk,
                0.45,
            );
            part(
                mb,
                gp(0.05, 0.04, 0.0),
                Vec3::new(0.17, 0.065, 0.055),
                gun_rot,
                pal.gunmetal,
                0.6,
            );
            part(
                mb,
                gp(0.30, 0.05, 0.0),
                Vec3::new(0.20, 0.062, 0.062),
                gun_rot,
                pal.gun_hi,
                0.6,
            );
            part(
                mb,
                gp(0.47, 0.05, 0.0),
                Vec3::new(0.045, 0.072, 0.072),
                gun_rot,
                pal.metal_dk,
                0.6,
            );
            mb.sphere(
                gp(0.06, -0.09, 0.0),
                Vec3::new(0.085, 0.085, 0.055),
                pal.metal_dk,
                0.0,
                0.6,
                12,
                8,
            );
            part(
                mb,
                gp(0.18, 0.135, 0.0),
                Vec3::new(0.016, 0.016, 0.016),
                gun_rot,
                pal.metal_dk,
                0.4,
            );
            part(
                mb,
                gp(0.30, -0.015, 0.0),
                Vec3::new(0.07, 0.030, 0.045),
                gun_rot,
                pal.wood,
                0.35,
            );
        } else if p.weapon == 0 {
            // Pistol: dark grip, blue-steel frame, slide, barrel, sights.
            part(
                mb,
                gp(-0.035, -0.06, 0.0),
                Vec3::new(0.046, 0.09, 0.04),
                gl(-0.28),
                pal.wood,
                0.35,
            );
            part(
                mb,
                gp(-0.065, -0.01, 0.0),
                Vec3::new(0.03, 0.04, 0.036),
                gl(-0.28),
                pal.metal_dk,
                0.4,
            );
            part(
                mb,
                gp(0.085, 0.05, 0.0),
                Vec3::new(0.15, 0.048, 0.046),
                gun_rot,
                pal.gunmetal,
                0.6,
            );
            part(
                mb,
                gp(0.07, 0.105, 0.0),
                Vec3::new(0.17, 0.034, 0.042),
                gun_rot,
                pal.gun_hi,
                0.7,
            );
            part(
                mb,
                gp(0.255, 0.075, 0.0),
                Vec3::new(0.032, 0.026, 0.032),
                gun_rot,
                pal.metal,
                0.65,
            );
            part(
                mb,
                gp(0.22, 0.15, 0.0),
                Vec3::new(0.014, 0.014, 0.016),
                gun_rot,
                pal.metal_dk,
                0.4,
            );
            part(
                mb,
                gp(-0.055, 0.15, 0.0),
                Vec3::new(0.02, 0.014, 0.034),
                gun_rot,
                pal.metal_dk,
                0.4,
            );
            part(
                mb,
                gp(0.06, -0.015, 0.0),
                Vec3::new(0.045, 0.013, 0.026),
                gun_rot,
                pal.metal_dk,
                0.4,
            );
            // Energy cell strip along the slide.
            part(
                mb,
                gp(0.07, 0.095, 0.046 * vis),
                Vec3::new(0.09, 0.014, 0.008),
                gun_rot,
                Vec4::new(0.25, 0.7, 1.0, 1.0),
                0.3,
            );
        } else {
            // Shotgun: blue-steel twin tubes, dark stock and pump, receiver.
            part(
                mb,
                gp(0.07, 0.055, 0.0),
                Vec3::new(0.16, 0.058, 0.05),
                gun_rot,
                pal.gunmetal,
                0.6,
            );
            part(
                mb,
                gp(-0.10, 0.03, 0.0),
                Vec3::new(0.10, 0.052, 0.044),
                gl(0.28),
                pal.gunmetal,
                0.5,
            );
            part(
                mb,
                gp(-0.225, -0.015, 0.0),
                Vec3::new(0.11, 0.048, 0.04),
                gl(0.28),
                pal.wood,
                0.32,
            );
            part(
                mb,
                gp(-0.335, -0.045, 0.0),
                Vec3::new(0.022, 0.072, 0.044),
                gl(0.28),
                pal.metal_dk,
                0.45,
            );
            part(
                mb,
                gp(0.36, 0.088, 0.0),
                Vec3::new(0.285, 0.03, 0.038),
                gun_rot,
                pal.gunmetal,
                0.62,
            );
            part(
                mb,
                gp(0.35, 0.122, 0.0),
                Vec3::new(0.25, 0.012, 0.022),
                gun_rot,
                pal.gun_hi,
                0.65,
            );
            part(
                mb,
                gp(0.34, 0.035, 0.0),
                Vec3::new(0.24, 0.026, 0.032),
                gun_rot,
                pal.gun_hi,
                0.6,
            );
            part(
                mb,
                gp(0.31, 0.018, 0.0),
                Vec3::new(0.085, 0.05, 0.052),
                gun_rot,
                pal.metal_dk,
                0.5,
            );
            part(
                mb,
                gp(0.62, 0.128, 0.0),
                Vec3::new(0.013, 0.016, 0.014),
                gun_rot,
                Vec4::new(0.95, 0.72, 0.28, 1.0),
                0.8,
            );
            part(
                mb,
                gp(0.10, 0.085, 0.050 * vis),
                Vec3::new(0.10, 0.014, 0.008),
                gun_rot,
                Vec4::new(0.25, 0.7, 1.0, 1.0),
                0.3,
            );
        }
        if p.muzzle > 0.0 {
            let (ml, mu) = match p.weapon {
                1 => (0.68, 0.088),
                2 => (0.55, 0.07),
                3 => (0.53, 0.05),
                _ => (0.31, 0.075),
            };
            let m = gp(ml, mu, 0.0);
            let r = if p.weapon == 0 { 0.10 } else { 0.14 };
            mb.sphere(
                m,
                Vec3::splat(r),
                Vec4::new(1.0, 0.85, 0.45, 1.0),
                2.5,
                0.0,
                8,
                6,
            );
            part(
                mb,
                m + gun_rot * Vec3::new(0.08, 0.0, 0.0),
                Vec3::new(0.14, 0.016, 0.016),
                gun_rot,
                Vec4::new(1.0, 0.7, 0.3, 1.0),
                0.0,
            );
        }
    }
}

fn build_dead(mb: &mut MeshBuilder, origin: Vec3, f: f32, pal: &Pal) {
    let q = Quat::IDENTITY;
    let pelvis = origin + Vec3::new(f * 0.38, 0.14, 0.0);
    let waist = origin + Vec3::new(f * 0.57, 0.165, 0.01);
    let chest = origin + Vec3::new(f * 0.76, 0.185, 0.02);
    let head = origin + Vec3::new(f * 1.10, 0.17, 0.05);

    // Torso on its back: dark armour, violet breastplate, silver belt.
    ball(
        mb,
        pelvis,
        Vec3::new(0.16, 0.12, 0.15),
        q,
        pal.trouser,
        0.22,
    );
    ball(mb, waist, Vec3::new(0.055, 0.15, 0.165), q, pal.metal, 0.6);
    ball(
        mb,
        origin + Vec3::new(f * 0.66, 0.155, 0.015),
        Vec3::new(0.13, 0.135, 0.16),
        q,
        pal.vest,
        0.3,
    );
    mb.ellipsoid(
        chest,
        Vec3::new(0.21, 0.16, 0.18),
        Quat::from_rotation_z(f * 0.1),
        pal.vest,
        0.0,
        0.34,
        16,
        10,
    );
    ball(
        mb,
        chest + Vec3::new(0.0, 0.055, 0.12),
        Vec3::new(0.15, 0.095, 0.085),
        q,
        pal.vest_hi,
        0.42,
    );
    // Head on the ground: face up, eyes closed, mane fanned out behind.
    ball(mb, head, Vec3::new(0.155, 0.13, 0.13), q, pal.skin, 0.22);
    ball(
        mb,
        head + Vec3::new(-f * 0.10, 0.025, -0.01),
        Vec3::new(0.115, 0.125, 0.132),
        q,
        pal.hair,
        0.22,
    );
    let hp = |dx: f32, dy: f32, dz: f32| head + Vec3::new(dx, dy, dz);
    for (i, off) in [0.0f32, 0.09, -0.09, 0.17].iter().enumerate() {
        let col = if i % 2 == 0 { pal.hair_lit } else { pal.hair };
        capsule(
            mb,
            hp(-f * (0.10 - off * 0.25), 0.03 + off * 0.25, -0.02 + off),
            hp(-f * (0.36 - off * 0.3), 0.025, 0.02 + off * 1.4),
            0.045,
            0.014,
            col,
            0.25,
            8,
        );
    }
    part(
        mb,
        hp(f * 0.02, 0.045, 0.118),
        Vec3::new(0.036, 0.008, 0.012),
        q,
        pal.hair_dk,
        0.2,
    );
    part(
        mb,
        hp(f * 0.085, 0.04, 0.105),
        Vec3::new(0.026, 0.008, 0.012),
        q,
        pal.hair_dk,
        0.2,
    );
    ball(
        mb,
        hp(f * 0.075, -0.03, 0.105),
        Vec3::new(0.03, 0.028, 0.026),
        q,
        pal.skin_dk,
        0.25,
    );
    for s in [-1.0f32, 1.0] {
        capsule(
            mb,
            hp(f * 0.09, -0.045, s * 0.045),
            hp(f * 0.15, -0.035, s * 0.055),
            0.016,
            0.007,
            pal.tusk,
            0.4,
            8,
        );
    }
    capsule(
        mb,
        chest + Vec3::new(f * 0.12, 0.03, 0.02),
        head - Vec3::new(f * 0.10, 0.0, 0.02),
        0.062,
        0.058,
        pal.skin,
        0.25,
        12,
    );
    // Legs: one stretched out, one knee raised.
    let leg = |mb: &mut MeshBuilder, hip: Vec3, knee: Vec3, ankle: Vec3, far: bool| {
        let cloth = if far { pal.trouser_dk } else { pal.trouser };
        capsule(mb, hip, knee, 0.10, 0.086, cloth, 0.24, 14);
        ball(mb, knee, Vec3::splat(0.086), q, cloth, 0.24);
        capsule(mb, knee, ankle, 0.082, 0.066, cloth, 0.24, 14);
        let shin = (knee - ankle).normalize_or(Vec3::Y);
        capsule(
            mb,
            ankle,
            ankle + shin * 0.17,
            0.086,
            0.096,
            pal.boot,
            0.3,
            12,
        );
        capsule(
            mb,
            ankle + shin * 0.17,
            ankle + shin * 0.21,
            0.10,
            0.10,
            pal.metal_dk,
            0.5,
            12,
        );
        ball(
            mb,
            ankle + Vec3::new(-f * 0.02, 0.03, 0.02),
            Vec3::new(0.075, 0.10, 0.075),
            q,
            pal.boot,
            0.3,
        );
        ball(
            mb,
            ankle + Vec3::new(-f * 0.09, 0.06, 0.03),
            Vec3::new(0.065, 0.065, 0.07),
            q,
            pal.metal_dk,
            0.5,
        );
    };
    leg(
        mb,
        pelvis + Vec3::new(-f * 0.05, -0.01, 0.07),
        origin + Vec3::new(f * 0.06, 0.10, 0.10),
        origin + Vec3::new(-f * 0.24, 0.08, 0.12),
        false,
    );
    leg(
        mb,
        pelvis + Vec3::new(-f * 0.05, 0.0, -0.07),
        origin + Vec3::new(f * 0.10, 0.28, -0.10),
        origin + Vec3::new(-f * 0.12, 0.09, -0.16),
        true,
    );
    // Arms flung out.
    let arm = |mb: &mut MeshBuilder, root: Vec3, elbow: Vec3, hand: Vec3, far: bool| {
        let c = if far { pal.skin_dk } else { pal.skin };
        capsule(mb, root, elbow, 0.08, 0.066, c, 0.3, 12);
        ball(mb, elbow, Vec3::splat(0.066), q, c, 0.3);
        capsule(mb, elbow, hand, 0.064, 0.05, c, 0.3, 12);
        ball(mb, hand, Vec3::splat(0.056), q, c, 0.3);
    };
    arm(
        mb,
        chest + Vec3::new(-f * 0.02, 0.05, 0.16),
        chest + Vec3::new(-f * 0.20, -0.08, 0.26),
        chest + Vec3::new(-f * 0.42, -0.08, 0.32),
        false,
    );
    arm(
        mb,
        chest + Vec3::new(-f * 0.02, 0.04, -0.13),
        chest + Vec3::new(f * 0.22, -0.06, -0.22),
        chest + Vec3::new(f * 0.42, -0.06, -0.24),
        true,
    );
    // Pauldrons resting on the shoulders.
    ball(
        mb,
        chest + Vec3::new(0.0, 0.075, 0.17),
        Vec3::new(0.125, 0.095, 0.10),
        q,
        pal.metal,
        0.7,
    );
    ball(
        mb,
        chest + Vec3::new(0.0, 0.065, -0.14),
        Vec3::new(0.12, 0.09, 0.095),
        q,
        pal.metal_dk,
        0.6,
    );
    ball(
        mb,
        chest + Vec3::new(0.0, 0.13, 0.18),
        Vec3::new(0.08, 0.04, 0.065),
        q,
        pal.metal_hi,
        0.85,
    );
    // Dropped pistol on the floor.
    let drop = origin + Vec3::new(f * 0.22, 0.045, 0.36);
    let drot = Quat::from_rotation_z(f * 0.45) * Quat::from_rotation_x(1.45);
    part(
        mb,
        drop,
        Vec3::new(0.17, 0.045, 0.045),
        drot,
        pal.gunmetal,
        0.55,
    );
    part(
        mb,
        drop + drot * Vec3::new(-0.12, -0.06, 0.0),
        Vec3::new(0.045, 0.08, 0.04),
        drot * Quat::from_rotation_z(-0.3),
        pal.wood,
        0.35,
    );
}

pub fn build_enemy(mb: &mut MeshBuilder, e: &Enemy) {
    match e.kind {
        EnemyKind::Walker | EnemyKind::Brute | EnemyKind::Boss => build_walker(mb, e),
        EnemyKind::Flyer => build_flyer(mb, e),
        EnemyKind::Turret => build_turret(mb, e),
    }
}

struct EP {
    flesh: Vec4,
    flesh2: Vec4,
    shell: Vec4,
    leg_col: Vec4,
    eye: Vec4,
    tusk: Vec4,
    metal: Vec4,
    metal_dk: Vec4,
}

fn enemy_pal(hurt: f32) -> EP {
    let f = |r: f32, g: f32, b: f32| flash_color(Vec4::new(r, g, b, 1.0), hurt);
    EP {
        flesh: f(0.20, 0.07, 0.26),
        flesh2: f(0.11, 0.04, 0.16),
        shell: f(0.045, 0.018, 0.075),
        leg_col: f(0.07, 0.03, 0.10),
        eye: Vec4::new(0.75, 1.0, 0.22, 1.0),
        tusk: f(0.40, 0.32, 0.20),
        metal: f(0.28, 0.31, 0.36),
        metal_dk: f(0.07, 0.08, 0.10),
    }
}

fn build_flyer(mb: &mut MeshBuilder, e: &Enemy) {
    let f = e.facing;
    let hurt = if e.hurt_t > 0.0 {
        (e.hurt_t / 0.16).min(1.0) * 0.9
    } else {
        0.0
    };
    let pal = enemy_pal(hurt);
    let bob = Vec3::new(0.0, (e.walk * 3.0).sin() * 0.06, 0.0);
    let drop = if e.dead {
        (e.death_t * 1.5).min(0.3)
    } else {
        0.0
    };
    let center = e.body.center().extend(0.0) + bob - Vec3::new(0.0, drop, 0.0);
    let q = Quat::IDENTITY;

    ball(mb, center, Vec3::new(0.30, 0.27, 0.27), q, pal.flesh, 0.4);
    ball(
        mb,
        center + Vec3::new(0.0, 0.14, 0.0),
        Vec3::new(0.26, 0.15, 0.23),
        q,
        pal.shell,
        0.45,
    );
    // Side fins, flapping.
    let flap = (e.walk * 9.0).sin() * 0.5;
    for s in [-1.0f32, 1.0] {
        let fr = Quat::from_rotation_z(s * flap) * Quat::from_rotation_y(s * 0.5);
        mb.ellipsoid(
            center + Vec3::new(-f * 0.06, 0.06, s * 0.30),
            Vec3::new(0.10, 0.035, 0.20),
            fr,
            pal.shell,
            0.0,
            0.4,
            12,
            7,
        );
    }
    // One big eye.
    let eye = center + Vec3::new(f * 0.14, 0.02, 0.19);
    mb.sphere(
        eye,
        Vec3::splat(0.125),
        Vec4::new(0.80, 0.80, 0.68, 1.0),
        0.3,
        0.7,
        14,
        9,
    );
    let glow = 1.4 + e.attack_anim * 6.0;
    mb.sphere(
        eye + Vec3::new(f * 0.03, 0.0, 0.085),
        Vec3::splat(0.058),
        pal.eye,
        glow,
        0.2,
        10,
        6,
    );
    // Crown spikes and dangling tentacles.
    for i in 0..3 {
        let a = i as f32 - 1.0;
        capsule(
            mb,
            center + Vec3::new(-f * 0.08, 0.16, a * 0.10),
            center + Vec3::new(-f * 0.20, 0.34, a * 0.15),
            0.032,
            0.010,
            pal.shell,
            0.4,
            8,
        );
    }
    for i in 0..4 {
        let t = e.walk * 2.5 + i as f32 * 1.7;
        let hip = center + Vec3::new((i as f32 - 1.5) * 0.11, -0.16, 0.0);
        let knee = hip + Vec3::new(t.sin() * 0.10, -0.16, 0.0);
        let tip = knee + Vec3::new(t.sin() * 0.16 - f * 0.04, -0.16, 0.0);
        capsule(mb, hip, knee, 0.040, 0.030, pal.flesh, 0.35, 8);
        capsule(mb, knee, tip, 0.028, 0.012, pal.flesh2, 0.35, 8);
    }
}

fn build_turret(mb: &mut MeshBuilder, e: &Enemy) {
    let f = e.facing;
    let hurt = if e.hurt_t > 0.0 {
        (e.hurt_t / 0.16).min(1.0) * 0.9
    } else {
        0.0
    };
    let pal = enemy_pal(hurt);
    let q = Quat::IDENTITY;
    let feet = e.body.pos.extend(0.0);
    let collapse = if e.dead {
        (e.death_t * 2.0).min(1.0)
    } else {
        0.0
    };
    let head_y = 0.62 * (1.0 - collapse * 0.45);
    let head = feet + Vec3::new(0.0, head_y, 0.0);
    let aimv = Vec3::new(e.aim.x, e.aim.y, 0.0);

    // Tripod legs splayed on the floor.
    for (lx, lz) in [(0.34f32, 0.18f32), (-0.34, 0.18), (0.0, -0.30)] {
        let hip = feet + Vec3::new(lx * 0.5, head_y * 0.55, lz * 0.5);
        let foot = feet + Vec3::new(lx, 0.03, lz);
        capsule(mb, hip, foot, 0.055, 0.04, pal.metal_dk, 0.6, 10);
        ball(mb, foot, Vec3::splat(0.055), q, pal.metal_dk, 0.6);
    }
    // Pedestal and rotating head shell.
    capsule(
        mb,
        feet + Vec3::new(0.0, 0.18, 0.0),
        head - Vec3::new(0.0, 0.10, 0.0),
        0.16,
        0.20,
        pal.metal_dk,
        0.6,
        12,
    );
    mb.ellipsoid(
        head,
        Vec3::new(0.30, 0.26, 0.28),
        q,
        pal.metal,
        0.0,
        0.7,
        16,
        10,
    );
    ball(
        mb,
        head + Vec3::new(0.0, 0.16, 0.0),
        Vec3::new(0.20, 0.10, 0.19),
        q,
        pal.metal_dk,
        0.6,
    );
    // Barrel along the aim, with a muzzle ring at the tip.
    let base = head + aimv * 0.10 + Vec3::new(0.0, 0.03, 0.10);
    let tip = head + aimv * 0.62 + Vec3::new(0.0, 0.03, 0.10);
    capsule(mb, base, tip, 0.055, 0.045, pal.metal_dk, 0.7, 10);
    ball(mb, tip, Vec3::splat(0.062), q, pal.metal, 0.75);
    // Sensor eye: amber while charging, blazing during the burst.
    let charge = e.attack_anim.clamp(0.0, 1.0);
    let eye_pos = head + aimv * 0.20 + Vec3::new(0.0, 0.10, 0.20);
    let eye_col = if e.burst_left > 0 {
        Vec4::new(1.0, 0.25, 0.12, 1.0)
    } else {
        pal.eye
    };
    mb.sphere(
        eye_pos,
        Vec3::splat(0.055 + charge * 0.02),
        eye_col,
        0.7 + charge * 3.0 + e.burst_left as f32,
        0.3,
        10,
        7,
    );
    // Antenna with a blinking tip.
    let top = head + Vec3::new(-f * 0.10, 0.42, -0.06);
    capsule(
        mb,
        head + Vec3::new(-f * 0.10, 0.20, -0.06),
        top,
        0.014,
        0.008,
        pal.metal_dk,
        0.6,
        6,
    );
    let blink = if (e.walk * 3.0).sin() > 0.2 { 1.6 } else { 0.2 };
    mb.sphere(top, Vec3::splat(0.028), pal.eye, blink, 0.2, 8, 5);
}

fn build_walker(mb: &mut MeshBuilder, e: &Enemy) {
    let feet = e.body.pos.extend(0.0);
    let f = e.facing;
    let hurt = if e.hurt_t > 0.0 {
        (e.hurt_t / 0.16).min(1.0) * 0.9
    } else {
        0.0
    };
    let pal = enemy_pal(hurt);
    let q = Quat::IDENTITY;
    let collapse = if e.dead {
        (e.death_t * 2.5).min(1.0)
    } else {
        0.0
    };
    // Scale with the body size (Walker 0.82 wide, Brute 1.15, Boss 1.7).
    let s = (e.body.size.x / 0.82).max(0.7);
    let body_y = 0.72 * s * (1.0 - collapse * 0.5);
    let body = feet + Vec3::new(0.0, body_y, 0.0);
    let gait = (e.walk * 6.0).sin() * (1.0 - collapse);

    // Four capsule legs with a diagonal gait.
    for (i, (sx, sz)) in [
        (-0.20f32, -0.12f32),
        (0.20, -0.12),
        (-0.20, 0.12),
        (0.20, 0.12),
    ]
    .iter()
    .enumerate()
    {
        let phase = if i % 2 == 0 { gait } else { -gait };
        let hip = body + Vec3::new(*sx * s * f, -0.14 * s, *sz * s);
        let knee = hip + Vec3::new(phase * 0.16 * s + f * 0.05 * s, -0.30 * s, 0.0);
        let drop = body_y - 0.44 * s;
        let foot = Vec3::new(
            knee.x - phase * 0.10 * s + f * 0.06 * s,
            feet.y + (drop * 0.55).max(0.02) + (1.0 - collapse) * 0.0,
            hip.z,
        );
        let foot = if e.dead {
            Vec3::new(
                foot.x + f * sx * 0.10 * s,
                feet.y + 0.05,
                foot.z + sz * 0.10 * s,
            )
        } else {
            foot
        };
        capsule(mb, hip, knee, 0.078 * s, 0.060 * s, pal.leg_col, 0.35, 10);
        ball(mb, knee, Vec3::splat(0.062 * s), q, pal.leg_col, 0.35);
        capsule(mb, knee, foot, 0.056 * s, 0.040 * s, pal.flesh2, 0.35, 10);
        ball(mb, foot, Vec3::splat(0.048 * s), q, pal.shell, 0.4);
    }

    // Segmented body.
    ball(mb, body, Vec3::new(0.38, 0.29, 0.27) * s, q, pal.flesh, 0.4);
    for i in 0..3 {
        let off = -f * (0.05 + i as f32 * 0.13) * s;
        ball(
            mb,
            body + Vec3::new(off, (0.16 - i as f32 * 0.02) * s, 0.0),
            Vec3::new(0.16, 0.10, 0.20) * s * (1.0 - i as f32 * 0.12),
            q,
            pal.shell,
            0.5,
        );
    }

    // Head with snout, glowing pores, tusks and (for the big kinds) horns.
    let head = body
        + Vec3::new(
            f * (0.32 - collapse * 0.10) * s,
            (0.10 - collapse * 0.16) * s,
            0.03,
        );
    ball(
        mb,
        head,
        Vec3::new(0.20, 0.17, 0.17) * s,
        q,
        pal.flesh2,
        0.4,
    );
    ball(
        mb,
        head + Vec3::new(f * 0.18 * s, -0.05 * s, 0.0),
        Vec3::new(0.13, 0.09, 0.11) * s,
        q,
        pal.flesh,
        0.4,
    );
    let glow = 0.45 + e.attack_anim * 2.2;
    for sz in [-1.0f32, 1.0] {
        mb.sphere(
            head + Vec3::new(f * 0.13 * s, 0.05 * s, sz * 0.12 * s),
            Vec3::splat(0.045 * s),
            pal.eye,
            glow,
            0.2,
            8,
            6,
        );
        // Mandibles.
        capsule(
            mb,
            head + Vec3::new(f * 0.16 * s, -0.08 * s, sz * 0.08 * s),
            head + Vec3::new(f * 0.32 * s, -0.13 * s, sz * 0.13 * s),
            0.028 * s,
            0.010 * s,
            pal.tusk,
            0.4,
            8,
        );
    }
    if s > 1.15 {
        // Back-swept horns (Brute and Boss).
        capsule(
            mb,
            head + Vec3::new(f * 0.05 * s, 0.14 * s, 0.10 * s),
            head + Vec3::new(-f * 0.30 * s, 0.30 * s, 0.16 * s),
            0.035 * s,
            0.010 * s,
            pal.tusk,
            0.5,
            8,
        );
        capsule(
            mb,
            head + Vec3::new(f * 0.05 * s, 0.14 * s, -0.10 * s),
            head + Vec3::new(-f * 0.30 * s, 0.30 * s, -0.16 * s),
            0.035 * s,
            0.010 * s,
            pal.tusk,
            0.5,
            8,
        );
        // Shoulder armour plates.
        for sz in [-1.0f32, 1.0] {
            ball(
                mb,
                body + Vec3::new(f * 0.08 * s, 0.16 * s, sz * 0.24 * s),
                Vec3::new(0.16, 0.10, 0.10) * s,
                q,
                pal.metal_dk,
                0.65,
            );
        }
    }
    if e.kind == EnemyKind::Boss {
        // Glowing chest core; burns redder as the boss enrages.
        let core_col = if e.enraged() {
            Vec4::new(1.0, 0.35, 0.12, 1.0)
        } else {
            pal.eye
        };
        mb.sphere(
            body + Vec3::new(f * 0.30 * s, -0.02 * s, 0.17 * s),
            Vec3::splat(0.075 * s),
            core_col,
            0.7 + e.attack_anim * 2.0,
            0.2,
            10,
            7,
        );
    }

    // Glowing dorsal sacs along the spine.
    for i in 0..3 {
        let bx = -f * (0.08 + i as f32 * 0.14) * s;
        let base = body + Vec3::new(bx, 0.22 * s, 0.0);
        let tip = base + Vec3::new(-f * 0.07 * s, (0.20 - i as f32 * 0.03) * s, 0.0);
        capsule(mb, base, tip, 0.035 * s, 0.018 * s, pal.shell, 0.45, 8);
        mb.sphere(
            tip,
            Vec3::splat(0.035 * s),
            pal.eye,
            0.35 + e.attack_anim * 2.0,
            0.2,
            8,
            5,
        );
    }

    // Tail with a spade tip.
    let tail_base = body + Vec3::new(-f * 0.34 * s, -0.02 * s, 0.0);
    let tail_mid = tail_base + Vec3::new(-f * 0.20 * s, (0.06 - collapse * 0.10) * s, 0.0);
    let tail_tip = tail_mid + Vec3::new(-f * 0.20 * s, (-0.08 - collapse * 0.08) * s, 0.0);
    capsule(
        mb,
        tail_base,
        tail_mid,
        0.048 * s,
        0.034 * s,
        pal.flesh2,
        0.4,
        10,
    );
    capsule(
        mb,
        tail_mid,
        tail_tip,
        0.032 * s,
        0.016 * s,
        pal.flesh,
        0.4,
        10,
    );
    ball(
        mb,
        tail_tip,
        Vec3::new(0.07, 0.05, 0.03) * s,
        Quat::from_rotation_z(f * 0.5),
        pal.shell,
        0.45,
    );
}
