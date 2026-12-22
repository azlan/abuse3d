#!/usr/bin/env python3
"""Paints the ASCII levels used by abuse3d.

Legend (see src/game/level.rs):
  #  metal wall      %  rusted wall     C  concrete
  =  floor block    -  one-way platform
  ^  hazard/spikes  X  exit            o  ceiling light
  |  foreground pipe T  console        B  background machinery
  H  ladder         D  security door
  P  player spawn   a  walker spawn    f  flying drone
  u  turret         r  brute           K  boss
  c  checkpoint     h  health          m  ammo
"""
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "assets"


class Grid:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.g = [[' '] * w for _ in range(h)]

    def rect(self, c0, r0, c1, r1, ch):
        for r in range(max(0, r0), min(self.h, r1 + 1)):
            for c in range(max(0, c0), min(self.w, c1 + 1)):
                self.g[r][c] = ch

    def hline(self, c0, c1, r, ch):
        self.rect(c0, r, c1, r, ch)

    def vline(self, c, r0, r1, ch):
        self.rect(c, r0, c, r1, ch)

    def put(self, c, r, ch):
        assert 0 <= c < self.w and 0 <= r < self.h, f"out of bounds {(c, r)}"
        cur = self.g[r][c]
        if ch in "PafhmcurKc" and cur != ' ':
            raise SystemExit(f"spawn {ch!r} at {(c, r)} overlaps {cur!r}")
        self.g[r][c] = ch

    def rows(self):
        return [''.join(row).rstrip() for row in self.g]

    def save(self, name):
        (OUT / name).write_text('\n'.join(self.rows()) + '\n')
        print(f"wrote {OUT/name} ({self.w}x{self.h})")


# ---------------------------------------------------------------------------
# Sector 01 - docking wing
# ---------------------------------------------------------------------------
def level01():
    m = Grid(76, 26)
    m.rect(0, 23, 75, 25, '#')
    for c in range(2, 74, 7):
        m.put(c, 23, '=')
    m.rect(37, 22, 40, 22, '^')

    # start corridor
    m.hline(2, 12, 18, '#')
    m.vline(13, 18, 18, '#')
    m.put(5, 22, 'T')

    # main hall catwalks
    for c0, c1, r in [(20, 26, 21), (27, 33, 19), (34, 40, 17), (41, 47, 15), (44, 50, 13)]:
        m.hline(c0, c1, r, '-')

    # upper corridor
    m.hline(10, 60, 8, '#')
    m.rect(52, 8, 58, 8, ' ')
    m.hline(10, 60, 1, '#')

    # exit chamber with a security door
    m.rect(10, 3, 14, 7, '#')
    m.rect(11, 4, 13, 7, ' ')   # open down to floor level so the exit is walk-in
    m.vline(14, 6, 7, 'D')
    m.vline(12, 5, 7, 'X')

    m.vline(30, 2, 5, '%')
    m.vline(42, 2, 5, '%')
    m.hline(24, 27, 5, '-')
    m.hline(46, 49, 5, '-')

    # right shaft: platforms + a long ladder
    m.vline(51, 2, 22, '%')
    m.vline(59, 2, 22, '%')
    for r in range(21, 8, -2):
        m.hline(52, 58, r, '-')
    m.rect(51, 20, 51, 22, ' ')
    m.rect(51, 6, 51, 7, ' ')
    m.rect(59, 20, 59, 22, ' ')
    m.vline(55, 9, 22, 'H')
    m.put(14, 22, 'c')          # checkpoint before the main hall
    m.put(58, 7, 'u')           # turret watching the upper corridor exit
    m.put(66, 22, 'r')          # brute guarding the right room floor

    # right room
    m.rect(60, 9, 74, 22, ' ')
    for i, r in enumerate(range(21, 10, -2)):
        if i % 2 == 0:
            m.hline(62, 67, r, '-')
        else:
            m.hline(68, 73, r, '-')
    m.vline(61, 9, 12, '%')

    # dressing
    for c, r in [(6, 18), (18, 17), (26, 16), (34, 14), (42, 10), (50, 6), (22, 4),
                 (38, 3), (56, 20), (63, 10), (70, 16)]:
        m.put(c, r, 'o')
    for c, r in [(16, 22), (48, 22), (57, 22), (15, 7), (45, 7), (61, 21)]:
        m.put(c, r, '|')
    for c, r in [(24, 22), (39, 21), (47, 18), (20, 9), (33, 7), (66, 20)]:
        m.put(c, r, 'B')
    for c, r in [(52, 22), (28, 21), (72, 20)]:
        m.put(c, r, 'T')

    # entities
    m.put(9, 22, 'P')
    for c, r in [(22, 22), (44, 22), (24, 20), (30, 18), (37, 16), (44, 14), (20, 7),
                 (36, 7), (68, 22), (66, 12)]:
        m.put(c, r, 'a')
    for c, r in [(32, 11), (45, 9), (63, 16), (25, 4)]:
        m.put(c, r, 'f')
    for c, r in [(35, 22), (46, 12), (18, 7), (57, 20), (70, 14)]:
        m.put(c, r, 'h')
    for c, r in [(23, 20), (31, 18), (38, 16), (53, 18), (28, 7), (64, 20), (72, 22)]:
        m.put(c, r, 'm')
    m.save("level01.txt")


# ---------------------------------------------------------------------------
# Sector 02 - reactor core
# ---------------------------------------------------------------------------
def level02():
    m = Grid(62, 30)
    m.rect(0, 27, 61, 29, '#')
    for c in range(2, 60, 6):
        m.put(c, 27, '=')

    # entry corridor and bulkhead doors
    m.hline(2, 10, 22, '#')
    m.vline(11, 23, 26, 'D')
    m.put(4, 26, 'P')
    m.put(6, 26, 'T')

    # reactor chamber shell
    m.vline(15, 4, 26, '%')
    m.vline(45, 4, 26, '%')
    m.hline(15, 45, 3, '#')
    m.vline(15, 23, 26, 'D')          # chamber entrance
    m.vline(45, 23, 26, 'D')          # lower side door

    # reactor core
    m.rect(28, 8, 32, 24, '%')
    m.rect(29, 12, 31, 20, '^')
    m.hline(24, 27, 10, '-')
    m.hline(33, 36, 10, '-')

    # left catwalk tower
    for r in (22, 18, 14, 10):
        m.hline(16, 24, r, '-')
    m.vline(22, 10, 26, 'H')

    # right catwalk tower
    for r in (20, 16, 12, 8):
        m.hline(36, 44, r, '-')
    m.vline(38, 8, 26, 'H')

    # exit ledge and chamber
    m.hline(40, 46, 7, '-')
    m.rect(45, 5, 45, 6, ' ')
    m.vline(46, 5, 6, 'D')
    m.rect(47, 3, 53, 9, '#')
    m.rect(48, 5, 52, 7, ' ')
    m.rect(47, 5, 47, 6, ' ')
    m.put(50, 6, 'X')
    m.put(50, 7, 'X')
    m.put(18, 26, 'c')          # checkpoint inside the reactor chamber

    # side room on the right
    m.rect(46, 10, 60, 26, ' ')
    m.hline(46, 60, 9, '#')
    m.hline(48, 58, 21, '-')
    m.vline(58, 10, 26, 'H')
    m.hline(49, 58, 16, '-')

    # dressing
    for c, r in [(18, 21), (19, 12), (38, 19), (41, 11), (26, 26), (34, 26), (30, 4),
                 (49, 20), (56, 14), (8, 21), (58, 24), (24, 17), (42, 20)]:
        m.put(c, r, 'o')
    for c, r in [(14, 26), (36, 26), (57, 12), (12, 8)]:
        m.put(c, r, '|')
    for c, r in [(21, 26), (35, 12), (42, 22), (23, 6), (52, 24)]:
        m.put(c, r, 'B')
    for c, r in [(8, 26), (20, 20), (41, 14), (54, 25)]:
        m.put(c, r, 'T')

    # entities
    for c, r in [(20, 26), (40, 26), (18, 17), (20, 13), (18, 9), (40, 19), (40, 15),
                 (40, 11), (42, 6), (52, 26), (50, 20)]:
        m.put(c, r, 'a')
    for c, r in [(26, 12), (34, 18), (30, 6), (54, 14)]:
        m.put(c, r, 'f')
    for c, r in [(24, 21), (43, 6), (55, 26), (18, 13)]:
        m.put(c, r, 'h')
    m.put(54, 15, 'u')          # turret covering the side-room catwalk
    m.put(33, 26, 'r')          # brute patrolling the reactor floor
    for c, r in [(17, 13), (44, 11), (51, 20), (56, 15), (16, 21)]:
        m.put(c, r, 'm')
    m.save("level02.txt")


# ---------------------------------------------------------------------------
# Sector 03 - hive gate (boss arena)
# ---------------------------------------------------------------------------
def level03():
    m = Grid(56, 22)
    m.rect(0, 19, 55, 21, '#')
    for c in range(2, 54, 6):
        m.put(c, 19, '=')
    m.hline(0, 55, 1, '#')

    # entry corridor with bulkhead door and checkpoint
    m.put(3, 18, 'P')
    m.put(6, 18, 'c')
    m.put(5, 18, 'T')
    m.vline(10, 16, 18, 'D')

    # arena shell
    m.vline(11, 2, 18, '%')
    m.vline(51, 2, 18, '%')
    m.hline(11, 51, 2, '#')
    m.vline(51, 16, 18, 'D')    # exit door on the arena floor
    m.put(12, 18, 'c')          # checkpoint before the boss

    # exit chamber beyond the arena
    m.put(53, 17, 'X')
    m.put(53, 18, 'X')

    # catwalks and a central ladder
    m.hline(14, 20, 15, '-')
    m.hline(22, 28, 12, '-')
    m.hline(30, 36, 9, '-')
    m.hline(38, 44, 12, '-')
    m.hline(46, 50, 15, '-')
    m.vline(21, 9, 18, 'H')

    # dressing
    for c, r in [(8, 17), (18, 3), (26, 3), (34, 3), (42, 3), (48, 3), (16, 18),
                 (49, 18), (24, 18), (38, 18)]:
        m.put(c, r, 'o')
    for c, r in [(14, 18), (47, 18), (29, 8), (52, 18)]:
        m.put(c, r, '|')
    for c, r in [(20, 18), (41, 18), (33, 11)]:
        m.put(c, r, 'B')
    for c, r in [(4, 18), (47, 12)]:
        m.put(c, r, 'T')

    # entities: boss at the far end, turrets on the catwalks, escorts
    m.put(44, 18, 'K')
    m.put(25, 11, 'u')
    m.put(33, 8, 'u')
    for c, r in [(18, 18), (36, 18)]:
        m.put(c, r, 'a')
    for c, r in [(24, 6), (40, 6)]:
        m.put(c, r, 'f')
    for c, r in [(16, 14), (40, 18), (28, 8)]:
        m.put(c, r, 'h')
    for c, r in [(19, 14), (43, 11), (31, 8), (49, 14)]:
        m.put(c, r, 'm')
    m.save("level03.txt")


if __name__ == "__main__":
    level01()
    level02()
    level03()
