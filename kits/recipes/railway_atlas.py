"""The shared atlas of the railway kit (kits/railway.md): one 2048 px base colour page and its roughness and
metalness, painted with numpy.

Railhead looks down from 70 m and farther, where a pixel is 4 cm and more. So the cells hold what reads from there:
courses, boards, panes and patches of wear, drawn a little larger than life, and no relief map. Bricks, slates and
boards follow the kit standard's rules for masonry and roofs: level courses, shifted joints, small colour differences,
and on roofs the shadow under each course as the strong line.

``CELLS`` are surfaces that repeat every ``metres``; ``DECALS`` are pictures a quad shows once (windows, doors, a
coach's side); ``PAINTS`` are plain colours. Every cell also has a swatch of its mean colour, which the coarse levels
use, so they need no repeats and never bleed into a neighbour.
"""

import numpy as np

EDGE = 2048
GUTTER = 16  # on every side of a cell, filled with the cell's own repeat

# name: x, y, width, height in pixels from the top left, the metres it repeats at, roughness.
CELLS = {
    "brick": (0, 0, 512, 512, 8.0, 0.9),
    "stone": (512, 0, 512, 512, 8.0, 0.88),
    "rubble": (1024, 0, 512, 512, 8.0, 0.92),
    "lime": (1536, 0, 512, 512, 8.0, 0.9),
    "slate": (0, 512, 512, 512, 8.0, 0.62),
    "tile": (512, 512, 512, 512, 8.0, 0.82),
    "thatch": (1024, 512, 512, 512, 8.0, 0.97),
    "planks": (1536, 512, 512, 512, 6.0, 0.88),
    "tarred": (0, 1024, 512, 512, 6.0, 0.8),
    "gravel": (512, 1024, 512, 512, 8.0, 0.97),
    "coal": (0, 1536, 256, 256, 4.0, 0.85),
    "ore": (256, 1536, 256, 256, 4.0, 0.95),
    "conifer": (512, 1536, 256, 256, 6.0, 0.95),
    "leaf": (768, 1536, 256, 256, 6.0, 0.95),
    "bark": (0, 1792, 256, 256, 4.0, 0.95),
    "lumber": (256, 1792, 256, 256, 3.0, 0.85),
    "flags": (512, 1792, 256, 256, 5.0, 0.9),
    "canvas": (768, 1792, 256, 256, 5.0, 0.92),
}
# name: x, y, width, height in pixels, roughness.
DECALS = {
    "window": (1024, 1024, 256, 256, 0.35),
    "arched": (1280, 1024, 256, 256, 0.4),
    "lancet": (1024, 1280, 256, 256, 0.4),
    "door": (1280, 1280, 256, 256, 0.7),
    "gate": (1536, 1024, 256, 256, 0.85),
    "wheel": (1792, 1024, 256, 256, 0.6),
    "clock": (1536, 1280, 128, 128, 0.5),
    "log-end": (1664, 1280, 128, 128, 0.9),
    "smoke-door": (1536, 1408, 128, 128, 0.5),
    "furnace": (1664, 1408, 128, 128, 0.6),
    "track": (1792, 1280, 256, 256, 0.9),
    "coach": (1024, 1536, 512, 256, 0.35),
    "coach-end": (1536, 1536, 256, 256, 0.4),
    "van-door": (1792, 1536, 256, 256, 0.85),
    "shop": (1024, 1792, 256, 256, 0.45),
    "cottage": (1280, 1792, 256, 256, 0.45),
}
SWATCHES = (1536, 1792, 32, 16)  # x, y, patch edge, patches in a row
# name: sRGB, roughness, metalness.
PAINTS = {
    "livery": (0x2C5A3A, 0.42, 0.0),
    "livery-dark": (0x1D3D28, 0.45, 0.0),
    "red": (0x9E3226, 0.5, 0.0),
    "maroon": (0x74292B, 0.42, 0.0),
    "cream": (0xE6D8B4, 0.6, 0.0),
    "white": (0xE9E6DC, 0.7, 0.0),
    "black": (0x24262A, 0.5, 0.0),
    "iron": (0x43474B, 0.55, 0.3),
    "rail": (0x9AA0A3, 0.35, 0.6),
    "rail-side": (0x5C4E45, 0.8, 0.0),
    "steel": (0xB5BABD, 0.3, 0.7),
    "brass": (0xD0A345, 0.3, 0.75),
    "copper": (0xB9693D, 0.35, 0.7),
    "glass": (0x35444E, 0.2, 0.0),
    "oak": (0x7A5735, 0.75, 0.0),
    "dark-oak": (0x4E3823, 0.8, 0.0),
    "sleeper": (0x5E4B3A, 0.95, 0.0),
    "ballast": (0x9A9284, 0.97, 0.0),
    "coping": (0xC9BFA8, 0.85, 0.0),
    "lead": (0x8B9196, 0.6, 0.0),
    "rust": (0x8A4B31, 0.9, 0.0),
    "bridge-red": (0x8A3F33, 0.6, 0.1),
    "bridge-green": (0x5E7568, 0.6, 0.1),
    "soot": (0x2C2927, 0.95, 0.0),
    "lamp": (0xF6DF9C, 0.4, 0.0),
    "skin": (0xC99873, 0.8, 0.0),
    "cloth-blue": (0x36486A, 0.9, 0.0),
    "cloth-brown": (0x6A4E37, 0.9, 0.0),
    "hedge": (0x4E6A30, 0.95, 0.0),
    "pot": (0xB5623F, 0.85, 0.0),
    "water": (0x4C6A70, 0.15, 0.0),
    "glow": (0xE8772E, 0.8, 0.0),
    "slag": (0x6B625C, 0.95, 0.0),
    "danger-light": (0xE8432C, 0.4, 0.0),
    "clear-light": (0x4FC46E, 0.4, 0.0),
}

C = {}


def use_common(namespace):
    C.update({name: namespace[name] for name in ("periodic_noise",)})


def rgb(value):
    return np.array([(value >> shift & 255) / 255 for shift in (16, 8, 0)])


def noise(size, cells, seed, octaves=3, stretch=(1, 1)):
    total, weight, amp = np.zeros((size, size)), 0.0, 1.0
    for octave in range(octaves):
        c = cells * 2**octave
        total += amp * C["periodic_noise"](size, (max(1, int(c * stretch[0])), max(1, int(c * stretch[1]))), seed + octave)
        weight += amp
        amp *= 0.5
    return total / weight


def tinted(shape, value):
    return np.ones(shape + (1,)) * rgb(value)


def grid(size):
    """Pixel centres in [0, 1), x to the right and y down."""
    t = (np.arange(size) + 0.5) / size
    return np.meshgrid(t, t)


def pick(palette, values):
    """A colour between the palette's for every value in [0, 1]."""
    palette = np.array([rgb(value) for value in palette])
    at = np.clip(values, 0, 0.9999) * (len(palette) - 1)
    low = np.floor(at).astype(int)
    share = (at - low)[..., None]
    return palette[low] * (1 - share) + palette[low + 1] * share


def courses(size, columns, rows, palette, joint, seed, gap=0.09, wear=0.12, uneven=0.0):
    """Blocks in level courses, every other one shifted by half a block."""
    x, y = grid(size)
    if uneven:
        x = x + uneven * (noise(size, 6, seed + 50) - 0.5)
        y = y + uneven * (noise(size, 6, seed + 60) - 0.5)
    row = np.floor(y * rows).astype(int) % rows
    random = np.random.RandomState(seed)
    shift = 0.5 * (row % 2) + (random.rand(rows)[row] * 0.3 if uneven else 0)
    along = (x * columns + shift) % columns
    column = np.floor(along).astype(int) % columns
    tone = random.rand(rows, columns)[row, column]
    image = pick(palette, tone)
    fx, fy = along % 1, (y * rows) % 1
    aspect = columns / rows
    edge = np.minimum(np.minimum(fy, 1 - fy), np.minimum(fx, 1 - fx) / aspect)
    mortar = np.clip(1 - (edge - gap * 0.6) / (gap * 0.6), 0, 1)[..., None]
    image = image * (1 - mortar) + rgb(joint) * mortar
    # The upper edge of a block catches the light, the lower one is in shade.
    image *= (1 + 0.1 * np.clip(1 - fy / 0.3, 0, 1) - 0.12 * np.clip((fy - 0.75) / 0.25, 0, 1))[..., None]
    patch = noise(size, 3, seed + 7, 4)[..., None]
    return image * (1 - wear + 2 * wear * patch)


def roof(size, columns, rows, palette, seed, shadow=0.45, round_ends=False):
    """Overlapping courses: the strong line is the shadow under the course above."""
    x, y = grid(size)
    row = np.floor(y * rows).astype(int) % rows
    random = np.random.RandomState(seed)
    along = (x * columns + 0.5 * (row % 2)) % columns
    column = np.floor(along).astype(int) % columns
    image = pick(palette, random.rand(rows, columns)[row, column])
    fx, fy = along % 1, (y * rows) % 1
    side = np.clip(1 - np.minimum(fx, 1 - fx) / 0.07, 0, 1)
    image *= (1 - 0.16 * side)[..., None]
    if round_ends:
        image *= (0.88 + 0.24 * np.sin(np.pi * fx))[..., None]
    image *= (1 - shadow * np.clip(1 - fy / 0.28, 0, 1) + 0.1 * np.clip((fy - 0.6) / 0.4, 0, 1))[..., None]
    patch = noise(size, 3, seed + 7, 4)[..., None]
    return image * (0.86 + 0.28 * patch)


def boards(size, count, palette, seed, gap=0.06, joints=3):
    """Upright boards with grain, each with a butt joint somewhere."""
    x, y = grid(size)
    board = np.floor(x * count).astype(int) % count
    random = np.random.RandomState(seed)
    piece = np.floor((y + random.rand(count)[board]) * joints).astype(int) % joints
    image = pick(palette, random.rand(count, joints)[board, piece])
    grain = noise(size, 5, seed + 3, 4, stretch=(9, 1))
    image = image * (0.84 + 0.32 * grain)[..., None]
    fx = (x * count) % 1
    line = np.clip(1 - np.minimum(fx, 1 - fx) / gap, 0, 1)
    return image * (1 - 0.5 * line)[..., None]


def lumps(size, cells, palette, seed, contrast=1.0):
    """Loose stones or lumps: the nearest of jittered points, lit from above."""
    x, y = grid(size)
    random = np.random.RandomState(seed)
    offset, tone = random.rand(cells, cells, 2), random.rand(cells, cells)
    best, second = np.full((size, size), 9.0), np.full((size, size), 9.0)
    chosen, lit = np.zeros((size, size)), np.zeros((size, size))
    cx, cy = np.floor(x * cells).astype(int), np.floor(y * cells).astype(int)
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            i, j = (cx + dx) % cells, (cy + dy) % cells
            px, py = cx + dx + offset[j, i, 0], cy + dy + offset[j, i, 1]
            ex, ey = x * cells - px, y * cells - py
            far = np.hypot(ex, ey)
            nearer = far < best
            second = np.where(nearer, best, np.minimum(second, far))
            chosen, lit = np.where(nearer, tone[j, i], chosen), np.where(nearer, -ey - 0.4 * ex, lit)
            best = np.where(nearer, far, best)
    image = pick(palette, chosen)
    image *= (1 + 0.35 * contrast * np.clip(lit, -0.6, 0.6))[..., None]
    crack = np.clip(1 - (second - best) / 0.18, 0, 1)
    return image * (1 - 0.45 * contrast * crack)[..., None]


def leaves(size, palette, seed):
    clumps = noise(size, 5, seed, 2)
    dabs = noise(size, 26, seed + 9, 2)
    value = np.clip(0.5 + 1.5 * (clumps - 0.5) + 1.3 * (dabs - 0.5), 0, 1)
    return pick(palette, value)


def surface(name, size):
    if name == "brick":
        return courses(size, 10, 24, (0x8E4B3A, 0x9F5843, 0xAE6A50, 0x96523F), 0xB9A68F, 11, gap=0.075)
    if name == "stone":
        return courses(size, 7, 14, (0xB3A78F, 0xC2B79F, 0xBBAF98, 0xCBC1AB), 0x978C77, 21, gap=0.05, wear=0.1)
    if name == "rubble":
        return courses(size, 11, 16, (0x8F8674, 0xA79C86, 0x9A8C75, 0xB1A78F, 0x847B6C), 0x746B5C, 31, gap=0.1, uneven=0.03)
    if name == "lime":
        image = tinted((size, size), 0xE2D9C2)
        stain = noise(size, 3, 41, 5)
        image = image * (0.86 + 0.22 * stain)[..., None]
        bare = np.clip((noise(size, 5, 47, 3) - 0.68) / 0.06, 0, 1)[..., None]
        return image * (1 - 0.35 * bare) + rgb(0x9D8D74) * 0.35 * bare
    if name == "slate":
        return roof(size, 20, 20, (0x596471, 0x66717D, 0x5F6877, 0x737C86), 51)
    if name == "tile":
        return roof(size, 24, 18, (0x9B4B35, 0xAE5B40, 0xA35340, 0xBA6B4A), 61, round_ends=True)
    if name == "thatch":
        x, y = grid(size)
        image = pick((0x8F7B50, 0xA8935F, 0xB9A56F), noise(size, 6, 71, 4, stretch=(10, 1)))
        fy = (y * 4) % 1
        return image * (1 - 0.3 * np.clip(1 - fy / 0.2, 0, 1))[..., None]
    if name == "planks":
        return boards(size, 16, (0x8B6B47, 0x9C7B54, 0x7E6143, 0xA5865F), 81)
    if name == "tarred":
        return boards(size, 14, (0x3A342E, 0x453D35, 0x332E2A, 0x4D443A), 91)
    if name == "gravel":
        return lumps(size, 34, (0x9A917F, 0xAAA18E, 0x8E8674, 0xB5AC99), 101, 0.5)
    if name == "coal":
        return lumps(size, 13, (0x1B1B1E, 0x26262A, 0x333339, 0x1F1F23), 111, 1.5)
    if name == "ore":
        return lumps(size, 13, (0x7C3F2A, 0x934C31, 0xA55B3B, 0x6E3826), 121)
    if name == "conifer":
        return leaves(size, (0x20371F, 0x2F4E2B, 0x406236, 0x52743F), 131)
    if name == "leaf":
        return leaves(size, (0x36501F, 0x4D6A2B, 0x66833A, 0x809A4B), 141)
    if name == "bark":
        return pick((0x4B3827, 0x66503A, 0x7D6549), noise(size, 6, 151, 4, stretch=(1, 7)))
    if name == "lumber":
        return boards(size, 9, (0xCDAA6E, 0xDABB82, 0xC39D60, 0xE2C793), 161, joints=1)
    if name == "flags":
        return courses(size, 4, 6, (0xA9A08E, 0xB8AF9C, 0xB0A693), 0x8B8372, 171, gap=0.04)
    if name == "canvas":
        x, _ = grid(size)
        folds = 0.92 + 0.08 * np.sin(2 * np.pi * x * 5)
        return tinted((size, size), 0xBDB7A6) * (folds * (0.9 + 0.2 * noise(size, 4, 181)))[..., None]
    raise ValueError(name)


class Picture:
    """A decal in the making; coordinates run from 0 to 1, x to the right and y up."""

    def __init__(self, width, height, ground):
        self.pixels = np.ones((height, width, 3)) * rgb(ground)
        x = (np.arange(width) + 0.5) / width
        y = 1 - (np.arange(height) + 0.5) / height
        self.x, self.y = np.meshgrid(x, y)
        self.wide = width / height

    def fill(self, mask, color):
        color = rgb(color) if isinstance(color, int) else color
        self.pixels[mask] = color if np.ndim(color) == 1 else color[mask]

    def box(self, x0, y0, x1, y1, color):
        self.fill((self.x >= x0) & (self.x < x1) & (self.y >= y0) & (self.y < y1), color)

    def disc(self, x, y, radius, color, inner=0.0):
        far = np.hypot((self.x - x) * self.wide, self.y - y)
        self.fill((far <= radius) & (far >= inner), color)

    def pane(self, x0, y0, x1, y1, sky=0x8FA3AE, dark=0x2C3942):
        """Glass that mirrors a little sky in its upper half."""
        share = np.clip((self.y - y0) / (y1 - y0) - 0.35 + 0.25 * (self.x - x0) / (x1 - x0), 0, 1)[..., None]
        self.fill((self.x >= x0) & (self.x < x1) & (self.y >= y0) & (self.y < y1), rgb(dark) * (1 - 0.6 * share) + rgb(sky) * 0.6 * share)

    def bars(self, x0, y0, x1, y1, columns, rows, width, color):
        for i in range(1, columns):
            at = x0 + (x1 - x0) * i / columns
            self.box(at - width / 2, y0, at + width / 2, y1, color)
        for i in range(1, rows):
            at = y0 + (y1 - y0) * i / rows
            self.box(x0, at - width / 2, x1, at + width / 2, color)

    def boards(self, x0, y0, x1, y1, count, color, line):
        self.box(x0, y0, x1, y1, color)
        for i in range(1, count):
            at = x0 + (x1 - x0) * i / count
            self.box(at - 0.006, y0, at + 0.006, y1, line)


def decal(name, width, height):
    if name in ("window", "cottage"):
        p = Picture(width, height, 0xCFC4AC)  # the stone surround
        p.box(0.0, 0.0, 1.0, 0.09, 0xB7AC95)
        p.box(0.1, 0.09, 0.9, 0.93, 0xF0ECE0)
        p.pane(0.17, 0.15, 0.83, 0.87)
        columns, rows = (3, 4) if name == "window" else (2, 3)
        p.bars(0.17, 0.15, 0.83, 0.87, columns, rows, 0.028, 0xF0ECE0)
        p.box(0.1, 0.49, 0.9, 0.54, 0xF0ECE0)
        p.box(0.1, 0.87, 0.9, 0.905, 0x9D937F)
        return p.pixels
    if name == "arched":
        p = Picture(width, height, 0xBDB19A)
        inside = (np.abs(p.x - 0.5) < 0.42) & ((p.y < 0.58) | (np.hypot(p.x - 0.5, p.y - 0.58) < 0.42)) & (p.y > 0.06)
        p.fill(inside, 0x4A4F50)
        glass = (np.abs(p.x - 0.5) < 0.38) & ((p.y < 0.58) | (np.hypot(p.x - 0.5, p.y - 0.58) < 0.38)) & (p.y > 0.1)
        shade = np.clip(p.y - 0.3, 0, 1)[..., None]
        p.fill(glass, rgb(0x2B363C) * (1 - 0.5 * shade) + rgb(0x92A2A8) * 0.5 * shade)
        lines = (np.abs((p.x * 5) % 1 - 0.5) > 0.45) | (np.abs((p.y * 6) % 1 - 0.5) > 0.45)
        p.fill(glass & lines, 0x5A605F)
        return p.pixels
    if name == "lancet":
        p = Picture(width, height, 0xBDB29B)
        reach = np.where(p.y < 0.5, 0.0, (p.y - 0.5) / 0.44)
        half = 0.36 * np.sqrt(np.clip(1 - reach**1.7, 0, 1))
        p.fill((np.abs(p.x - 0.5) < half) & (p.y > 0.06), 0x8D836F)
        glass = (np.abs(p.x - 0.5) < half - 0.06) & (p.y > 0.11)
        p.fill(glass, 0x34424E)
        lead = (np.abs(((p.x + p.y) * 7) % 1 - 0.5) > 0.42) | (np.abs(((p.x - p.y) * 7) % 1 - 0.5) > 0.42)
        p.fill(glass & lead, 0x6B7A80)
        p.fill((np.abs(p.x - 0.5) < 0.03) & (p.y > 0.06) & (p.y < 0.86), 0x9C927D)
        return p.pixels
    if name == "door":
        p = Picture(width, height, 0xC7BCA4)
        p.box(0.12, 0.0, 0.88, 0.94, 0x2E4A3A)
        p.box(0.12, 0.76, 0.88, 0.79, 0xE8E2D2)
        p.pane(0.18, 0.8, 0.82, 0.9)
        for x0, x1 in ((0.2, 0.46), (0.54, 0.8)):
            for y0, y1 in ((0.08, 0.34), (0.4, 0.7)):
                p.box(x0, y0, x1, y1, 0x223A2C)
                p.box(x0 + 0.03, y0 + 0.03, x1 - 0.03, y1 - 0.03, 0x375745)
        p.disc(0.77, 0.37, 0.025, 0xD0A345)
        return p.pixels
    if name in ("gate", "van-door"):
        ground, board, line, brace = (0x4E3E2C, 0x86683F, 0x5D4628, 0x6B5130) if name == "gate" else (0x5F5135, 0x9A8558, 0x6F5D3A, 0x7F6B45)
        p = Picture(width, height, ground)
        for x0, x1 in ((0.05, 0.49), (0.51, 0.95)):
            p.boards(x0, 0.03, x1, 0.95, 5, board, line)
            for y in (0.12, 0.8):
                p.box(x0, y, x1, y + 0.08, brace)
            share = (p.x - x0) / (x1 - x0)
            slope = share if x0 < 0.5 else 1 - share
            p.fill((p.x >= x0) & (p.x < x1) & (np.abs(p.y - (0.2 + 0.6 * slope)) < 0.045), brace)
        p.box(0.4, 0.44, 0.6, 0.5, 0x3A3D40)
        return p.pixels
    if name == "wheel":
        p = Picture(width, height, 0x1E1F21)
        x, y = p.x - 0.5, p.y - 0.5
        angle, far = np.arctan2(y, x), np.hypot(x, y)
        spoke = np.abs((angle / (2 * np.pi) * 12) % 1 - 0.5) * far * 2 * np.pi / 12
        p.fill((spoke < 0.017) & (far < 0.44), 0xA43B2C)
        p.disc(0.5, 0.5, 0.5, 0x8E9598, 0.455)
        p.disc(0.5, 0.5, 0.455, 0xA43B2C, 0.395)
        p.disc(0.5, 0.5, 0.1, 0xA43B2C)
        p.disc(0.5, 0.5, 0.045, 0xC2C6C8)
        return p.pixels
    if name == "clock":
        p = Picture(width, height, 0x2B2D2E)
        p.disc(0.5, 0.5, 0.44, 0xF1ECDD)
        x, y = p.x - 0.5, p.y - 0.5
        angle, far = np.arctan2(y, x), np.hypot(x, y)
        p.fill((far > 0.33) & (far < 0.41) & (np.abs((angle / (2 * np.pi) * 12 + 0.5) % 1 - 0.5) < 0.09), 0x26282A)
        p.fill((np.abs(x) < 0.03) & (y > -0.05) & (y < 0.32), 0x26282A)
        p.fill((np.abs(y) < 0.03) & (x > -0.05) & (x < 0.22), 0x26282A)
        return p.pixels
    if name == "log-end":
        p = Picture(width, height, 0x5B4531)
        far = np.hypot(p.x - 0.5, p.y - 0.5)
        ring = 0.5 + 0.5 * np.sin(far * 75)
        p.fill(far < 0.45, rgb(0xB98F58) * (1 - ring[..., None] * 0.35) + rgb(0xE0C08A) * ring[..., None] * 0.35)
        return p.pixels
    if name == "smoke-door":
        p = Picture(width, height, 0x24262A)
        p.disc(0.5, 0.5, 0.4, 0x34373C)
        p.disc(0.5, 0.5, 0.4, 0x5A5F64, 0.36)
        p.box(0.12, 0.6, 0.5, 0.65, 0x6C7277)
        p.box(0.12, 0.35, 0.5, 0.4, 0x6C7277)
        p.disc(0.5, 0.5, 0.07, 0xB5BABD)
        return p.pixels
    if name == "furnace":
        p = Picture(width, height, 0x6E3D30)
        inside = (np.abs(p.x - 0.5) < 0.36) & ((p.y < 0.5) | (np.hypot(p.x - 0.5, p.y - 0.5) < 0.36))
        p.fill(inside, 0x1C1512)
        glow = np.clip(1 - np.hypot((p.x - 0.5) * 1.3, p.y * 1.1) / 0.5, 0, 1)[..., None]
        p.fill(inside & (glow[..., 0] > 0), rgb(0x1C1512) * (1 - glow) + rgb(0xFF9A3C) * glow)
        return p.pixels
    if name == "track":
        # Ten metres of ballast, sleepers and rails from above, for the levels without them.
        p = Picture(width, height, 0x9A9284)
        p.pixels *= (0.88 + 0.24 * noise(width, 20, 191, 2))[..., None]
        sleeper = np.abs((p.x * 6) % 1 - 0.5) < 0.19
        p.fill(sleeper & (np.abs(p.y - 0.5) < 0.4), 0x5E4B3A)
        for y in (0.25, 0.75):
            p.fill(np.abs(p.y - y) < 0.035, 0x5B4F47)
            p.fill(np.abs(p.y - y) < 0.022, 0xB4B9BB)
        return p.pixels
    if name == "coach":
        # One compartment of a stage-coach body: a curved lower panel, a door and a light on each side of it.
        p = Picture(width, height, 0x5E2023)
        p.box(0.0, 0.5, 1.0, 0.93, 0xE6D6AE)
        belly = p.y > 0.06 + 0.36 * (2 * np.abs(p.x - 0.5)) ** 3
        p.fill(belly & (p.y < 0.5), 0x7E2C2E)
        rim = np.abs(p.y - (0.06 + 0.36 * (2 * np.abs(p.x - 0.5)) ** 3)) < 0.018
        p.fill(rim & (p.y < 0.5), 0xD0A345)
        p.box(0.0, 0.485, 1.0, 0.515, 0xD0A345)
        p.box(0.0, 0.93, 1.0, 1.0, 0x4B1B1D)
        for x0, x1 in ((0.07, 0.31), (0.42, 0.58), (0.69, 0.93)):
            p.box(x0 - 0.018, 0.55, x1 + 0.018, 0.9, 0x7E2C2E)
            p.pane(x0, 0.585, x1, 0.865)
        for x in (0.37, 0.63):
            p.box(x - 0.006, 0.1, x + 0.006, 0.93, 0x3C1416)
        p.box(0.59, 0.4, 0.615, 0.44, 0xE4C06A)
        p.box(0.0, 0.0, 0.012, 1.0, 0x3C1416)
        p.box(0.988, 0.0, 1.0, 1.0, 0x3C1416)
        return p.pixels
    if name == "coach-end":
        p = Picture(width, height, 0x6A2527)
        p.box(0.0, 0.485, 1.0, 0.515, 0xD0A345)
        p.box(0.0, 0.515, 1.0, 0.93, 0xE6D6AE)
        for x0, x1 in ((0.12, 0.44), (0.56, 0.88)):
            p.box(x0 - 0.02, 0.56, x1 + 0.02, 0.88, 0x7E2C2E)
            p.pane(x0, 0.59, x1, 0.85)
        return p.pixels
    if name == "shop":
        p = Picture(width, height, 0x2F4B57)
        p.box(0.0, 0.8, 1.0, 0.97, 0x243B45)
        p.box(0.08, 0.86, 0.92, 0.91, 0xD9C48A)
        p.box(0.03, 0.16, 0.64, 0.76, 0xE8E2D2)
        p.pane(0.05, 0.19, 0.62, 0.74)
        p.bars(0.05, 0.19, 0.62, 0.74, 4, 3, 0.02, 0xE8E2D2)
        p.box(0.69, 0.0, 0.95, 0.76, 0x1F333C)
        p.pane(0.73, 0.4, 0.91, 0.72)
        return p.pixels
    raise ValueError(name)


def swatch(name):
    """The pixel rectangle of a paint, or of a cell's mean colour."""
    index = (list(PAINTS) + list(CELLS)).index(name)
    x, y, edge, columns = SWATCHES
    return x + index % columns * edge, y + index // columns * edge, edge


def paint():
    """The base colour page and the packed roughness and metalness page, as top-down RGB in [0, 1]."""
    colour = np.ones((EDGE, EDGE, 3)) * 0.4
    packed = np.ones((EDGE, EDGE, 3)) * np.array([1.0, 0.9, 0.0])
    for name, (x, y, width, height, _, roughness) in CELLS.items():
        inner = surface(name, width - 2 * GUTTER)
        colour[y:y + height, x:x + width] = np.pad(inner, ((GUTTER, GUTTER), (GUTTER, GUTTER), (0, 0)), mode="wrap")
        packed[y:y + height, x:x + width, 1] = roughness
        sx, sy, edge = swatch(name)
        colour[sy:sy + edge, sx:sx + edge] = inner.mean((0, 1))
        packed[sy:sy + edge, sx:sx + edge, 1] = roughness
    for name, (x, y, width, height, roughness) in DECALS.items():
        inner = decal(name, width - 2 * GUTTER, height - 2 * GUTTER)
        colour[y:y + height, x:x + width] = np.pad(inner, ((GUTTER, GUTTER), (GUTTER, GUTTER), (0, 0)), mode="edge")
        packed[y:y + height, x:x + width, 1] = roughness
    for name, (value, roughness, metal) in PAINTS.items():
        sx, sy, edge = swatch(name)
        colour[sy:sy + edge, sx:sx + edge] = rgb(value)
        packed[sy:sy + edge, sx:sx + edge] = (1.0, roughness, metal)
    # The packed page holds flat areas only: a quarter of the size keeps all of it.
    return np.clip(colour, 0, 1), packed[2::4, 2::4]
