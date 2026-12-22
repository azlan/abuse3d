struct HudIn {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
};

struct HudOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_hud(i: HudIn) -> HudOut {
    var o: HudOut;
    o.clip = vec4<f32>(i.pos, 0.0, 1.0);
    o.color = i.color;
    return o;
}

@fragment
fn fs_hud(i: HudOut) -> @location(0) vec4<f32> {
    return i.color;
}
