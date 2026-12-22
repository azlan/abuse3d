use glam::{Mat4, Vec2, Vec3, Vec4};

/// A 2.5D side-on camera: perspective projection, looking roughly along -Z at
/// the gameplay plane (z = 0) with a small pitch/yaw so the extruded world reads
/// as 3D.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_y: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self {
            eye: Vec3::new(0.0, 0.0, 12.0),
            target: Vec3::ZERO,
            fov_y: 50f32.to_radians(),
            aspect,
            near: 0.1,
            far: 120.0,
        }
    }

    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye, self.target, Vec3::Y)
    }

    pub fn proj(&self) -> Mat4 {
        glam::camera::rh::proj::directx::perspective(self.fov_y, self.aspect, self.near, self.far)
    }

    pub fn view_proj(&self) -> Mat4 {
        self.proj() * self.view()
    }

    /// Returns (origin, direction) for a normalized-device-coordinate screen point.
    pub fn ray(&self, ndc: Vec2) -> (Vec3, Vec3) {
        let inv = self.view_proj().inverse();
        let unproject = |z: f32| {
            let p = inv * Vec4::new(ndc.x, ndc.y, z, 1.0);
            p.truncate() / p.w
        };
        let near = unproject(0.0);
        let far = unproject(1.0);
        (near, (far - near).normalize())
    }

    /// Where the cursor ray crosses a plane at depth `z`.
    pub fn plane_hit(&self, ndc: Vec2, z: f32) -> Option<Vec3> {
        let (origin, dir) = self.ray(ndc);
        if dir.z.abs() < 1e-5 {
            return None;
        }
        let t = (z - origin.z) / dir.z;
        if t < 0.0 {
            return None;
        }
        Some(origin + dir * t)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub pos: Vec3,
    pub radius: f32,
    pub color: Vec3,
    pub intensity: f32,
}

/// One extruded box (or textured quad) in the world.
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    pub model: Mat4,
    pub color: Vec4,
    pub uv_scale: Vec2,
    pub uv_offset: Vec2,
    pub tex: u32,
    pub emissive: f32,
    pub spec: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DynVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub color: [f32; 4],
    /// x = emissive, y = specular strength
    pub params: [f32; 2],
    pub _pad: [f32; 2],
}

/// A screen-space rectangle in normalized coordinates (origin top-left).
#[derive(Clone, Copy, Debug)]
pub struct HudQuad {
    pub rect: [f32; 4],
    pub color: [f32; 4],
}

pub struct Scene {
    pub camera: Camera,
    pub clear: [f32; 4],
    pub fog: Vec4,
    pub ambient: Vec4,
    pub ground: Vec4,
    pub sun_dir: Vec4,
    pub sun_color: Vec4,
    pub instances: Vec<Instance>,
    pub mesh: Vec<DynVertex>,
    pub lights: Vec<Light>,
    pub hud: Vec<HudQuad>,
    /// Normalized cursor position, if the mouse is in the window.
    pub cursor: Option<Vec2>,
}

impl Scene {
    pub fn new(aspect: f32) -> Self {
        let mut camera = Camera::new(aspect);
        camera.eye = Vec3::new(0.0, 0.6, 12.0);
        camera.target = Vec3::new(0.0, 0.0, 0.0);
        Self {
            camera,
            clear: [0.02, 0.025, 0.035, 1.0],
            fog: Vec4::new(0.03, 0.04, 0.055, 0.0035),
            ambient: Vec4::new(0.32, 0.38, 0.5, 0.55),
            ground: Vec4::new(0.06, 0.055, 0.05, 0.0),
            sun_dir: Vec4::new(-0.4, 0.8, 0.5, 0.9),
            sun_color: Vec4::new(1.0, 0.92, 0.8, 1.0),
            instances: Vec::new(),
            mesh: Vec::new(),
            lights: Vec::new(),
            hud: Vec::new(),
            cursor: None,
        }
    }

    pub fn mesh_builder(&mut self) -> crate::gfx::mesh::MeshBuilder<'_> {
        crate::gfx::mesh::MeshBuilder::new(&mut self.mesh)
    }

    pub fn clear(&mut self) {
        self.instances.clear();
        self.mesh.clear();
        self.lights.clear();
        self.hud.clear();
        self.cursor = None;
    }
}
