use glam::{Mat4, Vec3, Vec4};

use super::scene::DynVertex;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CubeVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub uv: [f32; 2],
}

impl CubeVertex {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 12,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 24,
                shader_location: 2,
            },
        ],
    };
}

impl DynVertex {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 12,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 24,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 40,
                shader_location: 3,
            },
        ],
    };
}

/// Unit cube, one quad per face, CCW when seen from outside.
pub fn cube_mesh() -> (Vec<CubeVertex>, Vec<u16>) {
    // Each face: normal, then 4 corners ordered CCW seen from outside.
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        // +Z
        (
            [0.0, 0.0, 1.0],
            [
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0],
                [-1.0, 1.0, 1.0],
            ],
        ),
        // -Z
        (
            [0.0, 0.0, -1.0],
            [
                [1.0, -1.0, -1.0],
                [-1.0, -1.0, -1.0],
                [-1.0, 1.0, -1.0],
                [1.0, 1.0, -1.0],
            ],
        ),
        // +X
        (
            [1.0, 0.0, 0.0],
            [
                [1.0, -1.0, 1.0],
                [1.0, -1.0, -1.0],
                [1.0, 1.0, -1.0],
                [1.0, 1.0, 1.0],
            ],
        ),
        // -X
        (
            [-1.0, 0.0, 0.0],
            [
                [-1.0, -1.0, -1.0],
                [-1.0, -1.0, 1.0],
                [-1.0, 1.0, 1.0],
                [-1.0, 1.0, -1.0],
            ],
        ),
        // +Y
        (
            [0.0, 1.0, 0.0],
            [
                [-1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, -1.0],
                [-1.0, 1.0, -1.0],
            ],
        ),
        // -Y
        (
            [0.0, -1.0, 0.0],
            [
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, -1.0, 1.0],
                [-1.0, -1.0, 1.0],
            ],
        ),
    ];

    let uvs = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut verts = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (normal, corners) in faces {
        let base = verts.len() as u16;
        for (c, uv) in corners.iter().zip(uvs) {
            verts.push(CubeVertex {
                pos: [c[0] * 0.5, c[1] * 0.5, c[2] * 0.5],
                nrm: normal,
                uv,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, indices)
}

pub struct MeshBuilder<'a> {
    verts: &'a mut Vec<DynVertex>,
}

impl<'a> MeshBuilder<'a> {
    pub fn new(verts: &'a mut Vec<DynVertex>) -> Self {
        Self { verts }
    }

    fn push(&mut self, pos: Vec3, nrm: Vec3, color: Vec4, emissive: f32, spec: f32) {
        self.verts.push(DynVertex {
            pos: pos.to_array(),
            nrm: nrm.normalize_or_zero().to_array(),
            color: color.to_array(),
            params: [emissive, spec],
            _pad: [0.0; 2],
        });
    }

    fn triangle(
        &mut self,
        a: (Vec3, Vec3),
        b: (Vec3, Vec3),
        c: (Vec3, Vec3),
        color: Vec4,
        em: f32,
        sp: f32,
    ) {
        self.push(a.0, a.1, color, em, sp);
        self.push(b.0, b.1, color, em, sp);
        self.push(c.0, c.1, color, em, sp);
    }

    /// Axis-aligned-ish box given a transform and half extents.
    pub fn boxx(&mut self, xf: Mat4, half: Vec3, color: Vec4, emissive: f32, spec: f32) {
        static CUBE: std::sync::OnceLock<(Vec<CubeVertex>, Vec<u16>)> = std::sync::OnceLock::new();
        let (cv, ci) = CUBE.get_or_init(cube_mesh);
        for tri in ci.chunks(3) {
            let p = |i: u16| {
                let v = cv[i as usize];
                let lp = Vec3::from(v.pos) * 2.0 * half;
                (
                    xf.transform_point3(lp),
                    xf.transform_vector3(Vec3::from(v.nrm)),
                )
            };
            self.triangle(p(tri[0]), p(tri[1]), p(tri[2]), color, emissive, spec);
        }
    }

    /// Convenience: box centered at `center` with half extents, rotated by `rot`.
    pub fn box_at(
        &mut self,
        center: Vec3,
        half: Vec3,
        rot: glam::Quat,
        color: Vec4,
        emissive: f32,
        spec: f32,
    ) {
        self.boxx(
            Mat4::from_rotation_translation(rot, center),
            half,
            color,
            emissive,
            spec,
        );
    }

    /// Low-poly ellipsoid with arbitrary orientation.
    pub fn ellipsoid(
        &mut self,
        center: Vec3,
        radii: Vec3,
        rot: glam::Quat,
        color: Vec4,
        emissive: f32,
        spec: f32,
        segs: usize,
        rings: usize,
    ) {
        let segs = segs.max(4);
        let rings = rings.max(3);
        let point = |lat: f32, lon: f32| {
            let y = lat.sin();
            let r = lat.cos();
            let local_pos = Vec3::new(r * lon.cos(), y, r * lon.sin());
            let pos = center + rot * (local_pos * radii);
            let n = (local_pos / radii.max(Vec3::splat(1e-4))).normalize_or_zero();
            (pos, rot * n)
        };
        for i in 0..rings {
            let lat0 =
                -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / rings as f32);
            let lat1 = -std::f32::consts::FRAC_PI_2
                + std::f32::consts::PI * ((i + 1) as f32 / rings as f32);
            for j in 0..segs {
                let lon0 = std::f32::consts::TAU * (j as f32 / segs as f32);
                let lon1 = std::f32::consts::TAU * ((j + 1) as f32 / segs as f32);
                let a = point(lat0, lon0);
                let b = point(lat1, lon0);
                let c = point(lat1, lon1);
                let d = point(lat0, lon1);
                self.triangle(a, b, c, color, emissive, spec);
                self.triangle(a, c, d, color, emissive, spec);
            }
        }
    }

    /// Tapered capsule between two points with hemispherical end caps.
    pub fn capsule(
        &mut self,
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        color: Vec4,
        emissive: f32,
        spec: f32,
        segs: usize,
    ) {
        let segs = segs.max(4);
        let axis = b - a;
        let len = axis.length();
        let d = axis.normalize_or(Vec3::Y);
        let up = if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = d.cross(up).normalize_or(Vec3::X);
        let v = d.cross(u);

        struct Ring {
            c: Vec3,
            r: f32,
            nr: f32,
            na: f32,
        }
        let mut rings: Vec<Ring> = Vec::new();
        let cap = 3usize;
        // Start hemisphere (pole -> equator).
        for i in 0..=cap {
            let phi = -std::f32::consts::FRAC_PI_2
                + std::f32::consts::FRAC_PI_2 * (i as f32 / cap as f32);
            let (s, c) = phi.sin_cos();
            rings.push(Ring {
                c: a,
                r: ra * c,
                nr: c,
                na: s,
            });
        }
        // Tapered body.
        let nr = len;
        let na = -(rb - ra);
        rings.push(Ring {
            c: a,
            r: ra,
            nr,
            na,
        });
        rings.push(Ring {
            c: b,
            r: rb,
            nr,
            na,
        });
        // End hemisphere (equator -> pole).
        for i in 1..=cap {
            let phi = std::f32::consts::FRAC_PI_2 * (i as f32 / cap as f32);
            let (s, c) = phi.sin_cos();
            rings.push(Ring {
                c: b,
                r: rb * c,
                nr: c,
                na: s,
            });
        }

        let vtx = |ring: &Ring, j: usize| -> (Vec3, Vec3) {
            let th = std::f32::consts::TAU * (j as f32 / segs as f32);
            let radial = u * th.cos() + v * th.sin();
            let pos = ring.c + radial * ring.r;
            let nrm = (radial * ring.nr + d * ring.na).normalize_or_zero();
            (pos, nrm)
        };
        for i in 0..rings.len() - 1 {
            let r0 = &rings[i];
            let r1 = &rings[i + 1];
            for j in 0..segs {
                let p00 = vtx(r0, j);
                let p01 = vtx(r0, (j + 1) % segs);
                let p10 = vtx(r1, j);
                let p11 = vtx(r1, (j + 1) % segs);
                self.triangle(p00, p01, p11, color, emissive, spec);
                self.triangle(p00, p11, p10, color, emissive, spec);
            }
        }
    }

    /// Low-poly UV sphere.
    pub fn sphere(
        &mut self,
        center: Vec3,
        radius: Vec3,
        color: Vec4,
        emissive: f32,
        spec: f32,
        segs: usize,
        rings: usize,
    ) {
        let segs = segs.max(4);
        let rings = rings.max(3);
        let point = |lat: f32, lon: f32| {
            let y = lat.sin();
            let r = lat.cos();
            let p = Vec3::new(r * lon.cos(), y, r * lon.sin()) * radius + center;
            (p, (p - center) / radius.max(Vec3::splat(1e-4)))
        };
        for i in 0..rings {
            let lat0 =
                -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / rings as f32);
            let lat1 = -std::f32::consts::FRAC_PI_2
                + std::f32::consts::PI * ((i + 1) as f32 / rings as f32);
            for j in 0..segs {
                let lon0 = std::f32::consts::TAU * (j as f32 / segs as f32);
                let lon1 = std::f32::consts::TAU * ((j + 1) as f32 / segs as f32);
                let a = point(lat0, lon0);
                let b = point(lat1, lon0);
                let c = point(lat1, lon1);
                let d = point(lat0, lon1);
                self.triangle(a, b, c, color, emissive, spec);
                self.triangle(a, c, d, color, emissive, spec);
            }
        }
    }

    /// Cylinder along +Y centered at origin, transformed by `xf`.
    pub fn cylinder(
        &mut self,
        xf: Mat4,
        radius: f32,
        half_height: f32,
        color: Vec4,
        emissive: f32,
        spec: f32,
        segs: usize,
    ) {
        let segs = segs.max(4);
        let ring = |j: usize| {
            let a = std::f32::consts::TAU * (j as f32 / segs as f32);
            Vec3::new(a.cos() * radius, 0.0, a.sin() * radius)
        };
        for j in 0..segs {
            let p0 = ring(j);
            let p1 = ring(j + 1);
            let n0 = Vec3::new(p0.x, 0.0, p0.z).normalize_or_zero();
            let n1 = Vec3::new(p1.x, 0.0, p1.z).normalize_or_zero();
            let top0 = p0 + Vec3::Y * half_height;
            let top1 = p1 + Vec3::Y * half_height;
            let bot0 = p0 - Vec3::Y * half_height;
            let bot1 = p1 - Vec3::Y * half_height;
            let tp = |v: Vec3, n: Vec3| (xf.transform_point3(v), xf.transform_vector3(n));
            // side (outward)
            self.triangle(
                tp(bot0, n0),
                tp(bot1, n1),
                tp(top1, n1),
                color,
                emissive,
                spec,
            );
            self.triangle(
                tp(bot0, n0),
                tp(top1, n1),
                tp(top0, n0),
                color,
                emissive,
                spec,
            );
            // caps
            self.triangle(
                tp(top0, Vec3::Y),
                tp(top1, Vec3::Y),
                tp(Vec3::ZERO + Vec3::Y * half_height, Vec3::Y),
                color,
                emissive,
                spec,
            );
            self.triangle(
                tp(bot1, -Vec3::Y),
                tp(bot0, -Vec3::Y),
                tp(Vec3::ZERO - Vec3::Y * half_height, -Vec3::Y),
                color,
                emissive,
                spec,
            );
        }
    }
}
