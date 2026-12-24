use std::sync::Arc;

use wgpu::util::DeviceExt;

use super::mesh::{CubeVertex, cube_mesh};
use super::scene::DynVertex;
use super::scene::{HudQuad, Instance, Scene};
use super::textures;

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderStatus {
    Ok,
    Suboptimal,
    Timeout,
    Occluded,
    Outdated,
    Lost,
    Validation,
}
pub const MAX_LIGHTS: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    view: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    fog: [f32; 4],
    ambient: [f32; 4],
    ground: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    light_pos: [[f32; 4]; MAX_LIGHTS],
    light_col: [[f32; 4]; MAX_LIGHTS],
    light_count: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanceRaw {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    uvx: [f32; 4],
    params: [f32; 4],
}

impl InstanceRaw {
    const ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
        7 => Float32x4, 8 => Float32x4, 9 => Float32x4
    ];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRS,
        }
    }

    fn from(i: &Instance) -> Self {
        Self {
            model: i.model.to_cols_array_2d(),
            color: i.color.to_array(),
            uvx: [i.uv_scale.x, i.uv_scale.y, i.uv_offset.x, i.uv_offset.y],
            params: [i.tex as f32, i.emissive, i.spec, 0.0],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct HudVertex {
    pos: [f32; 2],
    color: [f32; 4],
}

impl HudVertex {
    const ATTRS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

const MAX_INSTANCES: usize = 32_768;
const MAX_MESH_VERTS: usize = 400_000;
const MAX_HUD_VERTS: usize = 131_072;

pub struct Gfx {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::Adapter,
    pub adapter_info: wgpu::AdapterInfo,
}

impl Gfx {
    fn request(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'static>>) -> Self {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .expect("no suitable GPU adapter");
        let adapter_info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("abuse3d device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            ..Default::default()
        }))
        .expect("failed to create GPU device");
        Self {
            device,
            queue,
            adapter,
            adapter_info,
        }
    }
}

pub struct Renderer {
    _instance: wgpu::Instance,
    gfx: Gfx,
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    size: (u32, u32),

    globals_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,

    cube_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
    hud_pipeline: wgpu::RenderPipeline,

    cube_vb: wgpu::Buffer,
    cube_ib: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    mesh_buf: wgpu::Buffer,
    hud_buf: wgpu::Buffer,

    depth_view: wgpu::TextureView,
    headless_target: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// Time the last `render` spent blocked acquiring a surface image,
    /// i.e. the vsync wait, so the F1 overlay can exclude it.
    last_vsync_wait: std::time::Duration,
}

impl Renderer {
    pub fn new_windowed(
        window: Arc<winit::window::Window>,
        display: winit::event_loop::OwnedDisplayHandle,
    ) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(display),
        ));
        let surface = instance
            .create_surface(window.clone())
            .expect("failed to create surface");
        let gfx = Gfx::request(&instance, Some(&surface));
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let mut config = surface
            .get_default_config(&gfx.adapter, w, h)
            .expect("surface not supported");
        // Prefer a gamma-correct target when the surface offers one.
        let caps = surface.get_capabilities(&gfx.adapter);
        let srgb = |f: &wgpu::TextureFormat| {
            matches!(
                f,
                wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
            )
        };
        if let Some(f) = caps.formats.iter().copied().find(srgb) {
            config.format = f;
        }
        // Explicit FIFO = true vsync: presentation blocks on vblank, so
        // frames are paced by the display instead of running free.
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&gfx.device, &config);
        Self::build(instance, gfx, Some(surface), config, w, h)
    }

    pub fn new_headless(width: u32, height: u32) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let gfx = Gfx::request(&instance, None);
        let (w, h) = (width.max(1), height.max(1));
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        Self::build(instance, gfx, None, config, w, h)
    }

    fn build(
        instance: wgpu::Instance,
        gfx: Gfx,
        surface: Option<wgpu::Surface<'static>>,
        config: wgpu::SurfaceConfiguration,
        width: u32,
        height: u32,
    ) -> Self {
        let device = &gfx.device;
        let format = config.format;

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let layers = textures::generate_layers();
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("material array"),
            size: wgpu::Extent3d {
                width: textures::SIZE,
                height: textures::SIZE,
                depth_or_array_layers: layers.len() as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (i, layer) in layers.iter().enumerate() {
            gfx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                layer,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(textures::SIZE * 4),
                    rows_per_image: Some(textures::SIZE),
                },
                wgpu::Extent3d {
                    width: textures::SIZE,
                    height: textures::SIZE,
                    depth_or_array_layers: 1,
                },
            );
        }
        let tex_view = tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("material sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bind group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&tex_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let world_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/world.wgsl").into()),
        });
        let hud_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hud shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/hud.wgsl").into()),
        });

        let depth_state = Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        });

        let cube_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cube pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &world_shader,
                entry_point: Some("vs_cube"),
                compilation_options: Default::default(),
                buffers: &[Some(CubeVertex::LAYOUT), Some(InstanceRaw::layout())],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: depth_state.clone(),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &world_shader,
                entry_point: Some("fs_cube"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let mesh_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mesh pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &world_shader,
                entry_point: Some("vs_mesh"),
                compilation_options: Default::default(),
                buffers: &[Some(DynVertex::LAYOUT)],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: depth_state.clone(),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &world_shader,
                entry_point: Some("fs_mesh"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hud pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &hud_shader,
                entry_point: Some("vs_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(HudVertex::layout())],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &hud_shader,
                entry_point: Some("fs_hud"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let (cube_verts, cube_indices) = cube_mesh();
        let cube_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube vb"),
            contents: bytemuck::cast_slice(&cube_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let cube_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube ib"),
            contents: bytemuck::cast_slice(&cube_indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (MAX_INSTANCES * std::mem::size_of::<InstanceRaw>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mesh_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh"),
            size: (MAX_MESH_VERTS * std::mem::size_of::<DynVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hud_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hud"),
            size: (MAX_HUD_VERTS * std::mem::size_of::<HudVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let depth_view = create_depth(device, width, height);

        Self {
            _instance: instance,
            gfx,
            surface,
            config,
            size: (width, height),
            globals_buf,
            bind_group,
            cube_pipeline,
            mesh_pipeline,
            hud_pipeline,
            cube_vb,
            cube_ib,
            instance_buf,
            mesh_buf,
            hud_buf,
            depth_view,
            headless_target: None,
            last_vsync_wait: std::time::Duration::ZERO,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.gfx.adapter_info
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.size = (width, height);
        self.config.width = width;
        self.config.height = height;
        if let Some(surface) = &self.surface {
            surface.configure(&self.gfx.device, &self.config);
        }
        self.depth_view = create_depth(&self.gfx.device, width, height);
        self.headless_target = None;
    }

    fn update_globals(&self, scene: &Scene) {
        let mut g: Globals = bytemuck::Zeroable::zeroed();
        g.view_proj = scene.camera.view_proj().to_cols_array_2d();
        g.view = scene.camera.view().to_cols_array_2d();
        g.cam_pos = [
            scene.camera.eye.x,
            scene.camera.eye.y,
            scene.camera.eye.z,
            0.0,
        ];
        g.fog = scene.fog.to_array();
        g.ambient = scene.ambient.to_array();
        g.ground = scene.ground.to_array();
        g.sun_dir = scene.sun_dir.to_array();
        g.sun_color = scene.sun_color.to_array();
        let mut n = 0usize;
        for l in scene.lights.iter().take(MAX_LIGHTS) {
            g.light_pos[n] = [l.pos.x, l.pos.y, l.pos.z, l.radius];
            g.light_col[n] = [l.color.x, l.color.y, l.color.z, l.intensity];
            n += 1;
        }
        g.light_count = [n as u32, 0, 0, 0];
        self.gfx
            .queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&g));
    }

    fn upload_scene(&self, scene: &Scene) {
        let inst: Vec<InstanceRaw> = scene
            .instances
            .iter()
            .take(MAX_INSTANCES)
            .map(InstanceRaw::from)
            .collect();
        if !inst.is_empty() {
            self.gfx
                .queue
                .write_buffer(&self.instance_buf, 0, bytemuck::cast_slice(&inst));
        }
        let mesh = &scene.mesh[..scene.mesh.len().min(MAX_MESH_VERTS)];
        if !mesh.is_empty() {
            self.gfx
                .queue
                .write_buffer(&self.mesh_buf, 0, bytemuck::cast_slice(mesh));
        }
    }

    fn hud_vertices(&self, scene: &Scene) -> Vec<HudVertex> {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let mut verts = Vec::new();
        let push_quad = |verts: &mut Vec<HudVertex>, r: [f32; 4], c: [f32; 4]| {
            let x = r[0] * w;
            let y = r[1] * h;
            let qw = r[2] * w;
            let qh = r[3] * h;
            let ndc = |px: f32, py: f32| [px / w * 2.0 - 1.0, 1.0 - py / h * 2.0];
            let p = [
                ndc(x, y),
                ndc(x + qw, y),
                ndc(x + qw, y + qh),
                ndc(x, y + qh),
            ];
            for idx in [0usize, 1, 2, 0, 2, 3] {
                verts.push(HudVertex {
                    pos: p[idx],
                    color: c,
                });
            }
        };
        // Bound uploads to the HUD vertex buffer capacity.
        let max_quads = (MAX_HUD_VERTS - 12) / 6;
        for HudQuad { rect, color } in scene.hud.iter().take(max_quads) {
            push_quad(&mut verts, *rect, *color);
        }
        if let Some(c) = scene.cursor {
            let (cx, cy) = (c.x, c.y);
            let col = [1.0, 0.85, 0.4, 0.9];
            // Pixel-sized crosshair so both bars have equal thickness.
            push_quad(
                &mut verts,
                [cx - 12.0 / w, cy - 1.0 / h, 24.0 / w, 2.0 / h],
                col,
            );
            push_quad(
                &mut verts,
                [cx - 1.0 / w, cy - 12.0 / h, 2.0 / w, 24.0 / h],
                col,
            );
        }
        verts
    }

    pub fn render(&mut self, scene: &Scene) -> RenderStatus {
        let surface = self
            .surface
            .as_ref()
            .expect("windowed renderer without surface");
        // Acquiring an image blocks until the compositor/vsync releases one;
        // time it so the F1 overlay can report render cost without it.
        let t_wait = std::time::Instant::now();
        let acquired = surface.get_current_texture();
        self.last_vsync_wait = t_wait.elapsed();
        let (frame, status) = match acquired {
            wgpu::CurrentSurfaceTexture::Success(t) => (t, RenderStatus::Ok),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => (t, RenderStatus::Suboptimal),
            wgpu::CurrentSurfaceTexture::Timeout => return RenderStatus::Timeout,
            wgpu::CurrentSurfaceTexture::Occluded => return RenderStatus::Occluded,
            wgpu::CurrentSurfaceTexture::Outdated => return RenderStatus::Outdated,
            wgpu::CurrentSurfaceTexture::Lost => return RenderStatus::Lost,
            wgpu::CurrentSurfaceTexture::Validation => return RenderStatus::Validation,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        self.update_globals(scene);
        self.upload_scene(scene);
        let hud = self.hud_vertices(scene);
        if !hud.is_empty() {
            self.gfx
                .queue
                .write_buffer(&self.hud_buf, 0, bytemuck::cast_slice(&hud));
        }

        let mut encoder = self
            .gfx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        self.record(&mut encoder, &view, scene, &hud);
        self.gfx.queue.submit([encoder.finish()]);
        self.gfx.queue.present(frame);
        status
    }

    /// Wall time the last `render` spent waiting for a surface image (vsync).
    pub fn last_vsync_wait(&self) -> std::time::Duration {
        self.last_vsync_wait
    }

    fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        scene: &Scene,
        hud: &[HudVertex],
    ) {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: scene.clear[0] as f64,
                            g: scene.clear[1] as f64,
                            b: scene.clear[2] as f64,
                            a: scene.clear[3] as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            if !scene.instances.is_empty() {
                pass.set_pipeline(&self.cube_pipeline);
                pass.set_vertex_buffer(0, self.cube_vb.slice(..));
                pass.set_vertex_buffer(1, self.instance_buf.slice(..));
                pass.set_index_buffer(self.cube_ib.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..36, 0, 0..scene.instances.len().min(MAX_INSTANCES) as u32);
            }
            if !scene.mesh.is_empty() {
                pass.set_pipeline(&self.mesh_pipeline);
                pass.set_vertex_buffer(0, self.mesh_buf.slice(..));
                pass.draw(0..scene.mesh.len().min(MAX_MESH_VERTS) as u32, 0..1);
            }
        }
        if !hud.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hud pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_pipeline(&self.hud_pipeline);
            pass.set_vertex_buffer(0, self.hud_buf.slice(..));
            pass.draw(0..hud.len() as u32, 0..1);
        }
    }

    /// Render offscreen and return tightly packed RGBA8 pixels.
    pub fn render_headless(&mut self, scene: &Scene) -> Vec<u8> {
        let (w, h) = self.size;
        if self.headless_target.is_none() {
            let tex = self.gfx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("headless target"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.headless_target = Some((tex, view));
        }
        let view = &self.headless_target.as_ref().unwrap().1;
        let tex = &self.headless_target.as_ref().unwrap().0;

        self.update_globals(scene);
        self.upload_scene(scene);
        let hud = self.hud_vertices(scene);
        if !hud.is_empty() {
            self.gfx
                .queue
                .write_buffer(&self.hud_buf, 0, bytemuck::cast_slice(&hud));
        }

        let mut encoder = self
            .gfx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("headless frame"),
            });
        self.record(&mut encoder, view, scene, &hud);

        let bytes_per_row = (w * 4).div_ceil(256) * 256;
        let readback = self.gfx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (bytes_per_row * h) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.gfx.queue.submit([encoder.finish()]);

        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
        self.gfx
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .expect("poll");
        let data = slice.get_mapped_range().expect("mapped range");
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * bytes_per_row) as usize;
            out.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        drop(data);
        readback.unmap();
        out
    }
}

fn create_depth(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}
