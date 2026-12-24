struct Globals {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    cam_pos: vec4<f32>,
    fog: vec4<f32>,
    ambient: vec4<f32>,
    ground: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    light_pos: array<vec4<f32>, 16>,
    light_col: array<vec4<f32>, 16>,
    light_count: vec4<u32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var materials: texture_2d_array<f32>;
@group(0) @binding(2) var material_sampler: sampler;

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn shade(world: vec3<f32>, n: vec3<f32>, albedo: vec3<f32>, emissive: vec3<f32>, spec: f32) -> vec3<f32> {
    let nn = select(vec3<f32>(0.0, 1.0, 0.0), normalize(n), dot(n, n) > 1e-8);
    let v = normalize(g.cam_pos.xyz - world);

    // Hemisphere ambient: cool from above, warm bounce from below.
    let up = clamp(nn.y * 0.5 + 0.5, 0.0, 1.0);
    var col = albedo * mix(g.ground.rgb, g.ambient.rgb, up) * g.ambient.w;

    // Key sun.
    let l = normalize(g.sun_dir.xyz);
    let ndl = max(dot(nn, l), 0.0);
    let hv = normalize(l + v);
    let sp = pow(max(dot(nn, hv), 0.0), 48.0) * spec;
    col += albedo * g.sun_color.rgb * ndl * g.sun_dir.w;
    col += g.sun_color.rgb * sp * g.sun_dir.w;

    // Point lights.
    let count = min(g.light_count.x, 16u);
    for (var i = 0u; i < count; i = i + 1u) {
        let lp = g.light_pos[i].xyz;
        let dvec = lp - world;
        let d = length(dvec);
        let radius = max(g.light_pos[i].w, 0.001);
        let att = pow(clamp(1.0 - d / radius, 0.0, 1.0), 2.0);
        let ld = dvec / max(d, 0.0001);
        let diff = max(dot(nn, ld), 0.0);
        let h2 = normalize(ld + v);
        let s2 = pow(max(dot(nn, h2), 0.0), 48.0) * spec;
        col += (albedo * diff + vec3<f32>(s2)) * g.light_col[i].rgb * g.light_col[i].w * att;
    }

    col += emissive;

    // Distance fog.
    let dist = length(g.cam_pos.xyz - world);
    let fog = clamp(1.0 - exp(-g.fog.w * dist * dist), 0.0, 1.0);
    col = mix(col, g.fog.rgb, fog);
    return aces(col);
}

// ---------------------------------------------------------------------------
// Extruded tiles / props
// ---------------------------------------------------------------------------

struct CubeIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) color: vec4<f32>,
    @location(8) uvx: vec4<f32>,
    @location(9) params: vec4<f32>,
};

struct CubeOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) params: vec4<f32>,
};

@vertex
fn vs_cube(i: CubeIn) -> CubeOut {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let wp = m * vec4<f32>(i.pos, 1.0);
    var o: CubeOut;
    o.clip = g.view_proj * wp;
    o.world = wp.xyz;
    o.nrm = normalize((m * vec4<f32>(i.nrm, 0.0)).xyz);

    // Triplanar UVs keep the texture continuous across neighbouring tiles.
    let an = abs(i.nrm);
    var uv: vec2<f32>;
    if (an.x >= an.y && an.x >= an.z) {
        uv = wp.zy * i.uvx.xy + i.uvx.zw;
    } else if (an.y >= an.z) {
        uv = wp.xz * i.uvx.xy + i.uvx.zw;
    } else {
        uv = wp.xy * i.uvx.xy + i.uvx.zw;
    }
    o.uv = uv;
    o.color = i.color;
    o.params = i.params;
    return o;
}

@fragment
fn fs_cube(i: CubeOut) -> @location(0) vec4<f32> {
    let t = textureSample(materials, material_sampler, i.uv, i32(i.params.x));
    let albedo = t.rgb * i.color.rgb;
    let emissive = albedo * i.params.y * 3.0;
    let col = shade(i.world, i.nrm, albedo, emissive, i.params.z);
    return vec4<f32>(col, 1.0);
}

// ---------------------------------------------------------------------------
// Dynamic character / enemy / projectile mesh
// ---------------------------------------------------------------------------

struct MeshIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec2<f32>,
};

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec2<f32>,
};

@vertex
fn vs_mesh(i: MeshIn) -> MeshOut {
    var o: MeshOut;
    o.clip = g.view_proj * vec4<f32>(i.pos, 1.0);
    o.world = i.pos;
    o.nrm = i.nrm;
    o.color = i.color;
    o.params = i.params;
    return o;
}

@fragment
fn fs_mesh(i: MeshOut) -> @location(0) vec4<f32> {
    let n = normalize(i.nrm);
    let v = normalize(g.cam_pos.xyz - i.world);
    let rim = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 3.0);
    // Fold the rim into shade() so it is fogged and tone-mapped with the rest.
    let rim_light = vec3<f32>(0.18, 0.30, 0.42) * rim * 0.4;
    let col = shade(
        i.world,
        n,
        i.color.rgb,
        i.color.rgb * i.params.x * 2.0 + rim_light,
        i.params.y,
    );
    return vec4<f32>(col, i.color.a);
}
