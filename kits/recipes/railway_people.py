"""The people of an early railway (kits/railway-people.md), from 1838: passengers, station staff and those who work at the
pits, the works and in the woods, with the cart and the luggage they handle.

They are seen from 70 m and farther, 26 pixels high at the nearest, so a person is an outline and a few colours: a tall
hat, a bonnet and a shawl, a white apron, a green jacket. Each is one low surface of rings laid along the joints of the
shared humanoid skeleton, dressed as it stands with its arms out, coloured by its vertices alone.

Authored in glTF axes: metres, +Y up, facing +Z, the left at +X, the origin on the ground. ``arguments`` carry the
figure's ``joints`` (where each one rests) and the ``grip`` of the right hand (``at`` and ``turn``, whose second column is
the way a handle runs). One run writes everybody at two levels, ``<who>`` and ``<who>.lod1``, on one armature, and the
``things`` without a skin.
"""

import math

import bpy
import numpy as np
from mathutils import Matrix, Vector

RECIPE = "railway-people-v1"
TAU = 2 * math.pi

PARENT = {"root": None, "pelvis": "root", "spine_01": "pelvis", "spine_02": "spine_01", "spine_03": "spine_02", "neck_01": "spine_03", "Head": "neck_01"}
for _side in "lr":
    for _joint, _parent in (("clavicle", "spine_03"), ("upperarm", "clavicle"), ("lowerarm", "upperarm"), ("hand", "lowerarm"),
                            ("thigh", "pelvis"), ("calf", "thigh"), ("foot", "calf"), ("ball", "foot")):
        PARENT[f"{_joint}_{_side}"] = _parent if _parent in PARENT else f"{_parent}_{_side}"

SKIN = (0xD6A585, 0xC99674, 0xB98565)
BLACK, BOOT, LEATHER = 0x2A282B, 0x2B2320, 0x6B4A30
#: Everybody: what they wear. ``coat``: colour, how far down it reaches and how wide it is there. ``skirt``: colour and how
#: wide its hem is. ``hat``: its kind, its colour and its band's.
PEOPLE = {
    "gentleman": {"coat": (0x34363F, 0.56, 0.235), "legs": 0x9A9384, "shirt": 0xE8E2D2, "hat": ("top", 0x26262A, 0x3A3A40), "hair": 0x4A3626, "skin": 0, "waistcoat": 0x8C6A3C},
    "clerk": {"coat": (0x6A4A34, 0.60, 0.225), "legs": 0x55524C, "shirt": 0xE8E2D2, "hat": ("top", 0x4C3F36, 0x2E2622), "hair": 0x6B4B2C, "skin": 0, "waistcoat": 0x4E5D6B},
    "elder": {"coat": (0x3E4A44, 0.52, 0.25), "legs": 0x4A4640, "shirt": 0xDDD6C4, "hat": ("wide", 0x3B342E, 0x262220), "hair": 0xC9C4B8, "beard": 0xC9C4B8, "skin": 1, "waistcoat": 0x6E3B33, "stout": 1.12},
    "farmer": {"coat": (0xC9BB98, 0.62, 0.25), "legs": 0x6B5B45, "sleeves": 0xC9BB98, "hat": ("wide", 0xB99C5E, 0x5A4630), "hair": 0x7A5630, "skin": 2, "scarf": 0x9A3B30},
    "labourer": {"coat": (0x5C6A74, 0.90, 0.175), "legs": 0x6B5A48, "sleeves": 0xD8CFBB, "hat": ("cap", 0x4A4038, 0x4A4038), "hair": 0x3A2A1E, "skin": 1, "scarf": 0xB0533C},
    "lady": {"skirt": (0x4F6E92, 0.46), "bodice": 0x4F6E92, "shawl": 0xE3D3B4, "hat": ("bonnet", 0xE9DDBF, 0x3F587A), "hair": 0x5A3C24, "skin": 0},
    "matron": {"skirt": (0x7C3F3C, 0.44), "bodice": 0x7C3F3C, "shawl": 0x4F5B47, "hat": ("bonnet", 0x3A3230, 0x7C3F3C), "hair": 0x8A8378, "skin": 1, "stout": 1.1},
    "maid": {"skirt": (0x77808A, 0.41), "bodice": 0x77808A, "apron": 0xECE7DA, "hat": ("cloth", 0xECE7DA, 0xECE7DA), "hair": 0x8A5A2E, "skin": 0},
    "countrywoman": {"skirt": (0x8A7A3E, 0.42), "bodice": 0x5E4B3A, "shawl": 0xA9553C, "hat": ("bonnet", 0xC9AE72, 0x5E4B3A), "hair": 0x4A3222, "skin": 2, "apron": 0xCFC6B0},
    "boy": {"coat": (0x455A72, 0.88, 0.175), "legs": 0x7A6A55, "shirt": 0xE8E2D2, "hat": ("cap", 0x2F3A4A, 0x2F3A4A), "hair": 0x9A6B38, "skin": 0, "child": True},
    "girl": {"skirt": (0xB9606A, 0.36), "bodice": 0xB9606A, "apron": 0xF0EBDF, "hat": ("bonnet", 0xE6D7A8, 0xB9606A), "hair": 0xB98A4A, "skin": 0, "child": True},
    "porter": {"coat": (0x2F5A3C, 0.84, 0.185), "legs": 0x3E4A40, "hat": ("cap", 0x27482F, 0xC9A045), "hair": 0x5A3C24, "skin": 1, "belt": 0x2B2320},
    "guard": {"coat": (0x2C3F6B, 0.56, 0.235), "legs": 0x2B2E38, "shirt": 0xE8E2D2, "hat": ("top", 0x26262A, 0xC9A045), "hair": 0x3A2A1E, "beard": 0x3A2A1E, "skin": 0, "belt": 0x9A7A3A},
    "miner": {"coat": (0x7A7468, 0.88, 0.18), "legs": 0x5E574E, "sleeves": 0xC4BBA8, "hat": ("cap", 0x3A3532, 0x3A3532), "hair": 0x2A211B, "skin": 2, "tool": "pick"},
    "smith": {"coat": (0x9A8F7C, 0.88, 0.18), "legs": 0x5B5046, "sleeves": 0xDCD2BC, "hat": ("cap", 0x5B4632, 0x5B4632), "hair": 0x3A2A1E, "beard": 0x3A2A1E, "skin": 2, "apron": 0x6B4A30, "tool": "shovel"},
    "woodman": {"coat": (0x7A4A34, 0.86, 0.185), "legs": 0x5E5A44, "sleeves": 0xD8CFBB, "hat": ("wide", 0x6B5338, 0x3A2C20), "hair": 0x7A4A28, "beard": 0x7A4A28, "skin": 1, "tool": "axe"},
}


def rgb(value):
    """The linear colour of an sRGB one."""
    channels = [(value >> shift & 255) / 255 for shift in (16, 8, 0)]
    return [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels]


def spread(pairs):
    """Weights that sum to one, without the ones that do nothing."""
    pairs = [(joint, weight) for joint, weight in pairs if weight > 1e-3]
    whole = sum(weight for _, weight in pairs)
    return [(joint, weight / whole) for joint, weight in pairs]


def ease(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


class Figure:
    """A surface under construction: corners with a colour, a normal and what moves them."""

    def __init__(self, level):
        self.level, self.at, self.normals, self.colors, self.weights, self.faces = level, [], [], [], [], []

    def pick(self, *values):
        return values[min(self.level, len(values) - 1)]

    def corner(self, at, normal, color, weights, shade=1.0):
        self.at.append(tuple(at))
        self.normals.append(tuple(Vector(normal).normalized()))
        self.colors.append([c * shade for c in rgb(color)])
        self.weights.append(weights)
        return len(self.at) - 1

    def face(self, *corners, out):
        a, b, c = (Vector(self.at[i]) for i in corners[:3])
        if (b - a).cross(c - a).dot(Vector(out)) < 0:
            corners = corners[::-1]
        self.faces.append(corners)

    def tube(self, rings, sides, color, weights, axis="y", close=(False, False), arc=None, shade=None):
        """Ovals about a line along ``axis``. A ring is (middle, half width, half depth[, colour]). ``weights(i, share, side)`` says
        what moves a corner of ring i; ``side`` is -1 on the figure's right and 1 on its left. ``arc`` keeps a part of the round."""
        first, last = arc or (0.0, 1.0)
        count = sides if arc is None else sides + 1
        across = {"y": (Vector((1, 0, 0)), Vector((0, 0, 1))), "x": (Vector((0, 0, 1)), Vector((0, 1, 0))), "z": (Vector((1, 0, 0)), Vector((0, 1, 0)))}[axis]
        rows, middles = [], [Vector(ring[0]) for ring in rings]
        for i, ring in enumerate(rings):
            wide, deep, own = ring[1], ring[2], ring[3] if len(ring) > 3 else color
            row = []
            for k in range(count):
                angle = TAU * (first + (last - first) * k / sides)
                way = across[0] * math.cos(angle) + across[1] * math.sin(angle)
                at = middles[i] + across[0] * math.cos(angle) * wide + across[1] * math.sin(angle) * deep
                # The surface leans the way its outline does.
                low, high = max(i - 1, 0), min(i + 1, len(rings) - 1)
                along = middles[high] - middles[low]
                grow = (rings[high][1] + rings[high][2] - rings[low][1] - rings[low][2]) / 2
                normal = way - along.normalized() * (grow / max(along.length, 1e-6))
                side = max(-1.0, min(1.0, at.x / max(wide, 1e-6))) if axis == "y" else 0.0
                row.append(self.corner(at, normal, own, weights(i, i / max(len(rings) - 1, 1), side), shade(i) if shade else 1.0))
            rows.append(row)
        for i, (low, high) in enumerate(zip(rows, rows[1:])):
            for k in range(sides):
                j = (k + 1) % count
                corners = (low[k], low[j], high[j], high[k])
                middle = sum((Vector(self.at[c]) for c in corners), Vector()) / 4
                self.face(*corners, out=middle - (middles[i] + middles[i + 1]) / 2)
        for end, i, way in ((close[0], 0, -1), (close[1], len(rings) - 1, 1)):
            if end:
                out = (middles[-1] - middles[0]).normalized() * way
                corners = [self.corner(self.at[c], out, rings[i][3] if len(rings[i]) > 3 else color, self.weights[c], 0.95 if way > 0 else 0.6) for c in rows[i]]
                for k in range(1, len(corners) - 1):
                    self.face(corners[0], corners[k], corners[k + 1], out=out)
        return rows

    def beam(self, a, b, wide, high, color, weights, up=(0, 1, 0)):
        """A square bar."""
        a, b = Vector(a), Vector(b)
        along = (b - a).normalized()
        side = along.cross(Vector(up))
        side = side.normalized() if side.length > 1e-4 else Vector((1, 0, 0))
        above = side.cross(along)
        ring = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        at = lambda end, s: end + side * s[0] * wide / 2 + above * s[1] * high / 2
        middle = (a + b) / 2
        sides = [([at(a, ring[i]), at(a, ring[(i + 1) % 4]), at(b, ring[(i + 1) % 4]), at(b, ring[i])]) for i in range(4)]
        for quad in sides + [[at(a, s) for s in ring], [at(b, s) for s in ring]]:
            normal = (quad[1] - quad[0]).cross(quad[3] - quad[0]).normalized()
            if normal.dot(sum(quad, Vector()) / 4 - middle) < 0:
                normal = -normal
            self.face(*[self.corner(p, normal, color, weights) for p in quad], out=normal)

    def box(self, low, high, color, weights, top=None):
        (x0, y0, z0), (x1, y1, z1) = low, high
        for quad, normal, own in (
            ([(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], (0, 0, 1), color), ([(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0)], (0, 0, -1), color),
            ([(x1, y0, z0), (x1, y0, z1), (x1, y1, z1), (x1, y1, z0)], (1, 0, 0), color), ([(x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0)], (-1, 0, 0), color),
            ([(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)], (0, 1, 0), top or color), ([(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)], (0, -1, 0), color),
        ):
            self.face(*[self.corner(p, normal, own, weights, 0.62 if normal[1] < 0 else 1.0) for p in quad], out=normal)


def person(level, look, joints, grip):
    """Somebody standing with the arms out, dressed as ``look`` says."""
    f, j = Figure(level), {name: Vector(at) for name, at in joints.items()}
    skin, stout, child = SKIN[look["skin"]], look.get("stout", 1.0), look.get("child", False)
    few, limb = f.pick(8, 5), f.pick(6, 4)
    skirt, coat = look.get("skirt"), look.get("coat")
    upper = look.get("bodice") or coat[0]
    back = -0.02  # the trunk's middle

    # -- legs
    for side, name in ((1, "l"), (-1, "r")):
        x = j[f"thigh_{name}"].x
        thigh, calf, foot = f"thigh_{name}", f"calf_{name}", f"foot_{name}"
        if not skirt:
            rings = [((x, 0.93, back), 0.088 * stout, 0.092 * stout), ((x, 0.72, back), 0.080, 0.084), ((x, 0.54, back), 0.064, 0.068), ((x, 0.30, back - 0.02), 0.062, 0.066), ((x, 0.09, back - 0.045), 0.060, 0.070)]
            moved = [[("pelvis", 0.4), (thigh, 0.6)], [(thigh, 1)], [(thigh, 0.5), (calf, 0.5)], [(calf, 1)], [(calf, 0.8), (foot, 0.2)]]
            keep = f.pick((0, 1, 2, 3, 4), (0, 2, 4))
            f.tube([rings[k] for k in keep], limb, look["legs"], lambda i, s, _, m=moved, keep=keep: spread(m[keep[i]]), shade=lambda i: 1.0 if i else 0.75)
        toe = 0.15 if level == 0 else 0.13
        f.box((x - 0.046, 0.0, back - 0.12), (x + 0.046, 0.10, back + 0.02), BOOT, [(foot, 1)])
        f.box((x - 0.050, 0.0, back + 0.02), (x + 0.050, 0.065, back + 0.02 + toe), BOOT, [(foot, 0.6), (f"ball_{name}", 0.4)])

    # -- the trunk
    def trunk(y):
        if y < 1.0:
            return [("pelvis", 1)]
        if y < 1.2:
            return [("spine_01", 1 - ease((y - 1.0) / 0.2)), ("spine_02", ease((y - 1.0) / 0.2))]
        return [("spine_02", 1 - ease((y - 1.2) / 0.15)), ("spine_03", ease((y - 1.2) / 0.15))]

    chest = 0.86 if skirt else 1.0
    waist = 0.80 if skirt else 1.0
    body = [((0, 1.0, back), 0.158 * stout * waist, 0.122 * stout * waist), ((0, 1.14, back), 0.162 * stout * waist, 0.126 * stout * waist), ((0, 1.32, back), 0.196 * chest * stout, 0.142 * stout),
            ((0, 1.45, back - 0.01), 0.182 * chest, 0.112), ((0, 1.53, back - 0.01), 0.075, 0.070)]
    keep = f.pick((0, 1, 2, 3, 4), (0, 2, 3, 4))
    f.tube([body[k] for k in keep], few, upper, lambda i, s, _: spread(trunk(body[keep[i]][0][1])))
    if coat:
        # The coat's skirts go with the legs.
        hem, wide = coat[1], coat[2]
        rings = [((0, hem, back), wide * stout, wide * 0.82 * stout), ((0, (hem + 1.0) / 2 + 0.03, back), (0.17 + wide) / 2 * stout, (0.14 + wide * 0.82) / 2 * stout), ((0, 1.0, back), 0.166 * stout, 0.130 * stout)]
        long = max(0.0, (0.95 - hem) * 1.5)

        def skirts(i, s, side):
            loose = long * (1 - s) if i < 2 else 0.0
            return spread([("pelvis", 1 - loose), ("thigh_l", loose * (0.5 + side / 2)), ("thigh_r", loose * (0.5 - side / 2))])

        f.tube(rings if level == 0 else rings[::2], few, coat[0], skirts, shade=lambda i: 0.82 if i == 0 else 1.0)
    if skirt:
        wide = skirt[1]
        rings = [((0, 0.045, back), wide, wide * 0.92), ((0, 0.34, back), wide * 0.86, wide * 0.80), ((0, 0.70, back), wide * 0.62, wide * 0.56), ((0, 0.93, back), wide * 0.42, wide * 0.36), ((0, 1.03, back), 0.128 * stout, 0.102 * stout)]

        def sway(i, s, side):
            loose = 0.62 * (1 - s)
            left = 0.5 + side / 2
            low = max(0.0, 0.45 - s) * 0.7
            return spread([("pelvis", 1 - loose), ("thigh_l", (loose - low) * left), ("thigh_r", (loose - low) * (1 - left)), ("calf_l", low * left), ("calf_r", low * (1 - left))])

        keep = f.pick((0, 1, 2, 3, 4), (0, 2, 4))
        picked = [rings[k] for k in keep]
        share = lambda i: keep[i] / 4
        f.tube(picked, f.pick(10, 6), skirt[0], lambda i, s, side: sway(i, share(i), side), close=(True, False), shade=lambda i: (0.72, 0.9, 1.0, 1.04, 1.0)[keep[i]])
        if "apron" in look:
            front = [((m[0], m[1], m[2] + 0.012), w * 1.02, d * 1.03) for m, w, d in picked[(1 if level == 0 else 0):]]
            offset = 1 if level == 0 else 0
            f.tube(front, f.pick(4, 2), look["apron"], lambda i, s, side: sway(i + offset, share(i + offset), side), arc=(0.13, 0.37))
    elif "apron" in look:
        f.tube([((0, 0.52, back + 0.01), 0.20, 0.175), ((0, 1.0, back + 0.01), 0.172 * stout, 0.142 * stout), ((0, 1.30, back + 0.01), 0.172, 0.152)], f.pick(4, 2), look["apron"],
               lambda i, s, side: spread([("pelvis", 0.6), ("thigh_l", 0.2 + side * 0.2), ("thigh_r", 0.2 - side * 0.2)] if i == 0 else trunk((0, 1.0, 1.30)[i])), arc=(0.12, 0.38))
    if level == 0:
        if "waistcoat" in look:
            f.tube([((0, 1.02, back + 0.012), 0.12, 0.130), ((0, 1.30, back + 0.012), 0.12, 0.148)], 2, look["waistcoat"], lambda i, s, side: spread(trunk((1.02, 1.30)[i])), arc=(0.17, 0.33))
            f.tube([((0, 1.30, back + 0.014), 0.10, 0.148), ((0, 1.47, back), 0.075, 0.110)], 2, look["shirt"], lambda i, s, side: [("spine_03", 1)], arc=(0.17, 0.33))
        if "belt" in look:
            f.tube([((0, 0.985, back), 0.172 * stout, 0.136 * stout), ((0, 1.03, back), 0.170 * stout, 0.134 * stout)], few, look["belt"], lambda i, s, side: [("pelvis", 0.6), ("spine_01", 0.4)])
    if "scarf" in look:
        f.tube([((0, 1.48, back), 0.105, 0.095), ((0, 1.56, back + 0.005), 0.072, 0.072)], few, look["scarf"], lambda i, s, side: [("spine_03", 0.6), ("neck_01", 0.4)])
    if "shawl" in look:
        rings = [((0, 1.06, back - 0.03), 0.255, 0.205), ((0, 1.30, back - 0.015), 0.250, 0.175), ((0, 1.47, back - 0.01), 0.165, 0.118), ((0, 1.545, back), 0.070, 0.070)]
        f.tube(rings if level == 0 else rings[::2] + rings[3:], few, look["shawl"], lambda i, s, side: spread([("spine_02", 1 - s), ("spine_03", s)]), shade=lambda i: 0.82 if i == 0 else 1.0)

    # -- arms, straight out
    sleeve = look.get("sleeves", upper)
    for side, name in ((1, "l"), (-1, "r")):
        shoulder, elbow, wrist = (j[f"{part}_{name}"] for part in ("upperarm", "lowerarm", "hand"))
        parts = (f"clavicle_{name}", f"upperarm_{name}", f"lowerarm_{name}", f"hand_{name}")
        puff = 1.25 if skirt else 1.0
        rings = [((shoulder.x - side * 0.045, shoulder.y, shoulder.z + 0.02), 0.066, 0.070), ((shoulder.x + side * 0.05, shoulder.y, shoulder.z + 0.01), 0.066 * puff, 0.068 * puff),
                 (tuple(elbow), 0.050 * puff, 0.050 * puff), ((wrist.x - side * 0.02, wrist.y, wrist.z), 0.040, 0.038)]
        moved = [[(parts[0], 0.6), (parts[1], 0.4)], [(parts[1], 1)], [(parts[1], 0.5), (parts[2], 0.5)], [(parts[2], 1)]]
        keep = f.pick((0, 1, 2, 3), (0, 2, 3))
        f.tube([rings[k] for k in keep], f.pick(6, 3), sleeve, lambda i, s, _, m=moved, keep=keep: spread(m[keep[i]]), axis="x")
        f.box(tuple(min(a, b) for a, b in zip((wrist.x - side * 0.025, wrist.y - 0.026, wrist.z - 0.042), (wrist.x + side * 0.115, wrist.y + 0.020, wrist.z + 0.042))),
              tuple(max(a, b) for a, b in zip((wrist.x - side * 0.025, wrist.y - 0.026, wrist.z - 0.042), (wrist.x + side * 0.115, wrist.y + 0.020, wrist.z + 0.042))), skin, [(parts[3], 1)])

    # -- the head, a child's larger
    head = [("Head", 1)]
    grown, middle = (1.24 if child else 1.0), Vector((0, 1.60, 0.0))
    at = lambda x, y, z: tuple(middle + (Vector((x, y, z)) - middle) * grown)
    ring = lambda y, w, d, z=0.0, color=None: (at(0, y, z), w * grown, d * grown) + ((color,) if color is not None else ())
    f.tube([((0, 1.52, back), 0.052, 0.052), ((0, 1.60, back + 0.01), 0.048, 0.050)], limb, skin, lambda i, s, _: [("neck_01", 1)] if i == 0 else [("neck_01", 0.5), ("Head", 0.5)])
    face = [ring(1.575, 0.040, 0.046, 0.022), ring(1.63, 0.066, 0.080, 0.012), ring(1.71, 0.074, 0.094, 0.004), ring(1.79, 0.066, 0.084, -0.004), ring(1.835, 0.030, 0.038, -0.008)]
    f.tube(face if level == 0 else face[::2], f.pick(8, 5), skin, lambda i, s, _: head, close=(True, True))
    if level == 0:
        # A nose is all of the face one sees.
        f.box(at(-0.012, 1.665, 0.085), at(0.012, 1.71, 0.118), skin, head)
        if "beard" in look:
            f.tube([ring(1.555, 0.040, 0.050, 0.040), ring(1.62, 0.066, 0.076, 0.024), ring(1.67, 0.072, 0.080, 0.016)], 4, look["beard"], lambda i, s, _: head, arc=(0.02, 0.48), close=(False, False))
    kind, color, band = look["hat"]
    hair = [ring(1.60, 0.066, 0.074, -0.022), ring(1.70, 0.082, 0.098, -0.014), ring(1.80, 0.074, 0.090, -0.010), ring(1.85, 0.034, 0.042, -0.012)]
    f.tube(hair if level == 0 else hair[1:], f.pick(6, 4), look["hair"], lambda i, s, _: head, arc=(0.46, 1.04), close=(False, False))
    if kind == "top":
        f.tube([ring(1.772, 0.150, 0.165), ring(1.785, 0.150, 0.165)], few, color, lambda i, s, _: head, close=(True, True))
        f.tube([ring(1.785, 0.093, 0.105), ring(1.825, 0.092, 0.104, 0.0, band), ring(1.83, 0.090, 0.102), ring(1.985, 0.098, 0.110)] if level == 0 else [ring(1.785, 0.093, 0.105), ring(1.985, 0.098, 0.110)],
               few, color, lambda i, s, _: head, close=(False, True))
    elif kind == "wide":
        f.tube([ring(1.768, 0.205, 0.215), ring(1.785, 0.198, 0.208)], f.pick(9, 6), color, lambda i, s, _: head, close=(True, True))
        f.tube([ring(1.785, 0.098, 0.110, 0.0, band), ring(1.815, 0.096, 0.108), ring(1.875, 0.080, 0.092)] if level == 0 else [ring(1.785, 0.098, 0.110), ring(1.875, 0.080, 0.092)], few, color, lambda i, s, _: head, close=(False, True))
    elif kind == "cap":
        f.tube([ring(1.765, 0.086, 0.102, 0.0, band), ring(1.80, 0.108, 0.122, 0.004), ring(1.845, 0.096, 0.108, 0.0)], few, color, lambda i, s, _: head, close=(False, True))
        f.box(at(-0.062, 1.765, 0.085), at(0.062, 1.778, 0.158), BLACK, head)
    elif kind == "bonnet":
        # A tube round the face, deep behind, with a ribbon.
        f.tube([(at(0, 1.725, -0.125), 0.052 * grown, 0.062 * grown), (at(0, 1.725, -0.085), 0.098 * grown, 0.110 * grown), (at(0, 1.72, -0.005), 0.108 * grown, 0.122 * grown), (at(0, 1.725, 0.010), 0.110 * grown, 0.124 * grown, band),
                (at(0, 1.735, 0.125), 0.136 * grown, 0.150 * grown)] if level == 0 else [(at(0, 1.725, -0.12), 0.060 * grown, 0.070 * grown), (at(0, 1.725, 0.12), 0.130 * grown, 0.144 * grown)],
               few, color, lambda i, s, _: head, axis="z", close=(True, False))
    elif kind == "cloth":
        f.tube([ring(1.70, 0.090, 0.104, -0.018), ring(1.775, 0.100, 0.112, -0.014), ring(1.86, 0.060, 0.070, -0.022)], few, color, lambda i, s, _: head, close=(False, True))

    if "tool" in look:
        TOOLS[look["tool"]](f, Vector(grip["at"]), Matrix(grip["turn"]))
    return f


# -- what they hold: along the grip's second axis, from the end below the hand ----------------------------------------------


def shaft(f, at, turn, low, high, thick=0.034, color=0x9A7B4E):
    way = turn.col[1]
    f.beam(at + way * low, at + way * high, thick, thick, color, [("hand_r", 1)], up=turn.col[0])
    return at + way * high, way


def pick(f, at, turn):
    top, way = shaft(f, at, turn, -0.16, 0.74)
    side = turn.col[2]
    for sign in (-1, 1):
        f.beam(top, top + side * sign * 0.30 - way * 0.07, 0.036, 0.050, 0x5A5E62, [("hand_r", 1)], up=turn.col[0])


def axe(f, at, turn):
    top, way = shaft(f, at, turn, -0.16, 0.70)
    side = turn.col[2]
    f.beam(top - way * 0.04 - side * 0.04, top - way * 0.04 + side * 0.15, 0.030, 0.13, 0x8E969B, [("hand_r", 1)], up=way)


def shovel(f, at, turn):
    top, way = shaft(f, at, turn, -0.20, 0.86)
    f.beam(top - way * 0.02, top + way * 0.30, 0.24, 0.022, 0x6C7074, [("hand_r", 1)], up=turn.col[2])


TOOLS = {"pick": pick, "axe": axe, "shovel": shovel}


# -- things without a skin -------------------------------------------------------------------------------------------------

STILL = [("root", 1)]


def wheel(f, x, y, z, radius, wide, spokes, color=0x7A4632):
    """A cart's wheel that turns about x."""
    n = f.pick(14, 8)
    for inner, outer in ((radius * 0.86, radius),):
        for k in range(n):
            a, b = TAU * k / n, TAU * (k + 1) / n
            p = lambda angle, r, out: Vector((x + out * wide / 2, y + math.sin(angle) * r, z + math.cos(angle) * r))
            way = Vector((0, math.sin((a + b) / 2), math.cos((a + b) / 2)))
            f.face(*[f.corner(q, way, 0x4A4744, STILL) for q in (p(a, outer, -1), p(b, outer, -1), p(b, outer, 1), p(a, outer, 1))], out=way)
            f.face(*[f.corner(q, -way, color, STILL, 0.7) for q in (p(a, inner, -1), p(b, inner, -1), p(b, inner, 1), p(a, inner, 1))], out=-way)
            for out in (-1, 1):
                f.face(*[f.corner(q, (out, 0, 0), color, STILL) for q in (p(a, inner, out), p(b, inner, out), p(b, outer, out), p(a, outer, out))], out=Vector((out, 0, 0)))
    for k in range(spokes):
        angle = math.pi * k / spokes
        way = Vector((0, math.sin(angle), math.cos(angle))) * radius * 0.9
        f.beam(Vector((x, y, z)) - way, Vector((x, y, z)) + way, 0.045, 0.045, color, STILL, up=(1, 0, 0))
    f.box((x - wide, y - 0.10, z - 0.10), (x + wide, y + 0.10, z + 0.10), 0x4A3324, STILL)


def cart(f):
    """A carrier's cart on two wheels, loaded, its shafts to +Z: a horse stands with its middle at ``horse``, a wheel
    turns at each of its ``wheels``."""
    f.box((-0.72, 0.86, -1.35), (0.72, 0.96, 1.25), 0x8A6B47, STILL)
    for x in (-0.74, 0.70):
        f.box((x, 0.96, -1.35), (x + 0.04, 1.36, 1.25), 0x3F5E70, STILL)
    for z in (-1.37, 1.21):
        f.box((-0.72, 0.96, z), (0.72, 1.30, z + 0.04), 0x3F5E70, STILL)
    f.beam((-0.86, 0.70, -0.05), (0.86, 0.70, -0.05), 0.09, 0.09, 0x4A3324, STILL)
    for x in (-0.44, 0.44):
        f.beam((x, 0.90, 1.2), (x * 0.95, 1.02, 3.55), 0.07, 0.08, 0x6E5238, STILL)
    for low, high, color, top in (((-0.60, 0.96, -1.20), (0.02, 1.50, -0.55), 0x9C7B54, 0xB08D62), ((0.08, 0.96, -1.15), (0.62, 1.36, -0.60), 0x6B4A30, 0x7E5A3C),
                                  ((-0.56, 0.96, -0.42), (0.10, 1.34, 0.20), 0xB7A98A, 0xC7BA9C), ((0.16, 0.96, -0.45), (0.60, 1.58, 0.05), 0x8A6B47, 0x9C7B54)):
        f.box(low, high, color, STILL, top=top)
    for x, z in ((-0.35, 0.62), (0.28, 0.66), (-0.02, 0.98)):
        f.tube([((x, 0.96, z), 0.20, 0.20), ((x, 1.25, z), 0.23, 0.22), ((x, 1.45, z), 0.09, 0.09)], f.pick(6, 4), 0xCBBE9C, lambda i, s, side: STILL, close=(False, True))
    return {"horse": [0.0, 0.0, 2.55], "wheels": [[-0.86, 0.70, -0.05], [0.86, 0.70, -0.05]]}


def cart_wheel(f):
    """A wheel of the cart about its middle, which turns about x."""
    wheel(f, 0.0, 0.0, 0.0, 0.70, 0.08, 6)
    return {"radius": 0.70}


def frame(f):
    """What every barrow runs on, its handles where hands 0.76 m up hold them, one step behind the origin."""
    for x in (-0.29, 0.29):
        f.beam((x, 0.76, -0.02), (x * 0.9, 0.45, 0.62), 0.045, 0.05, 0x6E5238, STILL)
        f.beam((x * 0.9, 0.45, 0.62), (x * 0.4, 0.26, 1.62), 0.045, 0.05, 0x6E5238, STILL)
        f.beam((x, 0.44, 0.55), (x, 0.03, 0.50), 0.045, 0.045, 0x6E5238, STILL, up=(0, 0, 1))
    wheel(f, 0.0, 0.24, 1.62, 0.24, 0.05, 3)


def barrow(f):
    """A porter's barrow with trunks on it."""
    frame(f)
    f.box((-0.27, 0.42, 0.42), (0.27, 0.48, 1.42), 0x8A6B47, STILL)
    f.box((-0.25, 0.48, 0.50), (0.25, 0.82, 1.02), 0x5A3A28, STILL, top=0x6E4A34)
    f.box((-0.21, 0.48, 1.05), (0.22, 0.74, 1.38), 0xA08258, STILL, top=0xB4966A)
    f.box((-0.17, 0.82, 0.56), (0.16, 1.02, 0.94), 0x7C3F3C, STILL, top=0x8E4C48)


def heaped(color):
    """A tub of a barrow with a heap of something in it."""
    def make(f):
        frame(f)
        f.tube([((0, 0.40, 0.92), 0.22, 0.42), ((0, 0.72, 0.92), 0.36, 0.62)], 4, 0x7A5C3C, lambda i, s, side: STILL, arc=(0.125, 1.125))
        f.tube([((0, 0.66, 0.92), 0.33, 0.56, color), ((0, 0.84, 0.94), 0.20, 0.34, color), ((0, 0.93, 0.90), 0.06, 0.10, color)], 6, color, lambda i, s, side: STILL, close=(False, True))
    return make


def trunk(f):
    """A trunk in both arms of who carries it: its place is that of the figure's origin."""
    f.box((-0.26, 0.92, 0.22), (0.26, 1.22, 0.54), 0x6B4A30, STILL, top=0x80593A)
    for x in (-0.15, 0.13):
        f.box((x, 0.915, 0.215), (x + 0.03, 1.225, 0.545), 0x3A2A1E, STILL)


def luggage(f):
    """What a traveller sets down beside them: a bag and a box."""
    f.box((-0.24, 0.0, -0.16), (0.24, 0.32, 0.14), 0x5A3A28, STILL, top=0x6E4A34)
    f.box((0.30, 0.0, -0.10), (0.62, 0.26, 0.10), 0x7C3F3C, STILL, top=0x8E4C48)
    f.box((-0.16, 0.32, -0.12), (0.14, 0.48, 0.10), 0xA08258, STILL, top=0xB4966A)


THINGS = {"cart": cart, "wheel": cart_wheel, "barrow": barrow, "barrow-ore": heaped(0x9A4E33), "barrow-coal": heaped(0x232326), "barrow-dust": heaped(0xCDAA6E), "trunk": trunk, "luggage": luggage}

# -- out ----------------------------------------------------------------------------------------------------------------------


def to_blender(p):
    return (p[0], -p[2], p[1])


def material():
    made = bpy.data.materials.new("railway-people")
    made.use_nodes = True
    made.use_backface_culling = False
    nodes = made.node_tree.nodes
    shader = next(node for node in nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Roughness"].default_value = 0.9
    tint = nodes.new("ShaderNodeVertexColor")
    tint.layer_name = "Color"
    made.node_tree.links.new(tint.outputs["Color"], shader.inputs["Base Color"])
    return made


def finish(name, figure, look, collection, armature=None):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([to_blender(p) for p in figure.at], [], figure.faces)
    mesh.materials.append(look)
    colour = mesh.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
    colour.data.foreach_set("color", np.array([[*c, 1.0] for c in figure.colors], np.float32).ravel())
    mesh.color_attributes.active_color = colour
    mesh.normals_split_custom_set_from_vertices([to_blender(n) for n in figure.normals])
    obj = bpy.data.objects.new(name, mesh)
    collection.objects.link(obj)
    if armature:
        groups = {}
        for i, weights in enumerate(figure.weights):
            for joint, weight in weights:
                if joint not in groups:
                    groups[joint] = obj.vertex_groups.new(name=joint)
                groups[joint].add([i], weight, "REPLACE")
        obj.parent = armature
        obj.modifiers.new("Armature", "ARMATURE").object = armature
    return sum(len(face) - 2 for face in figure.faces)


def skeleton(joints, collection):
    """An armature whose bones rest unturned: every joint's axes are the figure's own."""
    data = bpy.data.armatures.new("people")
    obj = bpy.data.objects.new("people", data)
    collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.mode_set(mode="EDIT")
    for name, parent in PARENT.items():
        bone = data.edit_bones.new(name)
        head = Vector(to_blender(joints[name]))
        # A bone along the figure's up has the figure's axes in glTF.
        bone.head, bone.tail = head, head + Vector((0, 0, 0.1))
        bone.roll = 0.0
        if parent:
            bone.parent = data.edit_bones[parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    return obj


def validate(arguments, inputs):
    if not isinstance(arguments, dict) or set(arguments) != {"schemaVersion", "joints", "grip"} or arguments["schemaVersion"] != 1:
        raise ValueError("railway-people arguments must be {schemaVersion: 1, joints, grip}")
    if set(arguments["joints"]) != set(PARENT):
        raise ValueError(f"railway-people joints must be {', '.join(PARENT)}")
    if set(inputs):
        raise ValueError("railway-people takes no inputs")


def generate(output_path, arguments, inputs):
    validate(arguments, inputs)
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    collection, look = bpy.context.scene.collection, material()
    armature = skeleton(arguments["joints"], collection)
    people, things = {}, {}
    for who, worn in PEOPLE.items():
        counts = [finish(name, person(level, worn, arguments["joints"], arguments["grip"]), look, collection, armature) for level, name in enumerate((who, f"{who}.lod1"))]
        people[who] = {"triangles": counts, "child": worn.get("child", False), "tool": worn.get("tool")}
    for name, make in THINGS.items():
        figure = Figure(0)
        said = make(figure) or {}
        things[name] = {"triangles": finish(name, figure, look, collection), **said}
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=False, export_yup=True,
        export_texcoords=False, export_normals=True, export_tangents=False, export_vertex_color="MATERIAL",
        export_animations=False, export_skins=True, export_influence_nb=4, export_morph=False, export_cameras=False, export_lights=False, export_extras=False)
    return {"recipe": RECIPE, "unit": "meter", "axes": "right-handed-y-up", "people": people, "things": things}
