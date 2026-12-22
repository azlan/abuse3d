/// Deterministic xorshift RNG so effects and AI stay reproducible in tests.
#[derive(Clone, Debug)]
pub struct Rng(pub u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    pub fn f32(&mut self) -> f32 {
        (self.next_u32() & 0xffffff) as f32 / 0xffffff as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }

    pub fn signed(&mut self) -> f32 {
        self.range(-1.0, 1.0)
    }
}
