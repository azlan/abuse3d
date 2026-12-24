use std::sync::Arc;
use std::time::Instant;

use glam::{Vec2, Vec4};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::audio::{Audio, Sfx};
use crate::game::input::InputState;
use crate::game::render;
use crate::game::world::World;
use crate::gfx::renderer::{RenderStatus, Renderer};
use crate::gfx::scene::Scene;
use crate::headless::campaign;

/// Persistent settings + campaign progress, stored as key=value lines.
#[derive(Clone, Copy)]
struct Settings {
    level: usize,
    volume: f32,
    sens: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            level: 0,
            volume: 0.8,
            sens: 1.0,
        }
    }
}

fn settings_path() -> std::path::PathBuf {
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        if !x.is_empty() {
            return std::path::Path::new(&x).join("abuse3d").join("config.txt");
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        return std::path::Path::new(&h)
            .join(".config")
            .join("abuse3d")
            .join("config.txt");
    }
    std::path::PathBuf::from(".abuse3d_config.txt")
}

fn load_settings() -> Settings {
    let mut st = Settings::default();
    if let Ok(text) = std::fs::read_to_string(settings_path()) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "level" => st.level = v.trim().parse().unwrap_or(0),
                    "volume" => st.volume = v.trim().parse().unwrap_or(0.8),
                    "sens" => st.sens = v.trim().parse().unwrap_or(1.0),
                    _ => {}
                }
            }
        }
    }
    st.volume = st.volume.clamp(0.0, 1.0);
    st.sens = st.sens.clamp(0.3, 2.5);
    st
}

fn save_settings(st: &Settings) {
    let path = settings_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(
        &path,
        format!(
            "level={}\nvolume={:.2}\nsens={:.2}\n",
            st.level, st.volume, st.sens
        ),
    );
}

pub fn run() {
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run app");
}

/// Point-in-rect test in normalized screen coords (origin top-left).
fn point_in_rect(p: Vec2, r: [f32; 4]) -> bool {
    p.x >= r[0] && p.x <= r[0] + r[2] && p.y >= r[1] && p.y <= r[1] + r[3]
}

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    input: InputState,
    scene: Scene,
    last: Instant,
    /// Wall-clock time since app start, for animated overlays (keeps ticking
    /// while the title or pause menu is up).
    app_time: f32,
    accumulator: f32,
    /// Mouse position in window space, normalized 0..1 with origin top-left.
    mouse: Vec2,
    paused: bool,
    /// Pause menu selection: 0 = Resume, 1 = Quit.
    pause_sel: usize,
    /// Set by the pause menu's Quit option; the event loop exits next tick.
    quit: bool,
    title: bool,
    pad_prev_up: bool,
    pad_prev_down: bool,
    jump_up: bool,
    jump_space: bool,
    audio: Audio,
    settings: Settings,
    saved_level: usize,
    pad: Option<gilrs::Gilrs>,
    pad_prev_start: bool,
    pad_prev_west: bool,
    pad_prev_south: bool,
    key_left: bool,
    key_right: bool,
    key_up: bool,
    key_down: bool,
    mouse_fire: bool,
    mouse_alt: bool,
    /// F1 debug overlay: per-frame (work, total) times of the last few
    /// frames in seconds. Work excludes the vsync wait.
    show_fps: bool,
    frame_samples: [(f32, f32); 5],
    frame_next: usize,
    frame_count: usize,
}

#[derive(Default)]
struct PadState {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    fire: bool,
    dash: bool,
    jump: bool,
    aim: Option<Vec2>,
    start_edge: bool,
    south_edge: bool,
    west_edge: bool,
    up_edge: bool,
    down_edge: bool,
}

impl App {
    fn new() -> Self {
        let settings = load_settings();
        let mut world = World::new(campaign());
        if settings.level > 0 && settings.level < world.levels.len() {
            world.level_index = settings.level;
            world.reset();
        }
        let saved_level = world.level_index;
        Self {
            window: None,
            renderer: None,
            world,
            input: InputState::default(),
            scene: Scene::new(16.0 / 9.0),
            last: Instant::now(),
            app_time: 0.0,
            accumulator: 0.0,
            mouse: Vec2::new(0.6, 0.45),
            paused: false,
            pause_sel: 0,
            quit: false,
            title: true,
            pad_prev_up: false,
            pad_prev_down: false,
            jump_up: false,
            jump_space: false,
            audio: Audio::new(settings.volume),
            settings,
            saved_level,
            pad: gilrs::Gilrs::new().ok(),
            pad_prev_start: false,
            pad_prev_west: false,
            pad_prev_south: false,
            key_left: false,
            key_right: false,
            key_up: false,
            key_down: false,
            mouse_fire: false,
            mouse_alt: false,
            show_fps: false,
            frame_samples: [(0.0, 0.0); 5],
            frame_next: 0,
            frame_count: 0,
        }
    }

    fn persist(&mut self) {
        self.settings.level = self.saved_level;
        self.settings.volume = self.audio.volume();
        save_settings(&self.settings);
    }

    fn screen(&self) -> Vec2 {
        self.renderer
            .as_ref()
            .map(|r| {
                let (w, h) = r.size();
                Vec2::new(w as f32, h as f32)
            })
            .unwrap_or(Vec2::new(1280.0, 720.0))
    }

    /// Polls the first connected gamepad (if any) and merges its state.
    /// Left stick/D-pad moves, right stick aims (360°), RT fires, B/left
    /// trigger dashes, A jumps, X switches weapon, Start pauses/deploys.
    fn poll_pad(&mut self) -> PadState {
        use gilrs::{Axis, Button};
        let mut st = PadState::default();
        let Some(g) = &mut self.pad else {
            return st;
        };
        while g.next_event().is_some() {}
        let Some((_id, gp)) = g.gamepads().next() else {
            return st;
        };
        const DZ: f32 = 0.25;
        let (lx, ly) = (gp.value(Axis::LeftStickX), gp.value(Axis::LeftStickY));
        st.left = lx < -DZ || gp.is_pressed(Button::DPadLeft);
        st.right = lx > DZ || gp.is_pressed(Button::DPadRight);
        st.up = ly < -DZ || gp.is_pressed(Button::DPadUp);
        st.down = ly > DZ || gp.is_pressed(Button::DPadDown);
        let (rx, ry) = (gp.value(Axis::RightStickX), gp.value(Axis::RightStickY));
        if (rx * rx + ry * ry).sqrt() > 0.30 {
            // Stick up is negative Y in evdev space; world Y is up.
            st.aim = Some(Vec2::new(rx, -ry).normalize_or(Vec2::X));
        }
        st.fire = gp.is_pressed(Button::RightTrigger)
            || gp.is_pressed(Button::RightTrigger2)
            || gp.value(Axis::RightZ) > 0.35;
        st.dash = gp.is_pressed(Button::East) || gp.is_pressed(Button::LeftTrigger);
        st.jump = gp.is_pressed(Button::South);
        let start = gp.is_pressed(Button::Start);
        let west = gp.is_pressed(Button::West);
        st.start_edge = start && !self.pad_prev_start;
        st.west_edge = west && !self.pad_prev_west;
        st.south_edge = st.jump && !self.pad_prev_south;
        st.up_edge = st.up && !self.pad_prev_up;
        st.down_edge = st.down && !self.pad_prev_down;
        self.pad_prev_start = start;
        self.pad_prev_west = west;
        self.pad_prev_south = st.jump;
        self.pad_prev_up = st.up;
        self.pad_prev_down = st.down;
        st
    }

    fn update(&mut self) {
        let now = Instant::now();
        let raw_dt = (now - self.last).as_secs_f32();
        let dt = raw_dt.min(0.1);
        self.last = now;
        self.app_time += dt;
        let pad = self.poll_pad();
        if self.title {
            if pad.start_edge || pad.south_edge {
                self.title = false;
                self.last = Instant::now();
                self.audio.play(Sfx::Click);
            }
            return;
        }
        if pad.start_edge {
            // Toggle; entering the menu always highlights Resume.
            self.paused = !self.paused;
            self.pause_sel = 0;
            self.audio.play(Sfx::Click);
        }
        if self.paused {
            if pad.up_edge || pad.down_edge {
                self.pause_sel = 1 - self.pause_sel;
                self.audio.play(Sfx::Click);
            }
            if pad.south_edge {
                if self.pause_sel == 0 {
                    self.paused = false;
                } else {
                    self.quit = true;
                }
                self.audio.play(Sfx::Click);
            }
            return;
        }
        // Merge keyboard/mouse-held state with the gamepad.
        self.input.left = self.key_left || pad.left;
        self.input.right = self.key_right || pad.right;
        self.input.up = self.key_up || pad.up;
        self.input.down = self.key_down || pad.down;
        self.input.fire = self.mouse_fire || pad.fire;
        self.input.alt = self.mouse_alt || pad.dash;
        self.input.jump = self.jump_up || self.jump_space || pad.jump;
        if pad.west_edge {
            self.input.switch = 1;
        }
        let screen = self.screen();
        if let Some(dir) = pad.aim {
            // Convert the desired aim point back to mouse NDC so the
            // world's existing aim pipeline handles the rest.
            let aspect = screen.x / screen.y.max(1.0);
            let cam = self.world.camera(aspect);
            let point = self.world.player.center() + dir * 6.0;
            let clip = cam.view_proj() * Vec4::new(point.x, point.y, 0.0, 1.0);
            if clip.w > 0.0 {
                self.input.mouse_ndc =
                    (Vec2::new(clip.x, clip.y) / clip.w).clamp(Vec2::splat(-1.3), Vec2::splat(1.3));
            }
        }
        self.accumulator += dt;
        let step = 1.0 / 120.0;
        let mut steps = 0;
        while self.accumulator >= step && steps < 10 {
            self.world.update(step, &self.input, screen);
            for ev in self.world.events.drain(..) {
                self.audio.play(ev);
            }
            if self.world.level_index != self.saved_level {
                self.saved_level = self.world.level_index;
                self.persist();
            }
            self.input.switch = 0;
            self.input.select = -1;
            self.input.restart = false;
            self.accumulator -= step;
            steps += 1;
        }
        // Prevent the accumulator from growing without bound when frames are
        // consistently slower than the 10-step catch-up budget.
        self.accumulator = self.accumulator.min(10.0 * step);
    }

    fn render(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let (w, h) = renderer.size();
        if w == 0 || h == 0 {
            return;
        }
        let screen = Vec2::new(w as f32, h as f32);
        let sens = self.settings.sens;
        self.input.mouse_ndc = (Vec2::new(self.mouse.x * 2.0 - 1.0, 1.0 - self.mouse.y * 2.0)
            * sens)
            .clamp(Vec2::splat(-1.4), Vec2::splat(1.4));

        self.scene.clear();
        self.scene.camera.aspect = screen.x / screen.y;
        render::build(&self.world, &mut self.scene, screen);
        self.scene.cursor = Some(self.mouse);

        if self.title {
            render::title_overlay(&mut self.scene, screen.x / screen.y, self.app_time);
        }

        if self.paused {
            render::pause_overlay(&mut self.scene, screen.x / screen.y, self.pause_sel);
        }

        // Draw last so title/pause HUD clears don't wipe the debug readout.
        if self.show_fps {
            let n = self.frame_count.max(1);
            let (work, total) = self.frame_samples[..n]
                .iter()
                .fold((0.0f32, 0.0f32), |(w, t), (w1, t1)| (w + w1, t + t1));
            let (work, total) = (work / n as f32, total / n as f32);
            // FPS reflects the actual presented rate (vsync-capped), while
            // RENDER shows the true cost of the frame.
            let fps = if total > 0.0 { 1.0 / total } else { 0.0 };
            render::fps_overlay(
                &mut self.scene,
                fps,
                work * 1000.0,
                total * 1000.0,
                screen.x / screen.y,
            );
        }

        match renderer.render(&self.scene) {
            RenderStatus::Suboptimal | RenderStatus::Lost | RenderStatus::Outdated => {
                let (w, h) = renderer.size();
                renderer.resize(w, h);
            }
            _ => {}
        }
    }

    fn on_key(
        &mut self,
        event_loop: &ActiveEventLoop,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
    ) {
        let pressed = state == ElementState::Pressed;
        match code {
            KeyCode::KeyA | KeyCode::ArrowLeft => {
                self.input.left = pressed;
                self.key_left = pressed;
            }
            KeyCode::KeyD | KeyCode::ArrowRight => {
                self.input.right = pressed;
                self.key_right = pressed;
            }
            KeyCode::KeyW | KeyCode::ArrowUp => {
                if pressed && self.paused {
                    self.pause_sel = 0;
                }
                self.input.up = pressed;
                self.key_up = pressed;
                self.jump_up = pressed;
                self.input.jump = self.jump_up || self.jump_space;
            }
            KeyCode::KeyS | KeyCode::ArrowDown => {
                if pressed && self.paused {
                    self.pause_sel = 1;
                }
                self.input.down = pressed;
                self.key_down = pressed;
            }
            KeyCode::Space => {
                self.jump_space = pressed;
                self.input.jump = self.jump_up || self.jump_space;
            }
            _ => {}
        }
        if pressed && !repeat {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter if self.title => {
                    self.title = false;
                    self.last = Instant::now();
                    self.audio.play(Sfx::Click);
                }
                KeyCode::Enter | KeyCode::NumpadEnter if self.paused => {
                    if self.pause_sel == 0 {
                        self.paused = false;
                    } else {
                        event_loop.exit();
                    }
                    self.audio.play(Sfx::Click);
                }
                KeyCode::KeyE => self.input.switch = 1,
                KeyCode::KeyQ => self.input.switch = -1,
                KeyCode::Digit1 => self.input.select = 0,
                KeyCode::Digit2 => self.input.select = 1,
                KeyCode::Digit3 => self.input.select = 2,
                KeyCode::Digit4 => self.input.select = 3,
                KeyCode::F1 => self.show_fps = !self.show_fps,
                KeyCode::F2 => {
                    // Toggling off is silent; toggling on gives a click.
                    if self.audio.toggle_sfx() {
                        self.audio.play(Sfx::Click);
                    }
                }
                KeyCode::F3 => {
                    self.audio.toggle_music();
                    self.audio.play(Sfx::Click);
                }
                KeyCode::F6 => {
                    self.audio.set_volume(self.audio.volume() - 0.1);
                    self.persist();
                }
                KeyCode::F7 => {
                    self.audio.set_volume(self.audio.volume() + 0.1);
                    self.persist();
                }
                KeyCode::F8 => {
                    self.settings.sens = (self.settings.sens - 0.15).max(0.3);
                    self.persist();
                }
                KeyCode::F9 => {
                    self.settings.sens = (self.settings.sens + 0.15).min(2.5);
                    self.persist();
                }
                KeyCode::KeyR => self.input.restart = true,
                KeyCode::KeyP | KeyCode::Escape if !self.title => {
                    // Esc is the default action: it resumes when paused.
                    self.paused = !self.paused;
                    self.pause_sel = 0;
                    self.audio.play(Sfx::Click);
                }
                KeyCode::F11 => {
                    if let Some(w) = &self.window {
                        let full = w.fullscreen().is_some();
                        w.set_fullscreen(if full {
                            None
                        } else {
                            Some(winit::window::Fullscreen::Borderless(None))
                        });
                    }
                }
                _ => {}
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(format!("ABUSE 3D - {}", self.world.level.name))
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        window.set_cursor_visible(false);
        let renderer = Renderer::new_windowed(window.clone(), event_loop.owned_display_handle());
        let (w, h) = renderer.size();
        self.scene = Scene::new(w as f32 / h.max(1) as f32);
        self.window = Some(window);
        self.renderer = Some(renderer);
        self.last = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                let t0 = Instant::now();
                self.update();
                self.render();
                // F1 readout: the frame's real cost, minus the vsync wait
                // that surface acquisition spent blocking.
                let wait = self
                    .renderer
                    .as_ref()
                    .map(|r| r.last_vsync_wait())
                    .unwrap_or_default();
                let total = t0.elapsed().as_secs_f32();
                let work = (total - wait.as_secs_f32()).max(0.0);
                if total > 0.0 && total < 1.0 {
                    self.frame_samples[self.frame_next] = (work, total);
                    self.frame_next = (self.frame_next + 1) % self.frame_samples.len();
                    self.frame_count = (self.frame_count + 1).min(self.frame_samples.len());
                }
                if self.quit {
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let screen = self.screen();
                if screen.x > 0.0 && screen.y > 0.0 {
                    self.mouse =
                        Vec2::new(position.x as f32 / screen.x, position.y as f32 / screen.y);
                }
                // Hovering a pause-menu row highlights it.
                if self.paused {
                    for i in 0..2 {
                        if point_in_rect(self.mouse, render::pause_item_rect(i)) {
                            self.pause_sel = i;
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        if pressed && self.title {
                            // Clicking also deploys, like Enter.
                            self.title = false;
                            self.last = Instant::now();
                            self.audio.play(Sfx::Click);
                        } else if pressed && self.paused {
                            // Click a pause-menu row: Resume or Quit.
                            if point_in_rect(self.mouse, render::pause_item_rect(0)) {
                                self.paused = false;
                                self.audio.play(Sfx::Click);
                            } else if point_in_rect(self.mouse, render::pause_item_rect(1)) {
                                self.quit = true;
                                self.audio.play(Sfx::Click);
                            }
                        } else {
                            self.input.fire = pressed;
                            self.mouse_fire = pressed;
                        }
                    }
                    MouseButton::Right => {
                        self.input.alt = pressed;
                        self.mouse_alt = pressed;
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if d.abs() > 0.1 {
                    self.input.switch = if d > 0.0 { 1 } else { -1 };
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.on_key(event_loop, code, event.state, is_synthetic || event.repeat);
                }
            }
            WindowEvent::Focused(false) => {
                self.input.left = false;
                self.input.right = false;
                self.input.up = false;
                self.input.down = false;
                self.input.jump = false;
                self.input.fire = false;
                self.input.alt = false;
                self.key_left = false;
                self.key_right = false;
                self.key_up = false;
                self.key_down = false;
                self.mouse_fire = false;
                self.mouse_alt = false;
                self.jump_up = false;
                self.jump_space = false;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}
