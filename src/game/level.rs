use glam::Vec2;

pub const TILE: f32 = 1.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TileKind {
    Empty,
    Solid,
    Platform,
    Hazard,
    Exit,
    Decor,
    Ladder,
    Door,
}

#[derive(Clone, Copy, Debug)]
pub struct Tile {
    pub kind: TileKind,
    pub mat: u8,
}

impl Tile {
    pub const EMPTY: Tile = Tile {
        kind: TileKind::Empty,
        mat: 0,
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpawnKind {
    Player,
    Enemy,
    Flyer,
    Turret,
    Brute,
    Boss,
    Checkpoint,
    Health,
    Ammo,
    Light,
}

#[derive(Clone)]
pub struct Level {
    pub name: String,
    pub w: usize,
    pub h: usize,
    tiles: Vec<Tile>,
    pub spawns: Vec<(SpawnKind, Vec2)>,
    /// Door cells in row/column space as authored.
    pub doors: Vec<(i32, i32)>,
}

fn parse_char(c: char) -> (Tile, Option<SpawnKind>) {
    let solid = |mat: u8| {
        (
            Tile {
                kind: TileKind::Solid,
                mat,
            },
            None,
        )
    };
    match c {
        '#' => solid(0),
        '%' => solid(1),
        'C' => solid(2),
        '=' => solid(3),
        '-' => (
            Tile {
                kind: TileKind::Platform,
                mat: 3,
            },
            None,
        ),
        '^' => (
            Tile {
                kind: TileKind::Hazard,
                mat: 4,
            },
            None,
        ),
        'X' => (
            Tile {
                kind: TileKind::Exit,
                mat: 7,
            },
            None,
        ),
        '|' => (
            Tile {
                kind: TileKind::Decor,
                mat: 6,
            },
            None,
        ),
        'T' => (
            Tile {
                kind: TileKind::Decor,
                mat: 9,
            },
            None,
        ),
        'B' => (
            Tile {
                kind: TileKind::Decor,
                mat: 8,
            },
            None,
        ),
        'o' => (
            Tile {
                kind: TileKind::Decor,
                mat: 7,
            },
            Some(SpawnKind::Light),
        ),
        'P' => (Tile::EMPTY, Some(SpawnKind::Player)),
        'a' => (Tile::EMPTY, Some(SpawnKind::Enemy)),
        'f' => (Tile::EMPTY, Some(SpawnKind::Flyer)),
        'u' => (Tile::EMPTY, Some(SpawnKind::Turret)),
        'r' => (Tile::EMPTY, Some(SpawnKind::Brute)),
        'K' => (Tile::EMPTY, Some(SpawnKind::Boss)),
        'c' => (
            Tile {
                kind: TileKind::Decor,
                mat: 7,
            },
            Some(SpawnKind::Checkpoint),
        ),
        'H' => (
            Tile {
                kind: TileKind::Ladder,
                mat: 3,
            },
            None,
        ),
        'D' => (
            Tile {
                kind: TileKind::Door,
                mat: 9,
            },
            None,
        ),
        'h' => (Tile::EMPTY, Some(SpawnKind::Health)),
        'm' => (Tile::EMPTY, Some(SpawnKind::Ammo)),
        _ => (Tile::EMPTY, None),
    }
}

fn cell_bounds_wh(_w: usize, h: usize, cx: i32, cy: i32) -> (Vec2, Vec2) {
    let y0 = (h as i32 - 1 - cy) as f32;
    (
        Vec2::new(cx as f32, y0),
        Vec2::new(cx as f32 + TILE, y0 + TILE),
    )
}

impl Level {
    pub fn from_ascii(name: &str, src: &str) -> Self {
        let rows: Vec<&str> = src
            .lines()
            .filter(|l| !l.trim_start().starts_with(';'))
            .collect();
        let h = rows.len().max(1);
        let w = rows
            .iter()
            .map(|r| r.chars().count())
            .max()
            .unwrap_or(0)
            .max(1);
        let mut tiles = vec![Tile::EMPTY; w * h];
        let mut spawns = Vec::new();
        let mut doors = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                // Seal the level with a one-tile border before collecting
                // spawns/doors so border cells can't create phantom entities.
                let border = r == 0 || c == 0 || r == h - 1 || c == w - 1;
                let (tile, spawn) = if border {
                    (
                        Tile {
                            kind: TileKind::Solid,
                            mat: 0,
                        },
                        None,
                    )
                } else {
                    parse_char(ch)
                };
                if tile.kind == TileKind::Door {
                    doors.push((c as i32, r as i32));
                }
                tiles[c + r * w] = tile;
                if let Some(s) = spawn {
                    let (min, _) = cell_bounds_wh(w, h, c as i32, r as i32);
                    let pos = match s {
                        SpawnKind::Player
                        | SpawnKind::Enemy
                        | SpawnKind::Flyer
                        | SpawnKind::Turret
                        | SpawnKind::Brute
                        | SpawnKind::Boss => Vec2::new(min.x + 0.5, min.y),
                        _ => Vec2::new(min.x + 0.5, min.y + 0.5),
                    };
                    spawns.push((s, pos));
                }
            }
        }
        Self {
            name: name.to_string(),
            w,
            h,
            tiles,
            spawns,
            doors,
        }
    }

    pub fn set_kind(&mut self, c: i32, r: i32, kind: TileKind) {
        if c >= 0 && r >= 0 && (c as usize) < self.w && (r as usize) < self.h {
            self.tiles[c as usize + r as usize * self.w].kind = kind;
        }
    }

    /// Does an AABB overlap any cell for which `pred` returns true?
    pub fn rect_overlaps_kind(
        &self,
        min: Vec2,
        max: Vec2,
        pred: impl Fn(TileKind) -> bool,
    ) -> bool {
        let mut hit = false;
        self.cells_in_rect(min, max, |c, r| {
            if pred(self.kind_at(c, r)) {
                hit = true;
                false
            } else {
                true
            }
        });
        hit
    }

    pub fn world_to_cell(&self, p: Vec2) -> (i32, i32) {
        (p.x.floor() as i32, self.h as i32 - 1 - p.y.floor() as i32)
    }

    pub fn cell_bounds(&self, cx: i32, cy: i32) -> (Vec2, Vec2) {
        cell_bounds_wh(self.w, self.h, cx, cy)
    }

    pub fn tile_at(&self, cx: i32, cy: i32) -> Tile {
        if cx < 0 || cy < 0 || cx >= self.w as i32 || cy >= self.h as i32 {
            return Tile {
                kind: TileKind::Solid,
                mat: 0,
            };
        }
        self.tiles[cx as usize + cy as usize * self.w]
    }

    pub fn kind_at(&self, cx: i32, cy: i32) -> TileKind {
        self.tile_at(cx, cy).kind
    }

    /// True for tiles that block movement and projectiles. Closed doors are
    /// solid walls until they open (at which point they become `Empty`).
    pub fn is_solid(&self, cx: i32, cy: i32) -> bool {
        matches!(self.kind_at(cx, cy), TileKind::Solid | TileKind::Door)
    }

    pub fn is_platform(&self, cx: i32, cy: i32) -> bool {
        self.kind_at(cx, cy) == TileKind::Platform
    }

    pub fn is_hazard(&self, cx: i32, cy: i32) -> bool {
        self.kind_at(cx, cy) == TileKind::Hazard
    }

    pub fn is_exit(&self, cx: i32, cy: i32) -> bool {
        self.kind_at(cx, cy) == TileKind::Exit
    }

    /// Iterate the cells overlapped by an AABB (with a small inward epsilon).
    pub fn cells_in_rect(&self, min: Vec2, max: Vec2, mut f: impl FnMut(i32, i32) -> bool) {
        let c0 = min.x.floor() as i32;
        let c1 = (max.x - 1e-4).floor() as i32;
        let r1 = self.world_to_cell(min).1;
        let r0 = self.world_to_cell(max - Vec2::new(0.0, 1e-4)).1;
        for r in r0..=r1 {
            for c in c0..=c1 {
                if !f(c, r) {
                    return;
                }
            }
        }
    }

    pub fn rect_overlaps_solid(&self, min: Vec2, max: Vec2) -> bool {
        let mut hit = false;
        self.cells_in_rect(min, max, |c, r| {
            if self.is_solid(c, r) {
                hit = true;
                false
            } else {
                true
            }
        });
        hit
    }

    pub fn rect_overlaps_hazard(&self, min: Vec2, max: Vec2) -> bool {
        let mut hit = false;
        self.cells_in_rect(min, max, |c, r| {
            if self.is_hazard(c, r) {
                hit = true;
                false
            } else {
                true
            }
        });
        hit
    }

    pub fn rect_overlaps_exit(&self, min: Vec2, max: Vec2) -> bool {
        let mut hit = false;
        self.cells_in_rect(min, max, |c, r| {
            if self.is_exit(c, r) {
                hit = true;
                false
            } else {
                true
            }
        });
        hit
    }

    /// True when nothing solid blocks the segment between two world points.
    pub fn line_of_sight(&self, a: Vec2, b: Vec2) -> bool {
        let d = b - a;
        let len = d.length();
        if len < 1e-4 {
            return true;
        }
        let steps = (len / 0.1).ceil() as i32;
        for i in 1..steps {
            let p = a + d * (i as f32 / steps as f32);
            let (c, r) = self.world_to_cell(p);
            if self.is_solid(c, r) {
                return false;
            }
        }
        true
    }

    pub fn find_spawn(&self, kind: SpawnKind) -> Option<Vec2> {
        self.spawns
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, p)| *p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_borders() {
        let l = Level::from_ascii("t", "....\n.P..\n....");
        assert_eq!((l.w, l.h), (4, 3));
        assert!(l.is_solid(0, 1));
        assert_eq!(l.find_spawn(SpawnKind::Player), Some(Vec2::new(1.5, 1.0)));
    }

    #[test]
    fn coordinate_round_trip() {
        let l = Level::from_ascii("t", "....\n....\n....");
        for (c, r) in [(0, 0), (1, 1), (3, 2)] {
            let (min, max) = l.cell_bounds(c, r);
            assert_eq!(l.world_to_cell((min + max) * 0.5), (c, r));
        }
    }

    #[test]
    fn los_blocks_on_wall() {
        let l = Level::from_ascii("t", "..\n..\n..\n..\n#.");
        // Wall occupies the bottom-left cell.
        let (min, max) = l.cell_bounds(0, 4);
        assert!(!l.line_of_sight(
            Vec2::new(min.x + 0.5, min.y + 0.5),
            Vec2::new(max.x + 2.0, min.y + 0.5)
        ));
    }
}
