use glam::Vec2;

#[derive(Clone, Copy, Debug)]
pub struct InputState {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub jump: bool,
    pub fire: bool,
    pub alt: bool,
    /// Mouse position in normalized device coordinates (-1..1, y up).
    pub mouse_ndc: Vec2,
    /// +1 next weapon, -1 previous weapon.
    pub switch: i32,
    /// Direct weapon selection (-1 = none).
    pub select: i32,
    pub restart: bool,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            left: false,
            right: false,
            up: false,
            down: false,
            jump: false,
            fire: false,
            alt: false,
            mouse_ndc: Vec2::ZERO,
            switch: 0,
            select: -1,
            restart: false,
        }
    }
}
