use glam::Vec2;

use crate::game::input::InputState;
use crate::game::level::Level;
use crate::game::render;
use crate::game::world::World;
use crate::gfx::renderer::Renderer;
use crate::gfx::scene::Scene;

pub const LEVEL1_SRC: &str = include_str!("../assets/level01.txt");
pub const LEVEL2_SRC: &str = include_str!("../assets/level02.txt");
pub const LEVEL3_SRC: &str = include_str!("../assets/level03.txt");

pub fn campaign() -> Vec<Level> {
    vec![
        Level::from_ascii("SECTOR 01 - DOCKING", LEVEL1_SRC),
        Level::from_ascii("SECTOR 02 - REACTOR", LEVEL2_SRC),
        Level::from_ascii("SECTOR 03 - HIVE GATE", LEVEL3_SRC),
    ]
}

/// Renders a deterministic scripted demo to a PNG file. Used to validate the
/// renderer without opening a window.
pub fn run(out: &str, frames: u32, overlay: &str, level_index: usize, at: Option<(f32, f32)>) {
    let (w, h) = (1280u32, 720u32);
    let screen = Vec2::new(w as f32, h as f32);
    let mut world = World::new(campaign());
    if level_index > 0 {
        world.level_index = level_index.min(world.levels.len() - 1);
        world.reset();
    }
    if let Some((x, y)) = at {
        world.player.body.pos = Vec2::new(x, y);
        world.player.body.vel = Vec2::ZERO;
        world.camera = Vec2::new(x, y + 1.0);
        world.aim_target = Vec2::new(x + 4.0, y + 1.0);
    }
    let idle = at.is_some();
    let mut input = InputState::default();

    for i in 0..frames {
        if idle {
            input = InputState::default();
            input.mouse_ndc = Vec2::new(0.35, -0.13);
            input.up = true;
        }
        let t = i as f32 / 120.0;
        if !idle {
            input.mouse_ndc =
                Vec2::new(0.28 + (t * 0.7).sin() * 0.15, 0.05 + (t * 1.3).cos() * 0.15);
        }
        input.right = !idle && i > 30 && i < 150;
        input.left = !idle && i >= 150 && i < 220;
        input.jump = !idle && (i / 40) % 3 == 0 && i % 40 < 12;
        input.fire = !idle && i > 90 && (i / 6) % 5 < 3;
        input.alt = !idle && i == 170;
        input.down = !idle && i >= 220 && i < 260;
        // Keep the promo/demo capture clean: no red damage flash.
        world.player.invuln = 1.0;
        world.hit_flash = 0.0;
        world.update(1.0 / 120.0, &input, screen);
        world.events.clear();
        world.hit_flash = 0.0;
    }

    match overlay {
        "dead" => {
            world.player.hp = 0;
            world.player.dead = true;
            world.hit_flash = 1.0;
        }
        "exit" => world.exit_reached = true,
        _ => {}
    }

    let mut renderer = Renderer::new_headless(w, h);
    println!("adapter: {:?}", renderer.adapter_info());
    let mut scene = Scene::new(w as f32 / h as f32);
    render::build(&world, &mut scene, screen);
    if overlay == "title" {
        render::title_overlay(&mut scene, screen.x / screen.y, world.time);
    }
    if overlay == "pause" {
        render::pause_overlay(&mut scene, screen.x / screen.y, 0);
    }
    if overlay == "fps" {
        render::fps_overlay(&mut scene, 143.0, 7.0, 16.7, screen.x / screen.y);
    }
    scene.cursor = Some(Vec2::new(0.62, 0.46));

    let pixels = renderer.render_headless(&scene);
    if let Some(dir) = std::path::Path::new(out).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    image::save_buffer(out, &pixels, w, h, image::ExtendedColorType::Rgba8)
        .expect("save screenshot");
    println!("wrote {out}");
}
