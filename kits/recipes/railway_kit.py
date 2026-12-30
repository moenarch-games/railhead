"""The railway kit (kits/railway.md): early steam rolling stock, stations, bridges, industries, houses, track and
trees for Railhead, on one shared atlas (railway_atlas.py).

Railhead looks down from 70 m to 3,600 m. Shape therefore goes into silhouettes, roofs and colours, the atlas carries
courses, boards and windows, and occlusion is worked out once and kept in the vertex colours.

Authored in glTF axes: metres, +Y up, +X a vehicle's front, along the track or an industry's front, +Z its right. A
station and a town house face +Z. Stock has its origin on the rails' top, track and bridge parts on the track's bed,
everything else on the ground. All variation is a SHA-256 of fixed keys.

``arguments`` are ``piece`` and ``level`` (0 full detail, 1 and 2 ``lod1`` and ``lod2``). The piece ``atlas`` is a card
that holds the painted pages; every other piece takes them back as the inputs ``colour`` and ``packed``.
"""

import math

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

RECIPE = "railway-kit-v1"
MATERIAL = "railway"

# Shared measures, also in the descriptor.
GAUGE = 2.5  # between the rails' middles
RAIL_TOP = 0.9  # over the track's bed
ENGINE, TENDER, WAGON = 13.0, 9.0, 14.0  # over the buffers
COUPLING = 1.15  # the couplings' height over the rails
TRACK = 10.0  # one unit of track
PLATFORM = 15.0  # one unit of platform
SPACING = 10.0  # between the middles of two tracks
WIDE = SPACING / 2  # what a part under two tracks is wider by, to either side
PLATFORM_TOP = 1.32  # over the track's bed
ARCH, GIRDER, TRUSS, PIER = 16.0, 30.0, 10.0, 4.0
OVER = 15.0  # one span over another track
# A tunnel's mouth: its wall's height over the bed, half its width at one bore and its depth; the bore's half width, where
# its arch springs and how far that rises, high enough for an engine's chimney; a unit of the walls before it and their height.
MOUTH_TOP, MOUTH_HALF, MOUTH_DEEP = 10.0, 7.0, 3.0
BORE, SPRING, RISE = 3.0, 5.6, 3.2
CUTTING, CUTTING_HIGH = 5.0, 10.0
LOOSE = ("coal", "ore", "conifer", "leaf")

C, A = {}, {}


def use_common(namespace):
    C.update({name: namespace[name] for name in namespace["NAMES"]})


def use_atlas(namespace):
    A.update(namespace)


def between(low, high, *keys):
    return low + (high - low) * C["rnd"](*keys)


def v(*p):
    return Vector(p[0] if len(p) == 1 else p)


UP = Vector((0, 1, 0))


class Part:
    """Collects faces: corners with a normal, atlas coordinates and, at the end, occlusion."""

    def __init__(self, level):
        self.level = level
        self.faces = []  # (points, normals, uvs)

    def at(self, *values):
        """The value for this level."""
        return values[min(self.level, len(values) - 1)]

    # -- atlas --------------------------------------------------------------------------------------------------------

    def patch(self, name):
        x, y, edge = A["swatch"](name)
        return ((x + edge / 2) / A["EDGE"], 1 - (y + edge / 2) / A["EDGE"])

    def add(self, points, normals, uvs):
        self.faces.append((points, normals, uvs))

    def poly(self, points, cell, normals=None, turn=False, up=None):
        """A flat polygon, counter-clockwise from outside. A repeating cell is cut at its repeats, a paint is not."""
        points = [v(p) for p in points]
        normal = Vector((0, 0, 0))
        for a, b in zip(points, points[1:] + points[:1]):
            normal += a.cross(b)
        if normal.length < 1e-9:
            return
        normal.normalize()
        normals = [v(n).normalized() for n in normals] if normals else [normal] * len(points)
        if cell not in A["CELLS"] or self.level > 0:
            self.add(points, normals, [self.patch(cell)] * len(points))
            return
        px, py, width, height, metres, _ = A["CELLS"][cell]
        gutter, edge = A["GUTTER"], A["EDGE"]
        above = v(up) if up else (Vector((0, 0, -1)) if abs(normal.y) > 0.97 else UP)
        y_axis = (above - normal * above.dot(normal)).normalized()
        x_axis = y_axis.cross(normal)
        if turn:
            x_axis, y_axis = y_axis, -x_axis
        corners = [(p.dot(x_axis) / metres, p.dot(y_axis) / metres, p, n) for p, n in zip(points, normals)]
        if cell in LOOSE:
            # Leaves and lumps have no courses to continue: every facet takes a patch of its own, uncut.
            low = [min(c[k] for c in corners) for k in (0, 1)]
            span = [max(c[k] for c in corners) - low[k] for k in (0, 1)]
            size = 1 / max(1, *span)
            shift = [C["rnd"]("patch", k, *(round(value, 3) for value in points[0])) * (1 - span[k] * size) for k in (0, 1)]
            corners = [((c[0] - low[0]) * size + shift[0], (c[1] - low[1]) * size + shift[1], c[2], c[3]) for c in corners]
        for column in range(math.floor(min(c[0] for c in corners) + 1e-6), math.ceil(max(c[0] for c in corners) - 1e-6)):
            strip = cut(cut(corners, 0, column, 1), 0, column + 1, -1)
            for row in range(math.floor(min(c[1] for c in corners) + 1e-6), math.ceil(max(c[1] for c in corners) - 1e-6)):
                tile = cut(cut(strip, 1, row, 1), 1, row + 1, -1)
                if len(tile) < 3:
                    continue
                uvs = []
                for s, t, _, _ in tile:
                    s, t = min(max(s - column, 0), 1), min(max(t - row, 0), 1)
                    uvs.append(((px + gutter + s * (width - 2 * gutter)) / edge, 1 - (py + gutter + (1 - t) * (height - 2 * gutter)) / edge))
                self.add([c[2] for c in tile], [c[3].normalized() for c in tile], uvs)

    def picture(self, corners, name, normals=None):
        """A decal on the quad ``corners``: bottom left, bottom right, top right, top left from outside."""
        x, y, width, height, _ = A["DECALS"][name]
        gutter, edge = A["GUTTER"], A["EDGE"]
        left, right = (x + gutter) / edge, (x + width - gutter) / edge
        top, bottom = 1 - (y + gutter) / edge, 1 - (y + height - gutter) / edge
        points = [v(p) for p in corners]
        normal = (points[1] - points[0]).cross(points[3] - points[0]).normalized()
        self.add(points, normals or [normal] * 4, [(left, bottom), (right, bottom), (right, top), (left, top)])

    # -- solids -------------------------------------------------------------------------------------------------------

    def box(self, low, high, cell, top=None, bottom=False, sides=None, turn=False):
        """A box between two corners; ``top`` and ``sides`` (its two ends along x) may have cells of their own."""
        (x0, y0, z0), (x1, y1, z1) = low, high
        ends = sides or cell
        self.poly([(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], cell, turn=turn)
        self.poly([(x1, y0, z0), (x0, y0, z0), (x0, y1, z0), (x1, y1, z0)], cell, turn=turn)
        self.poly([(x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x1, y1, z1)], ends, turn=turn)
        self.poly([(x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0)], ends, turn=turn)
        self.poly([(x0, y1, z1), (x1, y1, z1), (x1, y1, z0), (x0, y1, z0)], top or cell)
        if bottom:
            self.poly([(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)], cell)

    def beam(self, a, b, wide, high, cell, up=UP, caps=True):
        """A square bar from ``a`` to ``b``."""
        a, b = v(a), v(b)
        along = (b - a).normalized()
        side = along.cross(up)
        side = side.normalized() if side.length > 1e-4 else Vector((1, 0, 0))
        above = side.cross(along)
        s, t = side * wide / 2, above * high / 2
        ring = [-s - t, s - t, s + t, -s + t]
        for i in range(4):
            j = (i + 1) % 4
            self.poly([a + ring[j], a + ring[i], b + ring[i], b + ring[j]], cell, up=along)
        if caps:
            self.poly([a + r for r in ring], cell)
            self.poly([b + r for r in ring][::-1], cell)

    def lathe(self, a, b, profile, sides, cell, first=False, last=False, phase=0.0, arc=1.0, up=None):
        """Rings along ``a`` to ``b``: ``profile`` is (metres along, radius) or (metres along, radius, cell)."""
        a, along = v(a), (v(b) - v(a)).normalized()
        side = along.cross(v(up) if up else (UP if abs(along.y) < 0.9 else Vector((1, 0, 0)))).normalized()
        above = side.cross(along)
        turns = sides if arc >= 1 else sides + 1
        ways = [side * math.cos(phase + 2 * math.pi * arc * i / sides) + above * math.sin(phase + 2 * math.pi * arc * i / sides) for i in range(turns)]
        for ring, after in zip(profile, profile[1:]):
            (t0, r0), (t1, r1) = ring[:2], after[:2]
            if abs(t1 - t0) < 1e-6 and abs(r1 - r0) < 1e-6:
                continue
            slope = along * (r0 - r1)
            use = after[2] if len(after) > 2 else cell
            for i in range(sides):
                j = (i + 1) % turns
                corners, normals = [], []
                for way, t, r in ((ways[i], t0, r0), (ways[j], t0, r0), (ways[j], t1, r1), (ways[i], t1, r1)):
                    corners.append(a + along * t + way * r)
                    normals.append(way * (t1 - t0) + slope)
                corners, normals = corners[::-1], normals[::-1]
                if r1 < 1e-6:
                    corners, normals = [corners[0], corners[2], corners[3]], [normals[0], normals[2], normals[3]]
                elif r0 < 1e-6:
                    corners, normals = corners[:3], normals[:3]
                self.poly(corners, use, normals if sides > 5 else None, up=along if abs(along.y) > 0.5 else None)
        for wanted, ring, turn in ((first, profile[0], True), (last, profile[-1], False)):
            if wanted and ring[1] > 1e-6:
                circle = [a + along * ring[0] + way * ring[1] for way in ways]
                self.poly(circle if turn else circle[::-1], wanted if isinstance(wanted, str) else (ring[2] if len(ring) > 2 else cell))

    def tube(self, a, b, radius, sides, cell, caps=False):
        length = (v(b) - v(a)).length
        self.lathe(a, b, [(0, radius), (length, radius)], sides, cell, first=caps, last=caps)

    def ball(self, middle, radii, sides, rings, cell, key=None, rough=0.0, low=-1.0, crown=None):
        """An ellipsoid, or its part above ``low``; ``rough`` pushes its corners about, ``crown`` lights it from there."""
        middle, crown = v(middle), v(crown) if crown else None
        lowest = math.asin(max(-1.0, low))

        def corner(i, j):
            pitch = lowest + (math.pi / 2 - lowest) * j / rings
            yaw = 2 * math.pi * (i % sides + 0.5 * (j % 2)) / sides
            way = Vector((math.cos(pitch) * math.cos(yaw), math.sin(pitch), math.cos(pitch) * math.sin(yaw)))
            size = 1 + (between(-rough, rough, key, i % sides, j) if rough and 0 < j < rings else 0)
            point = middle + Vector((way.x * radii[0], way.y * radii[1], way.z * radii[2])) * size
            normal = (point - crown) if crown else Vector((way.x / radii[0], way.y / radii[1], way.z / radii[2]))
            return point, normal.normalized()

        for j in range(rings):
            for i in range(sides):
                a, b, c, d = corner(i, j), corner(i + 1, j), corner(i + 1, j + 1), corner(i, j + 1)
                if j % 2:
                    faces = ((a, b, c), (a, c, d))
                else:
                    faces = ((a, b, d), (b, c, d))
                for face in faces:
                    points = [p for p, _ in face]
                    if (points[1] - points[0]).cross(points[2] - points[0]).length < 1e-6:
                        continue
                    self.poly(points[::-1], cell, [n for _, n in face][::-1])

    def heap(self, x0, x1, z0, z1, y, height, cell, key, steps=(5, 3)):
        """A heap of something loose on the level ``y``."""
        nx, nz = self.at(steps, (3, 2), (2, 2))

        def point(i, j):
            s, t = i / nx, j / nz
            rise = math.sin(math.pi * s) ** 0.6 * math.sin(math.pi * t) ** 0.6 if 0 < i < nx and 0 < j < nz else 0
            lump = between(0.75, 1.1, key, i, j)
            return (x0 + (x1 - x0) * s, y + height * rise * lump, z0 + (z1 - z0) * t)

        for i in range(nx):
            for j in range(nz):
                a, b, c, d = point(i, j), point(i, j + 1), point(i + 1, j + 1), point(i + 1, j)
                self.poly([a, b, c], cell)
                self.poly([a, c, d], cell)

    def cone(self, x, z, radius, height, cell, key, y=-1.5, sides=(11, 7, 5), flat=0.12):
        """A tip of spoil, its foot in the ground."""
        n = self.at(*sides)
        ring = lambda share, up: [(x + radius * share * between(0.86, 1.12, key, i, up) * math.cos(2 * math.pi * i / n), y + (height - y) * up,
                                   z + radius * share * between(0.86, 1.12, key, i, up) * math.sin(2 * math.pi * i / n)) for i in range(n)]
        rings = [ring(1, 0), ring(0.55, 0.52), ring(flat, 1)] if self.level < 2 else [ring(1, 0), ring(flat, 1)]
        for low, high in zip(rings, rings[1:]):
            for i in range(n):
                j = (i + 1) % n
                self.poly([low[j], low[i], high[i], high[j]], cell)
        # Its top is lumpy like the rest, not a lid.
        peak = (x + radius * between(-0.06, 0.06, key, "peak", 0), height * 1.05, z + radius * between(-0.06, 0.06, key, "peak", 1))
        for i in range(n):
            self.poly([rings[-1][(i + 1) % n], rings[-1][i], peak], cell)

    # -- buildings ----------------------------------------------------------------------------------------------------

    def gable(self, x0, x1, z0, z1, eave, rise, wall, roof, over=0.5, along="x", foot=-1.0, thick=0.28, walls=True, ends="both", trim="coping"):
        """A house body under a saddle roof whose ridge runs along x or z."""
        if along == "z":
            lo, hi, near, far = z0, z1, x0, x1
            make = lambda s, y, t: (t, y, s)
        else:
            lo, hi, near, far = x0, x1, z0, z1
            make = lambda s, y, t: (s, y, t)
        flip = along == "z"
        face = lambda points, cell, **more: self.poly(points[::-1] if flip else points, cell, **more)
        if walls:
            self.box((x0, foot, z0), (x1, eave, z1), wall)
            middle = (near + far) / 2
            face([make(hi, eave, far), make(hi, eave, near), make(hi, eave + rise, middle)], wall)
            face([make(lo, eave, near), make(lo, eave, far), make(lo, eave + rise, middle)], wall)
        middle, half = (near + far) / 2, (far - near) / 2
        drop = over * rise / half
        a, b = lo - (over if ends in ("both", "low") else 0), hi + (over if ends in ("both", "high") else 0)
        ridge = eave + rise + thick
        for side in (-1, 1):
            edge, low = middle + side * (half + over), eave - drop + thick
            corners = [make(a, low, edge), make(b, low, edge), make(b, ridge, middle), make(a, ridge, middle)]
            face(corners if side > 0 else corners[::-1], roof)
            if self.level < 2:
                corners = [make(a, low - thick, edge), make(b, low - thick, edge), make(b, low, edge), make(a, low, edge)]
                face(corners if side > 0 else corners[::-1], trim)
                for end, turn in ((a, side > 0), (b, side < 0)):
                    corners = [make(end, low - thick, edge), make(end, ridge - thick, middle), make(end, ridge, middle), make(end, low, edge)]
                    face(corners[::-1] if turn else corners, trim)
            if self.level < 1:
                corners = [make(a, low - thick, edge), make(b, low - thick, edge), make(b, ridge - thick, middle), make(a, ridge - thick, middle)]
                face(corners[::-1] if side > 0 else corners, "dark-oak")
        if self.level < 1:
            ends_at = [make(a - 0.02, ridge + 0.02, middle), make(b + 0.02, ridge + 0.02, middle)]
            self.beam(ends_at[0], ends_at[1], 0.34, 0.2, "lead" if roof == "slate" else "pot" if roof == "tile" else "dark-oak")

    def hipped(self, x0, x1, z0, z1, eave, rise, roof, over=0.6, thick=0.25):
        """A roof that falls to all four sides, on walls of its own."""
        a, b, c, d = x0 - over, x1 + over, z0 - over, z1 + over
        half = min(b - a, d - c) / 2
        low, high = eave, eave + rise
        if b - a >= d - c:
            left, right = (a + half, high, (c + d) / 2), (b - half, high, (c + d) / 2)
        else:
            left, right = ((a + b) / 2, high, d - half), ((a + b) / 2, high, c + half)
            self.poly([(a, low, d), (b, low, d), left], roof)
            self.poly([(b, low, c), (a, low, c), right], roof)
            self.poly([(b, low, d), (b, low, c), right, left], roof)
            self.poly([(a, low, c), (a, low, d), left, right], roof)
            self.skirt(a, b, c, d, low, thick)
            return
        self.poly([(a, low, d), (b, low, d), right, left], roof)
        self.poly([(b, low, c), (a, low, c), left, right], roof)
        self.poly([(b, low, d), (b, low, c), right], roof)
        self.poly([(a, low, c), (a, low, d), left], roof)
        self.skirt(a, b, c, d, low, thick)

    def skirt(self, a, b, c, d, low, thick):
        if self.level < 2:
            self.poly([(a, low - thick, d), (b, low - thick, d), (b, low, d), (a, low, d)], "coping")
            self.poly([(b, low - thick, c), (a, low - thick, c), (a, low, c), (b, low, c)], "coping")
            self.poly([(b, low - thick, d), (b, low - thick, c), (b, low, c), (b, low, d)], "coping")
            self.poly([(a, low - thick, c), (a, low - thick, d), (a, low, d), (a, low, c)], "coping")
        if self.level < 1:
            self.poly([(a, low - thick, c), (b, low - thick, c), (b, low - thick, d), (a, low - thick, d)], "dark-oak")

    def chimney(self, x, z, foot, top, wide=1.1, deep=0.9, cell="brick", pots=2):
        self.box((x - wide / 2, foot, z - deep / 2), (x + wide / 2, top, z + deep / 2), cell)
        if self.level < 2:
            self.box((x - wide / 2 - 0.12, top - 0.35, z - deep / 2 - 0.12), (x + wide / 2 + 0.12, top - 0.05, z + deep / 2 + 0.12), "coping", bottom=self.level < 1)
        if self.level < 1:
            for i in range(pots):
                at = x + wide * ((i + 0.5) / pots - 0.5)
                self.lathe((at, top, z), (at, top + 1, z), [(0, 0.2), (0.62, 0.15), (0.72, 0.19)], 6, "pot", last="soot")

    def onto(self, x, y, z, face, wide, high, name, off=0.06):
        """A window or door on a wall that looks to ``face`` (+x, -x, +z or -z), its lower middle at x, y, z."""
        side = {"+z": (1, 0, 0), "-z": (-1, 0, 0), "+x": (0, 0, -1), "-x": (0, 0, 1)}[face]
        out = {"+z": (0, 0, 1), "-z": (0, 0, -1), "+x": (1, 0, 0), "-x": (-1, 0, 0)}[face]
        middle, side = v(x, y, z) + v(out) * off, v(side) * wide / 2
        self.picture([middle - side, middle + side, middle + side + UP * high, middle - side + UP * high], name)

    def row(self, x0, x1, count, y, z, face, wide, high, name, fixed=None):
        """Evenly spaced windows between x0 and x1 (or z0 and z1 on a wall that looks along x)."""
        for i in range(count):
            at = x0 + (x1 - x0) * (i + 0.5) / count
            if face in ("+z", "-z"):
                self.onto(at, y, z, face, wide, high, name)
            else:
                self.onto(z, y, at, face, wide, high, name)

    # -- the mesh -----------------------------------------------------------------------------------------------------

    def occlusion(self, reach, ground):
        """How open each corner is to the sky, from fixed directions against the piece itself and the ground."""
        points, polygons = [], []
        for face, _, _ in self.faces:
            polygons.append(tuple(range(len(points), len(points) + len(face))))
            points += face
        if ground is not None:
            first = len(points)
            points += [Vector((-300, ground, -300)), Vector((-300, ground, 300)), Vector((300, ground, 300)), Vector((300, ground, -300))]
            polygons.append((first, first + 1, first + 2, first + 3))
        tree = BVHTree.FromPolygons(points, polygons)
        count, golden = 28, math.pi * (3 - math.sqrt(5))
        known, open_to = {}, []
        for face, normals, _ in self.faces:
            middle = sum(face, Vector()) / len(face)
            corners = []
            for point, normal in zip(face, normals):
                key = tuple(round(value, 2) for value in (*point, *normal, *(middle - point).normalized()))
                if key not in known:
                    inward = middle - point
                    start = point + normal * 0.06 + inward * min(0.35, 0.25 / max(inward.length, 1e-6))
                    if ground is not None:
                        start.y = max(start.y, ground + 0.05)
                    side = normal.orthogonal().normalized()
                    other = normal.cross(side)
                    lit = 0.0
                    for i in range(count):
                        height = math.sqrt((i + 0.5) / count)
                        flat, yaw = math.sqrt(1 - height * height), golden * i
                        way = normal * height + (side * math.cos(yaw) + other * math.sin(yaw)) * flat
                        _, _, face_index, hit = tree.ray_cast(start, way, reach)
                        if hit is None:
                            lit += 1.0
                        else:
                            # Open ground throws light back; a wall close by does not.
                            back = 0.45 if face_index == len(self.faces) else 0.0
                            lit += back + (0.85 - back) * min(1.0, hit / reach)
                    known[key] = lit / count
                corners.append(known[key])
            open_to.append(corners)
        return open_to

    def mesh(self, name, material, collection, reach=6.0, ground=0.0):
        shade = self.occlusion(reach, ground)
        points, polygons, normals, uvs, colours = [], [], [], [], []
        for (face, around, places), light in zip(self.faces, shade):
            polygons.append(tuple(range(len(points), len(points) + len(face))))
            points += [C["to_blender"](p) for p in face]
            normals += [C["to_blender"](n) for n in around]
            uvs += places
            colours += [0.36 + 0.64 * value for value in light]
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(points, [], polygons)
        mesh.materials.append(material)
        layer = mesh.uv_layers.new(name="UVMap")
        layer.data.foreach_set("uv", np.array(uvs, np.float32).ravel())
        colour = mesh.color_attributes.new("Color", "BYTE_COLOR", "CORNER")
        # color_srgb is the stored byte; glTF wants the linear value, which the exporter converts to.
        linear = np.repeat(np.array(colours, np.float32)[:, None], 4, 1)
        linear[:, 3] = 1
        colour.data.foreach_set("color", linear.ravel())
        mesh.color_attributes.active_color = colour
        mesh.normals_split_custom_set([tuple(n) for n in normals])
        mesh.validate()
        obj = bpy.data.objects.new(name, mesh)
        collection.objects.link(obj)
        return obj


def cut(corners, axis, at, side):
    """The part of a polygon of (s, t, point, normal) on one side of a line."""
    kept = []
    for index, here in enumerate(corners):
        after = corners[(index + 1) % len(corners)]
        inside, following = side * (here[axis] - at) >= -1e-7, side * (after[axis] - at) >= -1e-7
        if inside:
            kept.append(here)
        if inside != following and abs(after[axis] - here[axis]) > 1e-9:
            share = (at - here[axis]) / (after[axis] - here[axis])
            if 1e-6 < share < 1 - 1e-6:
                kept.append(tuple(a + (b - a) * share for a, b in zip(here, after)))
    return kept


# -- rolling stock ----------------------------------------------------------------------------------------------------


def wheel(p, x, radius, side, z=GAUGE / 2):
    """One wheel seen from outside: a tyre and its spokes as a picture."""
    sides = p.at(16, 8)
    rim, face = side * (z - 0.12), side * (z + 0.2)
    if p.level < 2:
        p.lathe((x, radius, rim), (x, radius, face), [(0, radius), (0.32, radius)], sides, "steel" if p.level < 1 else "red")
    circle = [(math.cos(2 * math.pi * i / sides), math.sin(2 * math.pi * i / sides)) for i in range(sides)]
    points = [v(x + radius * c * side, radius + radius * s, face) for c, s in circle]
    if p.level == 0:
        px, py, width, height, _ = A["DECALS"]["wheel"]
        middle, reach = ((px + width / 2) / A["EDGE"], 1 - (py + height / 2) / A["EDGE"]), (width / 2 - A["GUTTER"]) / A["EDGE"]
        p.add(points, [Vector((0, 0, side))] * sides, [(middle[0] + c * reach, middle[1] + s * reach) for c, s in circle])
    else:
        p.poly(points, "red")


def buffers(p, x, side):
    """The buffer beam at one end of a vehicle, its buffers and the coupling chain."""
    p.box((min(x, x - 0.3 * side), 0.95, -1.75), (max(x, x - 0.3 * side), 1.65, 1.75), "red", bottom=p.level < 1)
    if p.level < 1:
        for z in (-1.1, 1.1):
            p.lathe((x, 1.3, z), (x + side, 1.3, z), [(0, 0.16), (0.32, 0.14), (0.32, 0.32), (0.45, 0.3)], 8, "iron", last=True)
        p.box((min(x, x + 0.4 * side), COUPLING - 0.1, -0.08), (max(x, x + 0.4 * side), COUPLING + 0.05, 0.08), "iron", bottom=True)


def engine(p):
    """A single driver of the 1840s: outside frames, a tall chimney and a brass dome, no more shelter than a weatherboard."""
    half = ENGINE / 2
    y, barrel = 3.35, 1.32
    # The boiler with its bands, the smokebox and the raised firebox behind it.
    bands = [(0, barrel)]
    if p.level < 1:
        for at in (0.5, 1.9, 3.3, 4.7):
            bands += [(at, barrel), (at, barrel + 0.05, "brass"), (at + 0.16, barrel + 0.05, "brass"), (at + 0.16, barrel, "brass")]
    bands.append((5.3, barrel, "livery"))
    p.lathe((-1.9, y, 0), (9, y, 0), bands, p.at(18, 9, 6), "livery")
    p.lathe((3.4, y, 0), (9, y, 0), [(0, barrel + 0.12), (1.85, barrel + 0.12)], p.at(18, 9, 6), "black", first=True, last=True)
    if p.level < 1:
        p.lathe((5.25, y, 0), (9, y, 0), [(0, 1.05), (0.1, 0.95)], 16, "black")
        r, x = 0.95, 5.36
        p.picture([(x, y - r, r), (x, y - r, -r), (x, y + r, -r), (x, y + r, r)], "smoke-door")
    p.box((3.5, 1.3, -1.3), (5.15, y, 1.3), "black")
    p.box((-4.1, 1.0, -1.42), (-1.85, y + 0.2, 1.42), "livery")
    p.lathe((-4.1, y + 0.2, 0), (9, y + 0.2, 0), [(0, 1.42), (2.25, 1.42)], p.at(18, 9, 6), "livery", first=True, last=True)
    if p.level < 1:
        for at in (0.0, 2.05):
            p.lathe((-4.1 + at, y + 0.2, 0), (9, y + 0.2, 0), [(0, 1.42), (0, 1.48), (0.2, 1.48), (0.2, 1.42)], 18, "brass")
    # Chimney, dome and safety valve.
    p.lathe((4.35, 4.5, 0), (4.35, 9, 0), [(0, 0.72), (0.35, 0.5), (0.5, 0.42), (2.35, 0.5), (2.4, 0.72, "copper"), (2.75, 0.66, "copper"), (3.0, 0.5, "copper")] if p.level < 1
            else [(0, 0.5), (2.35, 0.5), (3.0, 0.66, "copper")], p.at(14, 7, 4), "black", last="soot")
    p.lathe((1.2, 4.45, 0), (1.2, 9, 0), [(0, 0.85), (0.2, 0.66), (0.95, 0.62), (1.3, 0.42), (1.45, 0.0)] if p.level < 2 else [(0, 0.7), (1.4, 0.4)], p.at(14, 7, 4), "brass", last=p.level > 1)
    if p.level < 2:
        p.lathe((-3.0, 4.75, 0), (-3.0, 9, 0), [(0, 0.45), (0.3, 0.3), (0.9, 0.22), (1.0, 0.34)], p.at(10, 6), "brass", last=True)
    # Frames, footplate, splashers and wheels.
    for side in (-1, 1):
        z0, z1 = sorted((side * 1.62, side * 1.8))
        p.box((-half + 0.5, 1.3, z0), (half - 0.6, 1.95, z1), "livery-dark", bottom=p.level < 2)
        if p.level < 2:
            for x in (3.7, -0.4, -4.6):
                p.box((x - 0.45, 0.75, z0), (x + 0.45, 1.3, z1), "livery-dark", bottom=True)
        if p.level < 1:
            for x in (3.7, -0.4, -4.6):
                p.box((x - 0.2, 0.85, z1 if side > 0 else z0 - 0.1), (x + 0.2, 1.25, z1 + 0.1 if side > 0 else z0), "brass", bottom=True)
                p.box((x - 0.55, 2.0, min(side * 1.68, side * 1.76)), (x + 0.55, 2.15, max(side * 1.68, side * 1.76)), "steel")
        wheel(p, -0.4, 1.7, side)
        if p.level < 2:
            wheel(p, 3.7, 1.0, side)
            wheel(p, -4.6, 1.0, side)
        # The splasher over the driving wheel: an arch with a brass edge.
        steps = p.at(10, 5, 3)
        inner, outer = side * 1.35, side * 1.98
        arc = [(-0.4 + 1.95 * math.cos(math.pi * i / steps), 1.95 + 1.62 * math.sin(math.pi * i / steps)) for i in range(steps + 1)]
        for (x0, y0), (x1, y1) in zip(arc, arc[1:]):
            strip = [(x0, y0, inner), (x0, y0, outer), (x1, y1, outer), (x1, y1, inner)]
            p.poly(strip if side < 0 else strip[::-1], "livery")
        face = [(x, y0, outer) for x, y0 in arc]
        p.poly(face if side > 0 else face[::-1], "livery")
        if p.level < 1:
            for (x0, y0), (x1, y1) in zip(arc, arc[1:]):
                p.beam((x0, y0, outer), (x1, y1, outer), 0.1, 0.1, "brass", caps=False)
            # Cylinder, rods and handrail.
            p.lathe((2.7, 1.55, side * 2.0), (9, 1.55, side * 2.0), [(0, 0.38), (1.5, 0.38)], 10, "black", first=True, last=True)
            p.beam((2.7, 1.55, side * 2.05), (-0.1, 1.15, side * 2.05), 0.1, 0.2, "steel")
            p.beam((-1.7, 4.25, side * 1.32), (3.5, 4.25, side * 1.32), 0.07, 0.07, "steel")
    p.box((-half + 0.35, 1.85, -1.85), (half - 0.35, 2.0, 1.85), "black", bottom=p.level < 2)
    # The weatherboard with two round lights, side sheets and the crew.
    p.box((-4.25, 2.0, -1.7), (-4.1, 5.95, 1.7), "livery")
    if p.level < 2:
        for side in (-1, 1):
            p.box((-6.2, 2.0, min(side * 1.6, side * 1.72)), (-4.25, 3.25, max(side * 1.6, side * 1.72)), "livery")
    if p.level < 1:
        for z in (-0.95, 0.95):
            for x, way in ((-4.09, 1), (-4.26, -1)):
                p.lathe((x, 5.2, z), (x + way, 5.2, z), [(0, 0.42), (0.03, 0.42), (0.04, 0.34, "brass")], 12, "brass", last="glass")
        p.beam((-4.18, 5.95, -1.8), (-4.18, 5.95, 1.8), 0.24, 0.1, "brass")
        crew(p, -5.1, 2.0, -0.85, "cloth-blue")
        crew(p, -5.5, 2.0, 0.8, "cloth-brown")
        p.lathe((half - 0.5, 2.0, 0), (half - 0.5, 9, 0), [(0, 0.3), (0.55, 0.3), (0.75, 0.12)], 8, "black", last="brass")
        p.lathe((half - 0.22, 2.32, 0), (half, 2.32, 0), [(0, 0.24), (0.06, 0.22)], 8, "brass", last="lamp")
    buffers(p, half - 0.45, 1)
    return {"axles": [3.7, -0.4, -4.6], "wheelRadii": [1.0, 1.7, 1.0], "chimney": [4.35, 7.5, 0.0]}


def crew(p, x, y, z, coat):
    p.lathe((x, y, z), (x, y + 3, z), [(0, 0.34), (1.0, 0.36), (1.65, 0.42), (1.95, 0.2)], 7, coat)
    p.ball((x, y + 2.25, z), (0.26, 0.3, 0.26), 7, 4, "skin")
    p.lathe((x, y + 2.35, z), (x, y + 3, z), [(0, 0.36), (0.04, 0.3), (0.25, 0.24)], 7, "soot", last=True)


def tender(p):
    half = TENDER / 2
    for side in (-1, 1):
        z0, z1 = sorted((side * 1.55, side * 1.75))
        p.box((-half + 0.5, 1.2, z0), (half - 0.3, 1.95, z1), "livery-dark", bottom=p.level < 2)
        for x in (2.7, 0.0, -2.7) if p.level < 2 else ():
            wheel(p, x, 1.0, side)
            if p.level < 1:
                p.box((x - 0.35, 0.8, z0), (x + 0.35, 1.2, z1), "livery-dark", bottom=True)
                p.box((x - 0.6, 2.0, z0), (x + 0.6, 2.14, z1), "steel")
    p.box((-half + 0.35, 1.8, -1.8), (half - 0.15, 1.98, 1.8), "black", bottom=p.level < 2)
    # The tank: panels under a flared rim, open towards the engine.
    x0, x1, z, top = -half + 0.6, half - 1.5, 1.62, 3.75
    p.box((x0, 1.98, -z), (x1, top, z), "livery", top="soot")
    p.box((x1, 1.98, -z), (x1 + 0.9, 3.0, z), "livery", top="soot")
    if p.level < 2:
        flare = 0.22
        for a, b in (((x0, z), (x1, z)), ((x1, -z), (x0, -z)), ((x0, -z), (x0, z))):
            out = v(b[1] - a[1], 0, a[0] - b[0]).normalized() * -flare
            low = [v(a[0], top - 0.15, a[1]), v(b[0], top - 0.15, b[1])]
            high = [point + out + UP * 0.5 for point in low]
            p.poly([low[0], low[1], high[1], high[0]], "livery")
            p.poly([low[1], low[0], high[0], high[1]], "livery-dark")
    if p.level < 1:
        for side in (-1, 1):
            for a, b in ((x0 + 0.15, -0.35), (-0.15, x1 - 0.15)):
                out = side * (z + 0.03)
                for y0 in (2.15, 3.35):
                    p.beam((a, y0, out), (b, y0, out), 0.05, 0.06, "brass", caps=False)
                for x in (a, b):
                    p.beam((x, 2.15, out), (x, 3.35, out), 0.05, 0.06, "brass", up=(1, 0, 0), caps=False)
        p.box((x0 - 0.02, 3.75, -0.7), (x0 + 1.1, 4.25, 0.7), "livery-dark")
    p.heap(x0 + (1.2 if p.level < 1 else 0.2), x1 + 0.1, -z + 0.1, z - 0.1, top - 0.05, 1.0, "coal", "tender")
    buffers(p, -half + 0.45, -1)
    return {"axles": [2.7, 0.0, -2.7], "wheelRadii": [1.0, 1.0, 1.0]}


def chassis(p, solebar="dark-oak"):
    """What every wagon stands on."""
    half = WAGON / 2
    for side in (-1, 1):
        z0, z1 = sorted((side * 1.42, side * 1.62))
        p.box((-half + 0.7, 1.25, z0), (half - 0.7, 1.75, z1), solebar, bottom=p.level < 1)
        if p.level < 2:
            for x in (4.2, -4.2):
                wheel(p, x, 0.85, side)
        if p.level < 1:
            for x in (4.2, -4.2):
                p.poly([(x - 0.5, 1.25, side * 1.6), (x + 0.5, 1.25, side * 1.6), (x + 0.14, 0.7, side * 1.6), (x - 0.14, 0.7, side * 1.6)][:: -side], "iron")
                p.box((x - 0.18, 0.68, min(side * 1.55, side * 1.72)), (x + 0.18, 1.0, max(side * 1.55, side * 1.72)), "iron")
                p.beam((x - 0.9, 1.3, side * 1.68), (x, 1.05, side * 1.68), 0.1, 0.12, "iron")
                p.beam((x + 0.9, 1.3, side * 1.68), (x, 1.05, side * 1.68), 0.1, 0.12, "iron")
    if p.level < 1:
        for x in (-2.2, 2.2):
            p.box((x - 0.12, 1.3, -1.45), (x + 0.12, 1.7, 1.45), solebar)
    for end in (-1, 1):
        buffers(p, end * (half - 0.45), end)
    return {"axles": [4.2, -4.2], "wheelRadii": [0.85, 0.85]}


def coach(p):
    """Three stage-coach bodies in one frame, their luggage on the roof."""
    info = chassis(p)
    x1, floor, eave = 6.3, 1.75, 4.45
    section = [(1.5, floor), (1.88, 2.55), (1.95, 3.15), (1.9, eave)] if p.level < 1 else [(1.75, floor), (1.92, eave)]
    share = [(y - floor) / (eave - floor) for _, y in section]
    px, py, width, height, _ = A["DECALS"]["coach"]
    gutter, edge = A["GUTTER"], A["EDGE"]
    for i in range(3):
        a, b = -x1 + 4.2 * i, -x1 + 4.2 * (i + 1)
        for (z0, y0), (z1, y1), s0, s1 in zip(section, section[1:], share, share[1:]):
            out = Vector((0, z0 - z1, y1 - y0)).normalized()
            for side in (-1, 1):
                corners = [(a, y0, z0), (b, y0, z0), (b, y1, z1), (a, y1, z1)]
                left, right = (px + gutter) / edge, (px + width - gutter) / edge
                rows = [1 - (py + gutter + (1 - s) * (height - 2 * gutter)) / edge for s in (s0, s1)]
                uvs = [(left, rows[0]), (right, rows[0]), (right, rows[1]), (left, rows[1])]
                points = [v(x, y, z * side) for x, y, z in corners]
                if side < 0:
                    points, uvs = points[::-1], uvs[::-1]
                p.add(points, [Vector((0, out.y, out.z * side))] * 4, uvs)
    for side in (-1, 1):
        ring = [(side * x1, y, z * s) for z, y, s in [(z, y, 1) for z, y in section] + [(z, y, -1) for z, y in section[::-1]]]
        p.poly(ring[::-1] if side > 0 else ring, "maroon")
        if p.level < 2:
            p.onto(side * x1, 2.0, 0, "+x" if side > 0 else "-x", 3.3, 2.4, "coach-end")
    # The roof is a shallow arch that overhangs.
    steps = p.at(6, 3, 2)
    arch = [(2.12 * math.cos(math.pi * i / steps), eave + 0.02 + 0.72 * math.sin(math.pi * i / steps)) for i in range(steps + 1)]
    x = x1 + 0.2
    for (z0, y0), (z1, y1) in zip(arch, arch[1:]):
        normals = [(0, y / 2, z) for z, y in ((z0, (y0 - eave) * 6), (z0, (y0 - eave) * 6), (z1, (y1 - eave) * 6), (z1, (y1 - eave) * 6))]
        p.poly([(-x, y0, z0), (x, y0, z0), (x, y1, z1), (-x, y1, z1)], "lead", normals if p.level < 2 else None)
    for side in (-1, 1):
        ring = [(side * x, y, z) for z, y in arch]
        p.poly(ring[::-1] if side > 0 else ring, "maroon")
    if p.level < 1:
        for z in (-1.0, 1.0):
            p.beam((-5.6, 5.35, z), (1.4, 5.35, z), 0.06, 0.06, "brass")
            for at in (-5.6, -2.1, 1.4):
                p.beam((at, 4.95, z), (at, 5.35, z), 0.06, 0.06, "brass", up=(1, 0, 0))
        for i, (at, long, high, wide, cell) in enumerate(((-4.7, 1.2, 0.55, 1.0, "dark-oak"), (-3.2, 0.9, 0.75, 1.2, "oak"), (-1.6, 1.4, 0.5, 0.9, "cloth-brown"), (0.3, 0.9, 0.6, 1.1, "maroon"))):
            z = between(-0.25, 0.25, "luggage", i)
            p.box((at - long / 2, 5.05, z - wide / 2), (at + long / 2, 5.1 + high, z + wide / 2), cell)
        for at in (-4.2, 0.0, 4.2):
            p.lathe((at + 0.8, 5.0, 0), (at + 0.8, 9, 0), [(0, 0.16), (0.3, 0.14), (0.34, 0.2), (0.44, 0.05)], 6, "iron", last=True)
        for side in (-1, 1):
            for i in range(3):
                at = -x1 + 4.2 * (i + 0.5)
                p.box((at - 0.7, 1.32, min(side * 1.6, side * 2.0)), (at + 0.7, 1.42, max(side * 1.6, side * 2.0)), "dark-oak", bottom=True)
    return info | {"doors": [[round(-x1 + 4.2 * (i + 0.5), 3), 1.42, side * 1.9] for i in range(3) for side in (1, -1)], "seats": 20}


def timber(p):
    info = chassis(p)
    p.box((-6.45, 1.75, -1.85), (6.45, 2.02, 1.85), "planks", bottom=p.level < 1, turn=True)
    for x in (-5.6, -1.9, 1.9, 5.6) if p.level < 2 else ():
        p.box((x - 0.2, 2.02, -1.8), (x + 0.2, 2.25, 1.8), "dark-oak")
        for z in (-1.75, 1.75):
            p.box((x - 0.13, 1.9, z - 0.13), (x + 0.13, 4.0, z + 0.13), "iron")
    return info | {"load": {"at": [0.0, 2.25, 0.0], "size": [12.0, 1.75, 3.2]}}


def logs_load(p):
    """Trunks between the stakes of a timber flat."""
    radius = 0.55
    for i, (y, z) in enumerate(((0, -1.08), (0, 0.02), (0, 1.1), (0.92, -0.52), (0.92, 0.6))):
        a, b = -5.9 + between(-0.4, 0.4, "log", i, 0), 5.9 + between(-0.4, 0.4, "log", i, 1)
        r = radius * between(0.9, 1.06, "log", i, 2)
        trunk(p, (a, 2.25 + radius + y, z), (b, 2.25 + radius + y, z), r)
    return {}


def trunk(p, a, b, radius, sides=(9, 5, 4)):
    n = p.at(*sides)
    length = (v(b) - v(a)).length
    p.lathe(a, b, [(0, radius), (length, radius * 0.92)], n, "bark", first="lumber" if p.level else False, last="lumber" if p.level else False)
    if p.level < 1:
        a, b = v(a), v(b)
        along = (b - a).normalized()
        side = along.cross(UP).normalized()
        above = side.cross(along)
        log_end(p, a, side * -radius, above * radius)
        log_end(p, b, side * radius * 0.92, above * radius * 0.92)


def log_end(p, middle, s, t):
    """The sawn end of a trunk; ``s`` is to the left of who looks at it, ``t`` up."""
    px, py, width, height, _ = A["DECALS"]["log-end"]
    reach = (width / 2 - A["GUTTER"]) / A["EDGE"]
    ways = [(math.cos(math.pi * i / 4), math.sin(math.pi * i / 4)) for i in range(8)]
    points = [middle - s * c + t * h for c, h in ways]
    normal = (points[2] - points[0]).cross(points[4] - points[0]).normalized()
    p.add(points, [normal] * 8, [((px + width / 2) / A["EDGE"] + c * reach, 1 - (py + height / 2) / A["EDGE"] + h * reach) for c, h in ways])


def ore(p):
    """A hopper of upright boards that narrows to its floor doors."""
    info = chassis(p)
    hopper(p, 6.3, 1.98, 4.75, 1.25, 1.55, 3.7, "planks", "rust")
    return info | {"load": {"at": [0.0, 3.2, 0.0], "size": [12.2, 1.2, 3.6]}}


def hopper(p, x1, z1, x0, z0, low, high, cell, trim):
    top = [(-x1, high, z1), (x1, high, z1), (x1, high, -z1), (-x1, high, -z1)]
    foot = [(-x0, low, z0), (x0, low, z0), (x0, low, -z0), (-x0, low, -z0)]
    for i in range(4):
        j = (i + 1) % 4
        p.poly([foot[i], foot[j], top[j], top[i]], cell)
        if p.level < 2:
            p.beam(v(top[i]) + UP * 0.06, v(top[j]) + UP * 0.06, 0.24, 0.2, trim, caps=False)
    inner = [(x * 0.965, high - 0.45, z * 0.93) for x, _, z in top]
    if p.level < 1:
        for i in range(4):
            j = (i + 1) % 4
            p.poly([v(top[j]), v(top[i]), v(inner[i]), v(inner[j])], "dark-oak")
        for at in (-4.0, 0.0, 4.0):
            for side in (-1, 1):
                share = at / x1
                p.beam((share * x0, low, side * (z0 + 0.03)), (at, high, side * (z1 + 0.05)), 0.24, 0.1, trim, up=(0, 0, side), caps=False)
    p.poly(inner, "soot")


def heap_load(cell, key):
    def build(p):
        p.heap(-6.05, 6.05, -1.8, 1.8, 3.3, 1.05, cell, key, steps=(7, 3))
        return {}
    return build


def coal_wagon(p):
    """A tarred wagon with raised ends and iron straps."""
    info = chassis(p)
    x, z, floor, side_top = 6.35, 1.9, 1.7, 3.65
    p.box((-x, floor, -z), (x, side_top, z), "tarred", top="soot", bottom=p.level < 1)
    if p.level < 2:
        for end in (-1, 1):
            a, b = sorted((end * x, end * (x - 0.2)))
            p.box((a, side_top, -z), (b, side_top + 0.45, z), "tarred")
        for side in (-1, 1):
            a, b = sorted((side * z, side * (z - 0.18)))
            p.box((-x + 0.2, side_top, a), (x - 0.2, side_top + 0.12, b), "iron")
    if p.level < 1:
        for side in (-1, 1):
            for at in (-6.2, -3.9, -1.0, 1.0, 3.9, 6.2):
                a, b = sorted((side * z, side * (z + 0.07)))
                p.box((at - 0.1, floor, a), (at + 0.1, side_top + 0.1, b), "iron")
            # A white diamond says what it is.
            out = side * (z + 0.03)
            diamond = [(0.0, 2.05, out), (0.62, 2.68, out), (0.0, 3.3, out), (-0.62, 2.68, out)]
            p.poly(diamond if side > 0 else diamond[::-1], "white")
    return info | {"load": {"at": [0.0, 3.3, 0.0], "size": [12.1, 1.05, 3.6]}}


def van(p):
    info = chassis(p)
    x, z, floor, eave = 6.3, 1.9, 1.75, 4.4
    p.box((-x, floor, -z), (x, eave, z), "planks", bottom=p.level < 1)
    steps = p.at(6, 3, 2)
    arch = [(2.08 * math.cos(math.pi * i / steps), eave + 0.85 * math.sin(math.pi * i / steps)) for i in range(steps + 1)]
    for (z0, y0), (z1, y1) in zip(arch, arch[1:]):
        p.poly([(-x - 0.2, y0, z0), (x + 0.2, y0, z0), (x + 0.2, y1, z1), (-x - 0.2, y1, z1)], "canvas")
    for side in (-1, 1):
        ring = [(side * (x + 0.01), y, zz) for zz, y in arch]
        p.poly(ring[::-1] if side > 0 else ring, "planks")
        if p.level < 2:
            p.onto(0, floor + 0.05, side * z, "+z" if side > 0 else "-z", 3.0, 2.55, "van-door")
        if p.level < 1:
            out = side * (z + 0.05)
            for a in (-6.2, -1.7, 1.7, 6.2):
                p.beam((a, floor, out), (a, eave, out), 0.2, 0.12, "dark-oak", up=(1, 0, 0), caps=False)
            for a, b in ((-6.1, -1.8), (6.1, 1.8)):
                p.beam((a, floor + 0.1, out), (b, eave - 0.1, out), 0.12, 0.18, "dark-oak", caps=False)
            for a, b in ((-6.3, -1.6), (1.6, 6.3)):
                p.beam((a, eave - 0.06, out), (b, eave - 0.06, out), 0.12, 0.2, "dark-oak", caps=False)
    return info | {"doors": [[0.0, floor, z], [0.0, floor, -z]]}


# -- the line ---------------------------------------------------------------------------------------------------------


def track(p):
    """Ten metres of ballast, sleepers and rails, to be bent along a line. The bed is y = 0."""
    half, top = TRACK / 2, 0.45
    if p.level > 0:
        z = 2.5
        p.picture([(-half, top, z), (half, top, z), (half, top, -z), (-half, top, -z)], "track")
        for side in (-1, 1):
            slope = [(-half, -0.35, side * 3.5), (half, -0.35, side * 3.5), (half, top, side * z), (-half, top, side * z)]
            p.poly(slope if side > 0 else slope[::-1], "ballast")
        for z in (-GAUGE / 2, GAUGE / 2) if p.level < 2 else ():
            p.poly([(-half, RAIL_TOP, z + 0.12), (half, RAIL_TOP, z + 0.12), (half, RAIL_TOP, z - 0.12), (-half, RAIL_TOP, z - 0.12)], "rail")
        return {"unit": TRACK}
    p.poly([(-half, top, 2.5), (half, top, 2.5), (half, top, -2.5), (-half, top, -2.5)], "gravel")
    for side in (-1, 1):
        slope = [(-half, -0.35, side * 3.5), (half, -0.35, side * 3.5), (half, top, side * 2.5), (-half, top, side * 2.5)]
        p.poly(slope if side > 0 else slope[::-1], "gravel")
    count = 6
    for i in range(count):
        x = -half + TRACK * (i + 0.5) / count + between(-0.05, 0.05, "sleeper", i)
        p.box((x - 0.33, 0.4, -2.05), (x + 0.33, 0.64, 2.05), "sleeper" if i % 3 else "dark-oak")
    for z in (-GAUGE / 2, GAUGE / 2):
        p.poly([(-half, RAIL_TOP, z + 0.13), (half, RAIL_TOP, z + 0.13), (half, RAIL_TOP, z - 0.13), (-half, RAIL_TOP, z - 0.13)], "rail")
        p.poly([(-half, 0.6, z + 0.17), (half, 0.6, z + 0.17), (half, RAIL_TOP, z + 0.13), (-half, RAIL_TOP, z + 0.13)], "rail-side")
        p.poly([(half, 0.6, z - 0.17), (-half, 0.6, z - 0.17), (-half, RAIL_TOP, z - 0.13), (half, RAIL_TOP, z - 0.13)], "rail-side")
    return {"unit": TRACK}


def buffer_stop(p):
    """The end of a line that ends here: a timber frame against the rails, which come from -x."""
    for z in (-1.25, 1.25):
        p.box((-0.2, 0.0, z - 0.2), (0.2, 2.9, z + 0.2), "dark-oak")
        if p.level < 2:
            p.beam((0.1, 2.5, z), (2.4, 0.2, z), 0.32, 0.32, "dark-oak")
        if p.level < 1:
            p.beam((-0.1, 1.7, z), (-1.7, 0.6, z), 0.22, 0.24, "rust")
            p.lathe((-0.75, 2.3, z * 0.9), (-3, 2.3, z * 0.9), [(0, 0.2), (0.3, 0.18), (0.3, 0.38), (0.42, 0.34)], 8, "iron", last=True)
    p.box((-0.6, 1.95, -1.95), (-0.2, 2.65, 1.95), "red", bottom=p.level < 2)
    if p.level < 1:
        p.box((-0.63, 2.1, -0.4), (-0.58, 2.5, 0.4), "white")
        p.lathe((-0.4, 2.65, 0), (-0.4, 9, 0), [(0, 0.16), (0.35, 0.16), (0.5, 0.06)], 7, "iron", last="lamp")
    return {}


def lever(p):
    """The lever beside a pair of points, its weight and lamp; the track is towards -z."""
    p.box((-0.7, -0.4, -0.35), (0.7, 0.4, 0.35), "dark-oak")
    p.beam((0, 0.35, 0), (0.75, 2.2, 0), 0.14, 0.14, "iron")
    p.ball((0.62, 1.85, 0), (0.34, 0.34, 0.34), p.at(8, 5, 4), p.at(4, 2, 2), "red")
    if p.level < 2:
        p.beam((-0.5, 0.3, 0), (-0.5, 2.6, 0), 0.12, 0.12, "iron", up=(1, 0, 0))
        p.box((-0.75, 2.2, -0.25), (-0.25, 2.8, 0.25), "white")
        p.box((-0.78, 2.35, -0.12), (-0.22, 2.65, 0.12), "red")
    return {}


def diamond(p):
    """The boarded floor where two lines cross on the level at any angle; both lines' rails run through it."""
    sides, radius, top = p.at(12, 8, 6), 5.6, 0.84
    ring = [(radius * math.cos(2 * math.pi * (i + 0.5) / sides), radius * math.sin(2 * math.pi * (i + 0.5) / sides)) for i in range(sides)]
    p.poly([(x, top, -z) for x, z in ring], "planks" if p.level < 1 else "sleeper")
    for a, b in zip(ring, ring[1:] + ring[:1]):
        p.poly([(a[0], -0.3, -a[1]), (b[0], -0.3, -b[1]), (b[0], top, -b[1]), (a[0], top, -a[1])], "dark-oak")
    return {}


# -- signals. The track runs towards +x and lies on the signal's +z side; a driver comes from -x ----------------------


ARM_REACH = 3.9


def signal_post(p, high, wide):
    """A tapered timber post on a stone foot, with its ladder, lamp bracket and finial."""
    p.box((-0.75, -1.0, -0.75), (0.75, 0.35, 0.75), "stone", top="coping")
    p.lathe((0, 0.3, 0), (0, 30, 0), [(0, wide, "black"), (1.6, wide * 0.96, "white"), (high, wide * 0.7, "white")], 4, "white", phase=math.pi / 4)
    p.lathe((0, high + 0.3, 0), (0, 30, 0), [(0, wide * 1.05), (0.25, wide * 1.05), (1.3, 0.0)], p.at(6, 4, 4), "red", first=p.level < 1)
    if p.level < 1:
        for z in (-0.3, 0.3):
            p.beam((1.35, 0.2, z), (0.45, high - 0.6, z), 0.09, 0.09, "iron", caps=False)
        steps = int(high / 0.75)
        for i in range(1, steps):
            share = i / steps
            p.beam((1.35 - 0.9 * share, 0.2 + (high - 0.8) * share, -0.3), (1.35 - 0.9 * share, 0.2 + (high - 0.8) * share, 0.3), 0.07, 0.07, "iron", caps=False)


def block_signal(p):
    """The post of a block signal; its arm hangs at ``arm``."""
    high = 9.2
    signal_post(p, high, 0.42)
    return {"arm": [-0.45, high - 0.75, 0.0]}


def junction_signal(p):
    """The post of a junction signal: taller, with a landing and a white diamond under the arm."""
    high = 12.0
    signal_post(p, high, 0.5)
    y, r = high - 4.0, 1.35
    p.poly([(-0.5, y, -r), (-0.5, y - r, 0), (-0.5, y, r), (-0.5, y + r, 0)], "white")
    p.poly([(-0.42, y + r, 0), (-0.42, y, r), (-0.42, y - r, 0), (-0.42, y, -r)], "black")
    if p.level < 2:
        k = 0.62
        p.poly([(-0.53, y, -r * k), (-0.53, y - r * k, 0), (-0.53, y, r * k), (-0.53, y + r * k, 0)], "black")
        p.box((-0.2, y - 2.0, -1.1), (1.7, y - 1.85, 1.1), "tarred", bottom=True)
    if p.level < 1:
        for z in (-1.05, 1.05):
            p.beam((1.65, y - 1.85, z), (1.65, y - 0.7, z), 0.08, 0.08, "iron", up=(1, 0, 0))
            p.beam((0.0, y - 0.75, z), (1.65, y - 0.75, z), 0.08, 0.08, "iron")
        p.beam((1.65, y - 0.75, -1.05), (1.65, y - 0.75, 1.05), 0.08, 0.08, "iron")
    return {"arm": [-0.5, high - 0.75, 0.0]}


def signal_arm(clear):
    """A semaphore's arm from its pivot at the origin, level for danger and lowered for clear, and its lamp."""
    def build(p):
        turn = math.radians(-52 if clear else 0)

        def at(x, along, up):
            # The arm reaches away from the track, to the left of a driver.
            return (x, up * math.cos(turn) + along * math.sin(turn), -(along * math.cos(turn) - up * math.sin(turn)))

        def board(a, b, low, high, front, back, x0=-0.1, x1=0.1):
            corners = [(a, low[0]), (b, high[0]), (b, high[1]), (a, low[1])]
            face = [at(x0, along, up) for along, up in corners]
            rear = [at(x1, along, up) for along, up in corners]
            p.poly(face[::-1], front)
            p.poly(rear, back)
            for i in range(4):
                j = (i + 1) % 4
                p.poly([face[i], face[j], rear[j], rear[i]], front)

        tip, root = 0.62, 0.44
        w = lambda along: root + (tip - root) * along / ARM_REACH
        cuts = [(-0.5, 2.6, "red", "white"), (2.6, 3.2, "white", "black"), (3.2, ARM_REACH, "red", "white")] if p.level < 2 else [(-0.5, ARM_REACH, "red", "white")]
        for a, b, front, back in cuts:
            board(a, b, (-w(a), w(a)), (-w(b), w(b)), front, back)
        # The lamp stands still, towards the track.
        light = "clear-light" if clear else "danger-light"
        p.box((-0.3, -0.5, 0.55), (0.35, 0.45, 1.35), "black", bottom=True)
        p.lathe((-0.3, 0, 0.95), (-9, 0, 0.95), [(0, 0.42), (0.22, 0.36)], p.at(8, 6, 4), light, last=light)
        if p.level < 1:
            p.beam((0, 0, 0), (0, 0, 0.6), 0.2, 0.2, "iron")
            p.lathe((0, 0.45, 0.95), (0, 9, 0.95), [(0, 0.3), (0.35, 0.12)], 6, "black", last=True)
        return {"axis": "+X"}
    return build


# -- stations ---------------------------------------------------------------------------------------------------------


def lamp(p, x, z, y=PLATFORM_TOP, high=3.6):
    p.beam((x, y, z), (x, y + high, z), 0.16, 0.16, "livery-dark", up=(1, 0, 0), caps=False)
    if p.level < 1:
        p.lathe((x, y, z), (x, y + 9, z), [(0, 0.3), (0.5, 0.16)], 6, "livery-dark")
        p.beam((x - 0.4, y + high - 0.5, z), (x + 0.4, y + high - 0.5, z), 0.07, 0.07, "livery-dark")
        p.lathe((x, y + high, z), (x, y + 9, z), [(0, 0.2), (0.6, 0.36)], 6, "lamp")
        p.lathe((x, y + high + 0.6, z), (x, y + 9, z), [(0, 0.42), (0.32, 0.12), (0.5, 0.0)], 6, "livery-dark")
    else:
        p.box((x - 0.3, y + high, z - 0.3), (x + 0.3, y + high + 0.8, z + 0.3), "lamp")


def platform(p):
    """Fifteen metres of platform beside the track, whose middle runs 6.2 m towards +z."""
    half, top = PLATFORM / 2, PLATFORM_TOP
    p.box((-half, -1.0, -2.7), (half, top, 2.7), "stone", top="flags", sides="stone") if p.level < 1 else p.box((-half, -1.0, -2.7), (half, top, 2.7), "stone", top="flags")
    p.box((-half, top - 0.22, 2.1), (half, top + 0.05, 2.85), "coping", bottom=p.level < 1)
    if p.level < 1:
        p.poly([(-half, top + 0.06, 1.95), (half, top + 0.06, 1.95), (half, top + 0.06, 1.8), (-half, top + 0.06, 1.8)], "white")
        for i in range(6):
            x = -half + PLATFORM * (i + 0.5) / 6
            p.beam((x, top, -2.5), (x, top + 1.25, -2.5), 0.14, 0.14, "white", up=(1, 0, 0))
        for y in (0.45, 0.95):
            p.beam((-half, top + y, -2.5), (half, top + y, -2.5), 0.08, 0.14, "white", caps=False)
        # A bench.
        p.box((3.0, top + 0.45, -1.9), (5.4, top + 0.55, -1.3), "oak", bottom=True)
        p.box((3.0, top + 0.7, -1.95), (5.4, top + 1.15, -1.85), "oak")
        for x in (3.2, 5.2):
            p.box((x - 0.08, top, -1.9), (x + 0.08, top + 1.15, -1.4), "iron")
        barrel(p, -4.2, top, -1.7)
        barrel(p, -5.1, top, -1.45)
    if p.level < 2:
        lamp(p, 0.0, -1.7)
    return {"unit": PLATFORM, "platform": {"top": PLATFORM_TOP, "edge": 2.85, "trackMiddle": 6.2}}


def platform_end(p):
    """The ramp a platform ends in; it meets a platform's unit at x = 0 and falls towards +x."""
    top, x1 = PLATFORM_TOP, 5.0
    p.poly([(0, -1, 2.7), (x1, -1, 2.7), (x1, 0.1, 2.7), (0, top, 2.7)], "stone")
    p.poly([(x1, -1, -2.7), (0, -1, -2.7), (0, top, -2.7), (x1, 0.1, -2.7)], "stone")
    p.poly([(0, top, 2.7), (x1, 0.1, 2.7), (x1, 0.1, -2.7), (0, top, -2.7)], "flags")
    p.poly([(x1, -1, 2.7), (x1, -1, -2.7), (x1, 0.1, -2.7), (x1, 0.1, 2.7)], "stone")
    if p.level < 1:
        p.beam((0.2, top, -2.5), (0.2, top + 1.25, -2.5), 0.16, 0.16, "white", up=(1, 0, 0))
        p.box((0.05, top, 0.9), (0.2, top + 2.0, 1.05), "dark-oak")
        p.box((0.2, top + 1.2, 0.3), (0.28, top + 1.9, 1.7), "white", bottom=True)
    return {"length": x1}


def shelter(p):
    """A waiting shelter for the platform across the tracks, on a platform's middle and open to the track."""
    y, x0, x1, z0, z1 = PLATFORM_TOP, -5.0, 5.0, -2.45, 0.35
    p.box((x0, y, z0), (x1, y + 3.0, z0 + 0.2), "planks" if p.level < 1 else "oak")
    for x in (x0, x1 - 0.2):
        p.box((x, y, z0), (x + 0.2, y + 3.0, z1 - 0.6), "planks" if p.level < 1 else "oak")
    # A roof that rises to the track, and a valance along it.
    p.poly([(x0 - 0.5, y + 3.0, z0 - 0.4), (x0 - 0.5, y + 4.1, z1 + 0.9), (x1 + 0.5, y + 4.1, z1 + 0.9), (x1 + 0.5, y + 3.0, z0 - 0.4)], "slate")
    p.poly([(x1 + 0.5, y + 2.8, z0 - 0.4), (x1 + 0.5, y + 3.9, z1 + 0.9), (x0 - 0.5, y + 3.9, z1 + 0.9), (x0 - 0.5, y + 2.8, z0 - 0.4)], "dark-oak")
    for x, turned in ((x0 - 0.5, False), (x1 + 0.5, True)):
        side = [(x, y + 2.8, z0 - 0.4), (x, y + 3.9, z1 + 0.9), (x, y + 4.1, z1 + 0.9), (x, y + 3.0, z0 - 0.4)]
        p.poly(side[::-1] if turned else side, "cream")
    p.box((x0 - 0.5, y + 3.5, z1 + 0.85), (x1 + 0.5, y + 4.15, z1 + 0.97), "cream", bottom=True)
    p.box((x0 - 0.5, y + 2.8, z0 - 0.45), (x1 + 0.5, y + 3.0, z0 - 0.35), "cream")
    if p.level < 2:
        for x in (x0 + 0.1, 0.0, x1 - 0.1):
            p.beam((x, y, z1 + 0.5), (x, y + 3.75, z1 + 0.5), 0.2, 0.2, "livery-dark", up=(1, 0, 0), caps=False)
    if p.level < 1:
        p.box((x0 + 0.6, y + 0.5, z0 + 0.25), (x1 - 0.6, y + 0.62, z0 + 0.95), "oak", bottom=True)
        for x in (-3.6, 0.0, 3.6):
            p.box((x - 0.08, y, z0 + 0.3), (x + 0.08, y + 0.5, z0 + 0.85), "iron")
        p.box((-1.6, y + 1.7, z0 + 0.2), (1.6, y + 2.4, z0 + 0.27), "white")
        crate(p, 3.4, y, -0.7, 0.8, 0.3)
    return {}


def footbridge(p):
    """A footbridge from platform to platform over two tracks, whose middle is the origin."""
    reach, deck, top = SPACING / 2 + 6.2, 10.0, PLATFORM_TOP
    x = 1.1
    p.box((-x, deck - 0.3, -reach - 1.1), (x, deck, reach + 1.1), "tarred", bottom=True)
    for side in (-1, 1):
        at = side * x
        for y in (deck - 0.35, deck + 1.55):
            p.beam((at, y, -reach - 1.1), (at, y, reach + 1.1), 0.18, 0.24, "bridge-green")
        count = p.at(14, 7, 1)
        long = 2 * reach + 2.2
        for i in range(count):
            a, b = -reach - 1.1 + long * i / count, -reach - 1.1 + long * (i + 1) / count
            if p.level > 1:
                quad = [(at, deck - 0.2, a), (at, deck - 0.2, b), (at, deck + 1.5, b), (at, deck + 1.5, a)]
                p.poly(quad, "bridge-green")
                p.poly(quad[::-1], "bridge-green")
                continue
            low, high = (deck - 0.25, deck + 1.45) if i % 2 else (deck + 1.45, deck - 0.25)
            p.beam((at, low, a), (at, high, b), 0.1, 0.16, "bridge-green", up=(1, 0, 0), caps=False)
    for side in (-1, 1):
        z = side * reach
        for px in (-x, x):
            for pz in (z - 1.0, z + 1.0):
                p.beam((px, top - 0.4, pz), (px, deck - 0.3, pz), 0.26, 0.26, "bridge-green", up=(1, 0, 0), caps=False)
        # The stairs run along the platform.
        foot, head = x + 10.2, x
        for pz in (z - 0.95, z + 0.95):
            p.beam((foot, top + 0.1, pz), (head, deck - 0.1, pz), 0.14, 0.5, "bridge-green")
            if p.level < 1:
                p.beam((foot, top + 1.2, pz), (head, deck + 1.2, pz), 0.09, 0.12, "bridge-green")
                for i in range(6):
                    share = i / 6
                    sx, sy = foot + (head - foot) * share, top + (deck - top) * share
                    p.beam((sx, sy, pz), (sx, sy + 1.15, pz), 0.08, 0.08, "bridge-green", up=(1, 0, 0), caps=False)
        if p.level < 1:
            steps = 16
            for i in range(steps):
                share = (i + 0.5) / steps
                sx, sy = foot + (head - foot) * share, top + (deck - top) * share
                p.box((sx - 0.3, sy - 0.1, z - 0.9), (sx + 0.3, sy, z + 0.9), "oak", bottom=True)
        else:
            quad = [(foot, top, z + 0.9), (foot, top, z - 0.9), (head, deck, z - 0.9), (head, deck, z + 0.9)]
            p.poly(quad, "oak")
            p.poly(quad[::-1], "oak")
    return {}


def barrel(p, x, y, z, radius=0.42, high=1.0, cell="oak"):
    p.lathe((x, y, z), (x, y + 9, z), [(0, radius * 0.84), (high * 0.5, radius), (high, radius * 0.84)], p.at(9, 5, 4), cell, last="dark-oak")


def crate(p, x, y, z, size, turn=0.0, cell="lumber"):
    s = size / 2
    p.box((x - s, y, z - s), (x + s, y + size * 0.85, z + s), cell)


def station_house(p):
    """The station behind the platform's middle: a two-storey block between low wings, and the awning."""
    front, back, floor = -3.1, -10.1, PLATFORM_TOP
    wall, roof = "brick", "slate"
    p.gable(-13, 13, back, front, 4.9, 2.7, wall, roof, over=0.6)
    # The middle block turns its gable to the track.
    p.gable(-4.6, 4.6, back - 0.7, front + 0.5, 7.6, 3.6, wall, roof, over=0.7, along="z")
    if p.level < 2:
        for x0, x1 in ((-13, -4.6), (4.6, 13)):
            p.box((x0 - 0.08, -1.0, back - 0.08), (x1 + 0.08, 0.5, front + 0.08), "stone")
        for x in (-4.6, 4.6):
            p.box((x - 0.28, -1.0, front + 0.05), (x + 0.28, 7.6, front + 0.62), "stone")
            p.box((x - 0.28, -1.0, back - 0.82), (x + 0.28, 7.6, back - 0.25), "stone")
        p.box((-4.75, 4.75, front + 0.4), (4.75, 5.05, front + 0.68), "coping", bottom=p.level < 1)
    face = front + 0.5
    p.chimney(-10.5, -6.6, 5.6, 10.2, 1.6, 1.0, wall, 3)
    p.chimney(10.5, -6.6, 5.6, 10.2, 1.6, 1.0, wall, 3)
    if p.level < 2:
        p.chimney(-3.4, back + 1.2, 8, 13.0, 1.0, 1.4, wall, 1)
        p.chimney(3.4, back + 1.2, 8, 13.0, 1.0, 1.4, wall, 1)
        for wing in ((-12.4, -5.2), (5.2, 12.4)):
            p.row(*wing, 3, 2.0, front, "+z", 1.5, 2.4, "window")
            p.row(*wing, 3, 1.6, back, "-z", 1.5, 2.4, "window")
        p.onto(0, floor, face, "+z", 2.4, 3.1, "door")
        p.onto(-2.9, 2.0, face, "+z", 1.5, 2.4, "window")
        p.onto(2.9, 2.0, face, "+z", 1.5, 2.4, "window")
        for z, side in ((face, "+z"), (back - 0.7, "-z")):
            p.row(-4.2, 4.2, 3, 5.4, z, side, 1.35, 2.0, "window")
        p.onto(0, floor - 0.6, back - 0.7, "-z", 2.4, 3.1, "door")
        for x, side in ((13, "+x"), (-13, "-x")):
            p.row(back + 0.8, front - 0.8, 2, 1.9, x, side, 1.5, 2.4, "window")
        p.onto(0, 8.4, face, "+z", 1.7, 1.7, "clock", off=0.12)
    # The awning on its iron columns, with a cut valance.
    low, high, out = 4.55, 5.0, 2.0
    x = 14.5
    p.poly([(-x, low, out), (x, low, out), (x, high, front), (-x, high, front)], "lead")
    p.poly([(x, low - 0.1, out), (-x, low - 0.1, out), (-x, high - 0.1, front), (x, high - 0.1, front)], "cream")
    p.box((-x, low - 0.5, out), (x, low + 0.02, out + 0.1), "livery", bottom=p.level < 1)
    if p.level < 2:
        for end in (-1, 1):
            corners = [(end * x, low - 0.5, out), (end * x, low - 0.1, front), (end * x, high, front), (end * x, low, out)]
            p.poly(corners if end > 0 else corners[::-1], "livery")
        for at in (-12.5, -7.5, -2.5, 2.5, 7.5, 12.5):
            p.beam((at, floor, 1.6), (at, low - 0.05, 1.6), 0.24, 0.24, "livery", up=(1, 0, 0), caps=False)
            if p.level < 1:
                p.lathe((at, floor, 1.6), (at, floor + 9, 1.6), [(0, 0.3), (0.5, 0.26), (0.6, 0.12)], 6, "livery-dark")
                for way in (-1, 1):
                    p.beam((at, low - 1.0, 1.6), (at + way * 0.9, low - 0.15, 1.6), 0.09, 0.14, "livery", up=(0, 0, 1), caps=False)
    if p.level < 1:
        for i in range(29):
            a = -x + i
            p.poly([(a + 0.08, low - 0.5, out + 0.09), (a + 0.5, low - 0.8, out + 0.09), (a + 0.92, low - 0.5, out + 0.09)], "cream")
        p.box((-3.2, 4.0, front + 0.52), (3.2, 4.45, front + 0.62), "white", bottom=True)
        crate(p, -9.6, floor, -2.2, 1.0)
        crate(p, -8.4, floor, -2.4, 0.8, cell="oak")
        crate(p, -9.5, floor + 0.85, -2.3, 0.7, cell="oak")
        barrel(p, 9.2, floor, -2.3)
        barrel(p, 10.2, floor, -2.4)
        # The forecourt's porch.
        p.gable(-1.9, 1.9, back - 2.6, back - 0.7, 3.6, 1.2, "stone", roof, over=0.3, along="z", ends="low")
        p.onto(0, 0.3, back - 2.6, "-z", 2.4, 3.1, "door")
    return {"doors": [[0.0, floor, round(face, 3)]], "awning": {"from": front, "to": out, "under": low}}


def water_tower(p):
    """The tank that fills the tenders, on a stone base; its arm reaches towards +z."""
    p.box((-2.2, -1.0, -2.2), (2.2, 5.2, 2.2), "stone")
    p.box((-2.45, 5.2, -2.45), (2.45, 5.6, 2.45), "coping", bottom=p.level < 2)
    p.lathe((0, 5.6, 0), (0, 19, 0), [(0, 2.35), (2.6, 2.35)], p.at(14, 8, 6), "iron", last="water")
    if p.level < 2:
        for y in (5.7, 6.8, 8.0):
            p.lathe((0, y, 0), (0, 19, 0), [(0, 2.42), (0.18, 2.42)], p.at(14, 8), "rust")
        p.onto(0, 0, 2.2, "+z", 1.4, 2.6, "gate")
        p.beam((0, 5.0, 2.2), (0, 5.0, 5.4), 0.3, 0.3, "iron")
        p.beam((0, 5.0, 5.3), (0, 3.6, 5.3), 0.36, 0.36, "soot", up=(1, 0, 0))
    if p.level < 1:
        p.onto(0, 3.0, -2.2, "-z", 1.2, 1.8, "arched")
        for x in (-2.2, 2.2):
            p.onto(x, 2.6, 0, "+x" if x > 0 else "-x", 1.2, 1.8, "arched")
        for i in range(8):
            p.beam((-2.7, 0.3 + i * 1.0, -0.35), (-2.7, 0.3 + i * 1.0, 0.35), 0.08, 0.08, "iron")
        for z in (-0.35, 0.35):
            p.beam((-2.7, 0, z), (-2.7, 8.4, z), 0.09, 0.09, "iron", up=(1, 0, 0))
    return {"arm": [0.0, 3.6, 5.3]}


# -- bridges ----------------------------------------------------------------------------------------------------------


def arch(p, z=3.7):
    """One arch of a viaduct between the middles of two piers, its bed at y = 0 and ``z`` to either side."""
    half, low = ARCH / 2, -8.0
    opening, rise, steps = half - 1.4, 5.9, p.at(12, 5, 3)
    ring = [(-opening * math.cos(math.pi * i / steps), low + rise * math.sin(math.pi * i / steps)) for i in range(steps + 1)]
    deep = 0.85
    outer = [(x * (opening + deep) / opening, low + (y - low) * (rise + deep) / rise) for x, y in ring]
    for side in (-1, 1):
        at, proud = side * z, side * (z + 0.14)
        for i in range(steps):
            a, b = ring[i], ring[i + 1]
            wall = [(a[0], a[1], at), (b[0], b[1], at), (b[0], -0.5, at), (a[0], -0.5, at)]
            p.poly(wall if side > 0 else wall[::-1], "stone")
            if p.level < 2:
                c, d = outer[i], outer[i + 1]
                block = [(a[0], a[1], proud), (b[0], b[1], proud), (d[0], d[1], proud), (c[0], c[1], proud)]
                p.poly(block if side > 0 else block[::-1], "coping" if i % 2 or p.level else "stone", up=None)
            if p.level < 1:
                edge = [(c[0], c[1], at), (c[0], c[1], proud), (d[0], d[1], proud), (d[0], d[1], at)]
                p.poly(edge if side > 0 else edge[::-1], "coping")
    for a, b in zip(ring, ring[1:]):
        p.poly([(a[0], a[1], -z - 0.1), (b[0], b[1], -z - 0.1), (b[0], b[1], z + 0.1), (a[0], a[1], z + 0.1)], "stone", [(-a[0], low - a[1] - 0.01, 0), (-b[0], low - b[1] - 0.01, 0), (-b[0], low - b[1] - 0.01, 0), (-a[0], low - a[1] - 0.01, 0)] if p.level < 1 else None)
    for x0, x1 in ((-half, -opening), (opening, half)):
        p.box((x0, low, -z), (x1, -0.5, z), "stone")
        if p.level < 2:
            p.box((x0 - (0.15 if x0 > 0 else 0), low - 0.05, -z - 0.2), (x1 + (0.15 if x1 < 0 else 0), low + 0.4, z + 0.2), "coping", bottom=True)
            for side in (-1, 1):
                a, b = sorted((side * z, side * (z + 0.35)))
                p.box((x0, low + 0.4, a), (x1, -0.5, b), "stone")
    parapet(p, half, z)
    return {"unit": ARCH, "seat": 8.0, "bed": 0.0}


def parapet(p, half, z):
    p.box((-half, -0.5, -z - 0.4), (half, 0.0, z + 0.4), "coping", top="gravel", bottom=p.level < 1)
    for side in (-1, 1):
        a, b = sorted((side * (z - 0.15), side * (z + 0.3)))
        p.box((-half, 0.0, a), (half, 1.35, b), "stone")
        p.box((-half, 1.35, a - 0.08), (half, 1.55, b + 0.08), "coping", bottom=p.level < 1)


def girder(p):
    """A span of riveted plate girders with a boarded deck."""
    half = GIRDER / 2
    p.box((-half, -0.55, -3.5), (half, -0.02, 3.5), "tarred", bottom=p.level < 2)
    for side in (-1, 1):
        z0, z1 = sorted((side * 3.5, side * 3.75))
        p.box((-half, -2.3, z0), (half, 1.35, z1), "bridge-green", bottom=p.level < 1)
        for y in (-2.45, 1.35):
            p.box((-half, y, side * 3.62 - 0.45), (half, y + 0.18, side * 3.62 + 0.45), "bridge-green", bottom=p.level < 2)
        if p.level < 2:
            count = p.at(12, 6)
            for i in range(count + 1):
                x = -half + 0.12 + (GIRDER - 0.24) * i / count
                for way in (side, -side) if p.level < 1 else (side,):
                    a, b = sorted((side * 3.62 + way * 0.12, side * 3.62 + way * 0.42))
                    p.box((x - 0.1, -2.3 if way == side else 0.0, a), (x + 0.1, 1.35, b), "bridge-green")
    if p.level < 1:
        for i in range(7):
            x = -half + GIRDER * (i + 0.5) / 7
            p.box((x - 0.2, -1.5, -3.5), (x + 0.2, -0.55, 3.5), "bridge-green", bottom=True)
    return {"unit": GIRDER, "seat": 2.6, "bed": 0.0}


def over(p):
    """A span over another track: shallow plate girders beside the deck, so that trains pass below."""
    half = OVER / 2
    p.box((-half, -0.75, -3.4), (half, -0.02, 3.4), "tarred", bottom=True)
    for side in (-1, 1):
        z0, z1 = sorted((side * 3.4, side * 3.65))
        p.box((-half, -1.0, z0), (half, 1.75, z1), "bridge-red", bottom=True)
        for y in (-1.15, 1.75):
            p.box((-half, y, side * 3.52 - 0.4), (half, y + 0.18, side * 3.52 + 0.4), "bridge-red", bottom=p.level < 2)
        if p.level < 2:
            count = p.at(6, 3)
            for i in range(count + 1):
                x = -half + 0.12 + (OVER - 0.24) * i / count
                for way in (side, -side) if p.level < 1 else (side,):
                    a, b = sorted((side * 3.52 + way * 0.12, side * 3.52 + way * 0.4))
                    p.box((x - 0.09, -1.0 if way == side else 0.0, a), (x + 0.09, 1.75, b), "bridge-red")
    if p.level < 1:
        for i in range(4):
            x = -half + OVER * (i + 0.5) / 4
            p.box((x - 0.18, -1.1, -3.4), (x + 0.18, -0.75, 3.4), "bridge-red", bottom=True)
    return {"unit": OVER, "seat": 2.6, "bed": 0.0}


def truss(p):
    """One bay of a wrought-iron lattice truss the trains run through."""
    half, z, low, high = TRUSS / 2, 4.1, -0.9, 9.4
    iron = "bridge-red"
    p.box((-half, -0.55, -3.7), (half, -0.02, 3.7), "tarred", bottom=p.level < 2)
    for side in (-1, 1):
        at = side * z
        p.box((-half, low - 0.45, at - 0.35), (half, low + 0.45, at + 0.35), iron, bottom=p.level < 2)
        p.box((-half, high - 0.35, at - 0.42), (half, high + 0.35, at + 0.42), iron, bottom=True)
        for x in (-half, 0.0, half) if p.level < 1 else (-half, half):
            p.beam((x, low, at), (x, high, at), 0.5, 0.42, iron, up=(1, 0, 0), caps=False)
        if p.level < 2:
            for a, b in ((-half, 0.0), (0.0, half)):
                p.beam((a, low + 0.3, at + 0.1), (b, high - 0.3, at + 0.1), 0.14, 0.34, iron, caps=False)
                p.beam((b, low + 0.3, at - 0.1), (a, high - 0.3, at - 0.1), 0.14, 0.34, iron, caps=False)
        else:
            p.beam((-half, low, at), (half, high, at), 0.2, 0.5, iron, caps=False)
        if p.level < 1:
            p.beam((-half, 1.5, at - side * 0.4), (half, 1.5, at - side * 0.4), 0.1, 0.12, iron, caps=False)
            for a, b in ((-half, 0.0), (0.0, half)):
                p.box(((a + b) / 2 - 0.45, (low + high) / 2 - 0.45, at - 0.22), ((a + b) / 2 + 0.45, (low + high) / 2 + 0.45, at + 0.22), iron, bottom=True)
    if p.level < 2:
        for x in (-half, 0.0, half) if p.level < 1 else (-half, half):
            p.beam((x, high, -z), (x, high, z), 0.4, 0.45, iron, caps=False)
        p.beam((-half, high, -z), (0, high, z), 0.2, 0.2, iron, caps=False)
        p.beam((0, high, -z), (half, high, z), 0.2, 0.2, iron, caps=False)
    if p.level < 1:
        p.beam((0, high, z), (-half, high, -z), 0.2, 0.2, iron, caps=False)
        for x in (-half, 0.0):
            for side in (-1, 1):
                p.beam((x, high - 0.2, side * (z - 1.6)), (x, high - 1.8, side * z), 0.18, 0.24, iron, caps=False)
        for i in range(4):
            x = -half + TRUSS * (i + 0.5) / 4
            p.box((x - 0.18, -1.35, -3.9), (x + 0.18, -0.55, 3.9), iron, bottom=True)
    return {"unit": TRUSS, "seat": 2.6, "bed": 0.0}


def pier(p, z=3.7):
    """One course of a pier, which repeats upwards; its long side lies across the track."""
    x = 1.4
    p.poly([(-x, 0, z), (x, 0, z), (x, PIER, z), (-x, PIER, z)], "stone") if p.level > 1 else None
    if p.level > 1:
        p.poly([(x, 0, -z), (-x, 0, -z), (-x, PIER, -z), (x, PIER, -z)], "stone")
    else:
        # Cutwaters at both ends.
        for side in (-1, 1):
            nose = side * (z + 1.0)
            left = [(-x, 0, side * z), (0, 0, nose), (0, PIER, nose), (-x, PIER, side * z)]
            right = [(0, 0, nose), (x, 0, side * z), (x, PIER, side * z), (0, PIER, nose)]
            for face in (left, right):
                p.poly(face if side > 0 else face[::-1], "stone")
            cap = [(-x, PIER, side * z), (0, PIER, nose), (x, PIER, side * z)]
            p.poly(cap if side > 0 else cap[::-1], "coping")
    p.poly([(x, 0, z), (x, 0, -z), (x, PIER, -z), (x, PIER, z)], "stone")
    p.poly([(-x, 0, -z), (-x, 0, z), (-x, PIER, z), (-x, PIER, -z)], "stone")
    p.poly([(-x, PIER, z), (x, PIER, z), (x, PIER, -z), (-x, PIER, -z)], "coping")
    return {"unit": PIER, "axis": "+Y"}


def abutment(p, z=4.2):
    """The wall at a bank: the bridge ends at x = 0 and the bank lies towards +x."""
    p.box((0.0, -10.5, -z), (3.2, -0.02, z), "stone", top="gravel")
    for side in (-1, 1):
        a, b = sorted((side * z, side * (z - 0.8)))
        wing = [(3.2, -9, side * z), (9.5, -4.5, side * z), (9.5, 0.4, side * z), (3.2, 1.35, side * z)]
        p.poly(wing if side > 0 else wing[::-1], "stone")
        inner = [(x, y, side * (z - 0.6)) for x, y, _ in wing]
        p.poly(inner[::-1] if side > 0 else inner, "stone")
        cap = [(3.2, 1.35, side * z), (9.5, 0.4, side * z), (9.5, 0.4, side * (z - 0.6)), (3.2, 1.35, side * (z - 0.6))]
        p.poly(cap if side > 0 else cap[::-1], "coping")
        p.box((-0.1, -10.5, a - 0.25), (2.4, 1.9, b + 0.25), "stone")
        if p.level < 2:
            p.box((-0.35, 1.9, a - 0.5), (2.65, 2.25, b + 0.5), "coping", bottom=p.level < 1)
        if p.level < 1:
            p.poly([(-0.35, 2.25, b + 0.5), (2.65, 2.25, b + 0.5), (1.15, 2.75, (a + b) / 2)], "coping")
            p.poly([(2.65, 2.25, a - 0.5), (-0.35, 2.25, a - 0.5), (1.15, 2.75, (a + b) / 2)], "coping")
            p.poly([(2.65, 2.25, b + 0.5), (2.65, 2.25, a - 0.5), (1.15, 2.75, (a + b) / 2)], "coping")
            p.poly([(-0.35, 2.25, a - 0.5), (-0.35, 2.25, b + 0.5), (1.15, 2.75, (a + b) / 2)], "coping")
    return {"length": 9.5}


# -- tunnels: the way out of the hill is +x, a mouth's face stands at x = 0 -----------------------------------------------


def bore_ring(half, spring, rise, steps, low=-0.4):
    """The outline of a bore seen from its mouth, from its foot at -z over the crown to its foot at +z."""
    turn = [(spring + rise * math.sin(math.pi * i / steps), -half * math.cos(math.pi * i / steps)) for i in range(steps + 1)]
    return [(low, -half), *turn, (low, half)]


def portal(cell, trim, bores):
    """A tunnel's mouth: a headwall between raking buttresses, ringed arches, a string course and a parapet."""

    def make(p):
        out = MOUTH_HALF + max(bores)
        deep, top, crest = -MOUTH_DEEP, MOUTH_TOP, MOUTH_TOP + 1.1
        steps = p.at(14, 8, 4)
        edge = -out
        for middle in bores:
            ring = bore_ring(BORE, SPRING, RISE, steps)
            # The face: beside the arch, and over it strip by strip.
            p.poly([(0, -0.4, middle - BORE), (0, -0.4, edge), (0, top, edge), (0, top, middle - BORE)], cell)
            edge = middle + BORE
            for (y0, z0), (y1, z1) in zip(ring[1:-1], ring[2:-1]):
                p.poly([(0, y1, middle + z1), (0, y0, middle + z0), (0, top, middle + z0), (0, top, middle + z1)], cell)
            # The bore through the wall, sooty at its crown.
            for index, ((y0, z0), (y1, z1)) in enumerate(zip(ring, ring[1:])):
                a, b = middle + z0, middle + z1
                inward = [v(0, SPRING - y0, -z0) if y0 >= SPRING else v(0, 0, -z0), v(0, SPRING - y1, -z1) if y1 >= SPRING else v(0, 0, -z1)]
                normals = [inward[0], inward[1], inward[1], inward[0]] if p.level < 1 else None
                p.poly([(0, y0, a), (0, y1, b), (deep, y1, b), (deep, y0, a)], "stone" if cell == "rubble" else "brick", normals)
            if p.level < 2:
                # Voussoirs stand proud of the face, every other one longer, and the keystone longest.
                blocks = 13 if p.level < 1 else 7
                proud = 0.28
                for i in range(blocks):
                    t0, t1 = math.pi * i / blocks, math.pi * (i + 1) / blocks
                    deepness = 0.8 if i == blocks // 2 else 0.68 if i % 2 else 0.52
                    corner = lambda t, more: (SPRING + (RISE + more) * math.sin(t), middle - (BORE + more) * math.cos(t))
                    (y0, z0), (y1, z1), (y2, z2), (y3, z3) = corner(t0, 0), corner(t1, 0), corner(t1, deepness), corner(t0, deepness)
                    x = proud + (0.14 if i == blocks // 2 else 0)
                    p.poly([(x, y1, z1), (x, y0, z0), (x, y3, z3), (x, y2, z2)], trim)
                    p.poly([(0, y3, z3), (0, y2, z2), (x, y2, z2), (x, y3, z3)], trim)
                    if p.level < 1:
                        p.poly([(x, y0, z0), (x, y1, z1), (0, y1, z1), (0, y0, z0)], trim)
                        p.poly([(x, y3, z3), (x, y0, z0), (0, y0, z0), (0, y3, z3)], trim)
                        p.poly([(x, y1, z1), (x, y2, z2), (0, y2, z2), (0, y1, z1)], trim)
                # Quoins up the jambs.
                for side in (-1, 1):
                    for row in range(5 if p.level < 1 else 1):
                        high = (SPRING - 0.05) / (5 if p.level < 1 else 1)
                        wide = 0.52 if row % 2 else 0.82
                        a, b = sorted((middle + side * BORE, middle + side * (BORE + wide)))
                        p.box((0, row * high, a), (proud, (row + 1) * high - (0.05 if p.level < 1 else 0), b), trim)
        p.poly([(0, -0.4, out), (0, -0.4, edge), (0, top, edge), (0, top, out)], cell)
        # The wall's back and ends show above the ground.
        p.poly([(0, -1, -out), (deep, -1, -out), (deep, top, -out), (0, top, -out)], cell)
        p.poly([(deep, -1, out), (0, -1, out), (0, top, out), (deep, top, out)], cell)
        p.poly([(deep, top - 2, -out), (deep, top - 2, out), (deep, top, out), (deep, top, -out)], cell)
        p.box((deep, top - 0.05, -out), (-0.9, top, out), trim)
        # The parapet on its string course.
        p.box((-0.9, top - 0.3, -out), (0.12, crest, out), cell)
        if p.level < 2:
            p.box((0, top - 0.45, -out - 0.1), (0.42, top - 0.05, out + 0.1), trim, bottom=True)
        p.box((-1.05, crest, -out - 0.15), (0.32, crest + 0.32, out + 0.15), trim, bottom=p.level < 1)
        # Raking buttresses at the ends, and between two bores.
        between_bores = [0.0] if len(bores) > 1 else []
        for middle in [-out + 0.75, *between_bores, out - 0.75]:
            wide = 0.75
            a, b = middle - wide, middle + wide
            foot, head = 1.25, 0.5
            p.poly([(foot, -0.6, b), (foot, -0.6, a), (head, crest, a), (head, crest, b)], cell)
            p.poly([(0, -0.6, b), (foot, -0.6, b), (head, crest, b), (0, crest, b)], cell)
            p.poly([(foot, -0.6, a), (0, -0.6, a), (0, crest, a), (head, crest, a)], cell)
            p.box((-1.2, crest, a - 0.15), (head + 0.2, crest + 0.5, b + 0.15), trim, bottom=p.level < 1)
            if p.level < 1:
                p.box((-0.9, crest + 0.5, a + 0.1), (head - 0.1, crest + 0.85, b - 0.1), trim)
        if p.level < 1:
            # A date stone in the parapet over each keystone, and weep holes with their stains.
            for middle in bores:
                p.box((0.12, top + 0.1, middle - 1.0), (0.26, crest - 0.08, middle + 1.0), trim)
                p.box((0.26, top + 0.25, middle - 0.78), (0.3, crest - 0.23, middle + 0.78), "white")
            for at in (-out + 2.3, out - 2.3):
                p.box((0, 2.4, at - 0.14), (0.05, 2.7, at + 0.14), "soot")
        return {"bores": [round(middle, 3) for middle in bores]}

    return make


def lining(p):
    """The bore behind a mouth: brick rings that darken inwards to nothing. It is seen from outside only."""
    rings = p.at([(-2.9, "brick"), (-6.0, "brick"), (-10.0, "soot"), (-15.0, "soot")], [(-2.9, "brick"), (-8.0, "soot"), (-15.0, "soot")], [(-2.9, "soot"), (-15.0, "soot")])
    outline = bore_ring(BORE + 0.02, SPRING, RISE + 0.02, p.at(10, 6, 4))
    for (near, _), (far, cell) in zip(rings, rings[1:]):
        for (y0, z0), (y1, z1) in zip(outline, outline[1:]):
            p.poly([(near, y0, z0), (near, y1, z1), (far, y1, z1), (far, y0, z0)], cell)
    end = rings[-1][0]
    p.poly([(end, y, z) for y, z in outline], "soot")
    # The bed goes on inside, in the dark.
    p.poly([(0, 0.02, -BORE), (end, 0.02, -BORE), (end, 0.02, BORE), (0, 0.02, BORE)], "soot")
    return {}


def cutting_wall(cell, trim):
    """Five metres of retaining wall: its top is y = 0 at the origin, its back is to +z, and it leans on the bank."""

    def make(p):
        half, low = CUTTING / 2, -CUTTING_HIGH
        # It batters: farther out at the foot.
        lean = 0.45
        p.poly([(half, low, -lean), (-half, low, -lean), (-half, -0.3, 0), (half, -0.3, 0)], cell)
        for x, turn in ((-half, False), (half, True)):
            side = [(x, low, 1.7), (x, low, -lean), (x, -0.3, 0), (x, -0.1, 1.0), (x, -0.1, 1.7)]
            p.poly(side if turn else side[::-1], cell)
        p.box((-half, -0.35, -0.18), (half, 0.06, 1.0), trim, bottom=p.level < 1)
        p.poly([(-half, -0.1, 1.0), (-half, -0.1, 1.7), (half, -0.1, 1.7), (half, -0.1, 1.0)], "gravel")
        # Its back, as far as the ground behind it may sink.
        p.poly([(-half, -2.5, 1.7), (half, -2.5, 1.7), (half, -0.1, 1.7), (-half, -0.1, 1.7)], cell)
        if p.level < 2:
            # A pilaster in the middle of the unit.
            p.poly([(0.5, low, -lean - 0.35), (-0.5, low, -lean - 0.35), (-0.5, -0.35, -0.3), (0.5, -0.35, -0.3)], cell)
            for x, turn in ((-0.5, False), (0.5, True)):
                side = [(x, low, -lean), (x, low, -lean - 0.35), (x, -0.35, -0.3), (x, -0.35, 0)]
                p.poly(side if turn else side[::-1], cell)
        if p.level < 1:
            p.box((-0.65, -0.35, -0.42), (0.65, 0.18, 0.4), trim, bottom=True)
            for x in (-1.5, 1.5):
                p.box((x - 0.12, -3.2, -0.2), (x + 0.12, -2.95, -0.08), "soot")
        return {"unit": CUTTING}

    return make


def tunnel_shaft(p):
    """The tower over a tunnel's shaft: a round brick chimney on a stone foot, open and sooty, with a railing round it."""
    sides = p.at(16, 10, 6)
    p.lathe((0, 0, 0), (0, 1, 0), [(-2.0, 2.5), (0.5, 2.5), (0.7, 2.2)], sides, "stone")
    p.lathe((0, 0, 0), (0, 1, 0), [(0.7, 2.2), (0.75, 2.1), (3.9, 1.95)], sides, "brick")
    p.lathe((0, 0, 0), (0, 1, 0), [(3.9, 1.95), (4.05, 2.25), (4.55, 2.25), (4.7, 2.1), (4.7, 1.45)], sides, "coping")
    if p.level < 2:
        # Its inside is black.
        for i in range(sides):
            a, b = 2 * math.pi * i / sides, 2 * math.pi * (i + 1) / sides
            at = lambda t, y: (1.45 * math.cos(t), y, 1.45 * math.sin(t))
            p.poly([at(a, 2.6), at(b, 2.6), at(b, 4.7), at(a, 4.7)], "soot")
        p.poly([(1.45 * math.cos(2 * math.pi * i / sides), 2.6, 1.45 * math.sin(2 * math.pi * i / sides)) for i in range(sides, 0, -1)], "soot")
    else:
        p.poly([(1.45 * math.cos(2 * math.pi * i / sides), 4.7, 1.45 * math.sin(2 * math.pi * i / sides)) for i in range(sides, 0, -1)], "soot")
    ring = [(4.2 * math.cos(2 * math.pi * i / 8), 4.2 * math.sin(2 * math.pi * i / 8)) for i in range(9)]
    fence(p, ring)
    return {"smoke": [0.0, 4.9, 0.0]}


# -- industries, their front towards +x, inside a yard 36 m around the middle ------------------------------------------


def stack_of_logs(p, x, z, long, rows, key, radius=0.7, along="x"):
    n = 0
    for row in range(rows if p.level < 2 else 1):
        for i in range(rows - row if p.level < 2 else 1):
            r = radius if p.level < 2 else radius * rows * 0.8
            aside = z + (i - (rows - row - 1) / 2) * 2.05 * radius if p.level < 2 else z
            y = r * 0.95 + row * radius * 1.75
            a, b = -long / 2 + between(-0.6, 0.6, key, row, i, 0), long / 2 + between(-0.6, 0.6, key, row, i, 1)
            ends = ((x + a, y, aside), (x + b, y, aside)) if along == "x" else ((x + aside - z, y, z + a), (x + aside - z, y, z + b))
            trunk(p, *ends, r * between(0.86, 1.08, key, row, i, 2), sides=(8, 5, 4))
            n += 1
    return n


def fence(p, points, high=1.3):
    if p.level > 0:
        return
    for a, b in zip(points, points[1:]):
        a, b = v(a[0], 0, a[1]), v(b[0], 0, b[1])
        count = max(1, round((b - a).length / 3.2))
        for i in range(count):
            at = a.lerp(b, i / count)
            p.beam(at + UP * -0.5, at + UP * high, 0.2, 0.2, "dark-oak", up=(1, 0, 0))
        for y in (0.55, 1.1):
            p.beam(a + UP * y, b + UP * y, 0.08, 0.18, "oak", caps=False)


def stockpile(p, x, z, count, key, cell="lumber"):
    """Sawn boards stacked to dry."""
    for i in range(count if p.level < 2 else 1):
        at = z + i * 3.4
        high = between(1.6, 3.0, key, i)
        p.box((x - 3.2, 0.25, at - 1.2), (x + 3.2, 0.25 + high, at + 1.2), cell, turn=True)
        if p.level < 1:
            for s in (-2.4, 0, 2.4):
                p.box((x + s - 0.15, -0.3, at - 1.3), (x + s + 0.15, 0.25, at + 1.3), "dark-oak")


def cart(p, x, z, load=None):
    if p.level > 0:
        return
    p.box((x - 1.9, 1.0, z - 0.9), (x + 1.9, 1.15, z + 0.9), "oak", bottom=True)
    for side in (-1, 1):
        a, b = sorted((side * 0.9, side * 0.82))
        p.box((x - 1.9, 1.15, z + a), (x + 1.9, 1.75, z + b), "oak")
        for at in (-1.1, 1.1):
            wheel(p, x + at, 0.8, side, z=1.0) if False else p.lathe((x + at, 0.8, z + side * 1.0), (x + at, 0.8, z + side * 9), [(0, 0.78), (0.14, 0.78)], 10, "dark-oak", first=True, last=True)
    p.beam((x + 1.9, 1.0, z), (x + 4.4, 0.6, z), 0.12, 0.12, "oak")
    if load:
        p.heap(x - 1.8, x + 1.8, z - 0.8, z + 0.8, 1.2, 0.9, load, ("cart", x), steps=(4, 2))


def forest(p):
    """A lumber camp: a log cabin, trunks ready to go, a shear-legs crane and fresh stumps."""
    p.gable(-17, -6, -15, -7, 3.4, 2.9, "bark", "thatch", over=0.9)
    p.chimney(-15.5, -11, 3.5, 7.9, 1.5, 1.5, "rubble", 1)
    if p.level < 2:
        p.onto(-10, -0.2, -7, "+z", 2.0, 2.8, "gate")
        p.onto(-14, 1.0, -7, "+z", 1.5, 1.6, "cottage")
        p.onto(-6, 1.0, -11, "+x", 1.5, 1.6, "cottage")
        p.gable(-17, -9, 6, 12.5, 2.8, 2.0, "planks", "tarred", over=0.6)
        p.onto(-13, -0.2, 6, "-z", 3.0, 2.8, "gate")
    else:
        p.gable(-17, -9, 6, 12.5, 2.8, 2.0, "planks", "tarred", over=0.6)
    stack_of_logs(p, 9, -9, 15, 5, "forest-a")
    stack_of_logs(p, 10, 3, 13, 4, "forest-b")
    stack_of_logs(p, 8, 13, 11, 3, "forest-c")
    if p.level < 2:
        for x, z in ((16.5, -6.0), (16.5, 9.0)):
            p.beam((x, -0.5, z), (13.5, 8.6, 1.5), 0.42, 0.42, "oak", caps=False)
        p.beam((-1.0, 0, 1.5), (13.5, 8.6, 1.5), 0.3, 0.3, "oak", caps=False)
        p.beam((13.5, 8.4, 1.5), (13.5, 4.4, 1.5), 0.09, 0.09, "soot", up=(1, 0, 0), caps=False)
    for i in range(p.at(12, 6, 0)):
        yaw, far = i * 2.4 + 0.4, between(20, 31, "stump", i)
        x, z = far * math.cos(yaw), far * math.sin(yaw)
        if x > 3 and abs(z) < 18:
            continue
        p.lathe((x, -0.6, z), (x, 9, z), [(0, 0.95), (0.7, 0.75), (1.5, 0.68)], p.at(8, 5), "bark", last="lumber")
    if p.level < 1:
        for i in range(10):
            crumb = (-1 + between(-4, 4, "chip", i), 0.0, -5 + between(-4, 5, "chip", i, 1))
            p.lathe((crumb[0], 0.25, crumb[2]), (crumb[0] + 1, 0.25, crumb[2] + between(-1, 1, "chip", i, 2)), [(0, 0.24), (1.0, 0.24)], 6, "bark", first="lumber", last="lumber")
    cart(p, 0.5, 19, None)
    return {"doors": [[-10.0, 0.0, -7.0]], "loading": [10.0, 0.0, 3.0], "coal": False}


def sawmill(p):
    """A long open-sided saw shed, its engine house with a stack, logs in and boards out."""
    p.gable(-15, 15, -15, -3, 5.6, 4.6, "planks", "slate", over=1.0, walls=False)
    for z in (-14.6, -3.4):
        for i in range(p.at(7, 7, 3)):
            x = -14.6 + 29.2 * i / (p.at(7, 7, 3) - 1)
            p.beam((x, -0.8, z), (x, 5.7, z), 0.45, 0.45, "dark-oak", up=(1, 0, 0), caps=False)
    p.box((-15, -0.8, -14.9), (-4, 5.5, -3.1), "planks")
    p.box((-4, 2.9, -14.9), (15, 5.5, -14.5), "planks", bottom=p.level < 1)
    for x in (-14.9, 14.9):
        p.poly([(x, 5.5, -3), (x, 5.5, -15), (x, 10.1, -9)] if x > 0 else [(x, 5.5, -15), (x, 5.5, -3), (x, 10.1, -9)], "planks")
    if p.level < 2:
        p.box((-3, 0.2, -10), (14, 1.3, -8), "oak", top="lumber")
        p.lathe((4, 1.7, -9.12), (4, 1.7, -3), [(0, 1.7), (0.2, 1.7)], p.at(16, 8), "steel", first=True, last=True)
        trunk(p, (-2.5, 1.95, -9), (3.6, 1.95, -9), 0.6)
        p.row(-14, -5, 2, 1.6, -3.1, "+z", 1.8, 2.0, "cottage")
    # The engine house and its stack.
    p.gable(-14, -5, -1, 8, 5.0, 2.6, "brick", "slate", over=0.5, along="z")
    p.box((-13.4, -1, 8.4), (-10.6, 3.0, 11.2), "brick")
    p.lathe((-12, 3.0, 9.8), (-12, 40, 9.8), [(0, 1.25), (15.2, 0.85), (15.3, 1.15), (16.0, 1.2), (16.4, 0.95)], p.at(12, 8, 5), "brick", last="soot")
    if p.level < 2:
        p.onto(-9.5, 0, 8, "+z", 2.6, 3.4, "gate")
        for z in (1.2, 5.6):
            p.onto(-5, 1.4, z, "+x", 1.6, 2.5, "arched")
            p.onto(-14, 1.4, z, "-x", 1.6, 2.5, "arched")
    stack_of_logs(p, 14, -22, 15, 4, "mill-a")
    stack_of_logs(p, -6, -21.5, 13, 3, "mill-b")
    stockpile(p, 4, 4, 4, "boards-a")
    stockpile(p, 13, 3, 4, "boards-b")
    if p.level < 2:
        p.cone(-1.5, 11, 3.4, 2.4, "lumber", "dust", y=-0.5)
    cart(p, 20, -1)
    fence(p, [(24, -16), (24, -6)])
    fence(p, [(24, 4), (24, 17), (6, 20)])
    return {"doors": [[-9.5, 0.0, 8.0]], "loading": [13.0, 0.0, 8.0]}


def headframe(p, x, z, high, wide, cell, lean=1, sheave="rust"):
    """The timber frame over a shaft: four legs, raking struts towards the winding house, two wheels on top."""
    for sx in (-1, 1):
        for sz in (-1, 1):
            p.beam((x + sx * wide, -1, z + sz * wide), (x + sx * wide * 0.45, high, z + sz * wide * 0.5), 0.5, 0.5, cell, up=(1, 0, 0), caps=False)
    for sz in (-1, 1):
        p.beam((x + lean * high * 0.62, -1, z + sz * wide), (x, high * 0.97, z + sz * wide * 0.5), 0.5, 0.55, cell, caps=False)
    if p.level < 2:
        for share in (0.3, 0.62):
            near = wide * (1 - 0.52 * share)
            y = high * share
            for sz in (-1, 1):
                p.beam((x - near, y, z + sz * near), (x + near, y, z + sz * near), 0.3, 0.3, cell, caps=False)
            for sx in (-1, 1):
                p.beam((x + sx * near, y, z - near), (x + sx * near, y, z + near), 0.3, 0.3, cell, caps=False)
        for sz in (-1, 1) if p.level < 1 else ():
            for low, up in ((0.02, 0.3), (0.3, 0.62), (0.62, 0.97)):
                a, b = wide * (1 - 0.52 * low), wide * (1 - 0.52 * up)
                p.beam((x - a, high * low, z + sz * a), (x + b, high * up, z + sz * b), 0.2, 0.2, cell, caps=False)
    p.box((x - wide * 0.7, high, z - wide * 0.75), (x + wide * 0.7, high + 0.4, z + wide * 0.75), cell, bottom=True)
    for sz in (-0.4, 0.4) if p.level < 2 else (0,):
        at = z + sz * wide * 0.9
        n, r = p.at(16, 8, 6), 1.9
        p.lathe((x, high + 2.1, at - 0.14), (x, high + 2.1, at + 9), [(0, r), (0.28, r)], n, sheave, first=p.level > 0, last=p.level > 0)
        if p.level < 1:
            px, py, width, _, _ = A["DECALS"]["wheel"]
            reach = (width / 2 - A["GUTTER"]) / A["EDGE"]
            for way in (-1, 1):
                ways = [(math.cos(2 * math.pi * i / n) * way, math.sin(2 * math.pi * i / n)) for i in range(n)]
                p.add([v(x + c * r, high + 2.1 + s * r, at + (0.14 if way > 0 else -0.14)) for c, s in ways], [Vector((0, 0, way))] * n,
                      [((px + width / 2) / A["EDGE"] + c * reach, 1 - (py + width / 2) / A["EDGE"] + s * reach) for c, s in ways])
            p.box((x - 0.3, high + 0.4, at - 0.45), (x + 0.3, high + 2.2, at - 0.2), cell)
            p.beam((x + lean * 1.8, high + 2.6, at), (x + lean * high * 1.0, 6.0, at), 0.07, 0.07, "soot", caps=False)


def mine(p):
    """An iron mine: a timber headframe, the winding house with its stack, an ore bin on legs and red spoil."""
    headframe(p, 0, -2, 14.5, 3.6, "oak", lean=-1)
    p.gable(-21, -11.5, -8, 4, 6.4, 3.2, "rubble", "slate", over=0.6, along="z")
    p.lathe((-19, -1, -11), (-19, 40, -11), [(0, 1.7), (4, 1.45), (17.5, 1.0), (17.6, 1.3), (18.3, 1.35), (18.7, 1.0)], p.at(12, 8, 5), "brick", last="soot")
    if p.level < 2:
        p.onto(-16.2, 0, 4, "+z", 3.0, 3.6, "gate")
        p.onto(-16.2, 6.6, 4, "+z", 1.8, 1.9, "arched")
        for z in (-5.2, 1.2):
            p.onto(-21, 2.0, z, "-x", 1.7, 3.0, "arched")
        # A low shed over the shaft's mouth.
        p.gable(-3.2, 3.2, 1.8, 8.5, 3.2, 1.8, "planks", "tarred", over=0.5, along="z")
        p.onto(0, 0, 8.5, "+z", 2.8, 2.8, "gate")
    # The tramway on trestles from the shaft to the bin over the loading place.
    p.box((-0.9, 7.2, 1.0), (0.9, 7.5, 15.0), "planks", bottom=p.level < 2)
    if p.level < 2:
        for z in (9.5, 14.0):
            for x in (-1, 1):
                p.beam((x * 1.6, -0.8, z), (x * 0.7, 7.3, z), 0.32, 0.32, "oak", up=(1, 0, 0), caps=False)
    bin_on_legs(p, 5.2, 15.5, "rust", "ore")
    p.cone(19, -9, 13.5, 8.5, "ore", "spoil-a")
    p.cone(16, -21, 9, 5.0, "ore", "spoil-b")
    p.cone(-9, 19, 7, 3.6, "ore", "spoil-c")
    if p.level < 2:
        p.gable(-27, -19, 10, 16, 3.0, 2.0, "rubble", "tile", over=0.5)
        p.onto(-23, -0.1, 10, "-z", 1.7, 2.6, "door")
        p.onto(-25.6, 1.0, 10, "-z", 1.2, 1.4, "cottage")
        p.onto(-19, 0.9, 13, "+x", 1.2, 1.4, "cottage")
    cart(p, 14, 20, "ore")
    fence(p, [(-24, 20), (-14, 24), (-2, 25)])
    return {"doors": [[-16.2, 0.0, 4.0]], "loading": [5.2, 0.0, 15.5]}


def bin_on_legs(p, x, z, trim, load):
    """A timber bin that empties into wagons below it."""
    for sx in (-1, 1):
        for sz in (-1, 1):
            p.beam((x + sx * 3.4, -0.8, z + sz * 2.4), (x + sx * 3.2, 4.6, z + sz * 2.2), 0.5, 0.5, "oak", up=(1, 0, 0), caps=False)
    low = [(x - 1.6, 3.2, z + 0.8), (x + 1.6, 3.2, z + 0.8), (x + 1.6, 3.2, z - 0.8), (x - 1.6, 3.2, z - 0.8)]
    mid = [(x - 3.8, 4.8, z + 2.7), (x + 3.8, 4.8, z + 2.7), (x + 3.8, 4.8, z - 2.7), (x - 3.8, 4.8, z - 2.7)]
    for i in range(4):
        j = (i + 1) % 4
        p.poly([low[i], low[j], mid[j], mid[i]], "planks")
    p.poly(low[::-1], "soot")
    p.box((x - 3.8, 4.8, z - 2.7), (x + 3.8, 7.6, z + 2.7), "planks", top="soot")
    if p.level < 2:
        for y in (5.2, 7.3):
            p.box((x - 3.95, y, z - 2.85), (x + 3.95, y + 0.25, z + 2.85), trim, bottom=p.level < 1, top="soot")
    p.heap(x - 3.4, x + 3.4, z - 2.3, z + 2.3, 7.6, 1.6, load, ("bin", x))


def works(p):
    """An ironworks: two stone furnaces in blast under their charging bridge, a long casting house, stacks, coal and ore."""
    for i, x in enumerate((6.0, 17.0)):
        n = p.at(12, 8, 5)
        p.lathe((x, -1, 9), (x, 40, 9), [(0, 5.0), (7, 4.4), (15.2, 3.3), (15.4, 3.7, "coping"), (16.0, 3.7, "coping"), (16.2, 2.3, "iron"), (18.0, 2.1, "iron")], n, "stone", last="glow")
        if p.level < 2:
            for y in (4.2, 7.4, 10.6):
                r = 5.0 - (y + 1) * 0.1
                p.lathe((x, y, 9), (x, 40, 9), [(0, r + 0.08), (0.3, r + 0.06)], n, "iron")
            p.box((x - 2.2, -1, 12.3), (x + 2.2, 4.8, 14.6), "stone")
            p.onto(x, 0, 14.6, "+z", 3.4, 4.2, "furnace")
        if p.level < 1:
            p.box((x - 0.9, 0.0, 14.7), (x + 0.9, 0.12, 21), "slag")
            p.box((x - 0.35, 0.05, 14.7), (x + 0.35, 0.2, 21), "glow")
    # The charging bridge and its incline.
    p.box((2.0, 14.0, 5.0), (22, 14.4, 7.0), "planks", bottom=p.level < 2)
    p.beam((-9.5, 0.2, 6.0), (2.4, 14.2, 6.0), 2.0, 0.4, "planks")
    if p.level < 2:
        for x, y in ((-5.0, 5.4), (-1.0, 10.0)):
            for z in (5.2, 6.8):
                p.beam((x, -0.8, z), (x, y, z), 0.36, 0.36, "oak", up=(1, 0, 0), caps=False)
    if p.level < 1:
        for z in (5.05, 6.95):
            p.beam((2.2, 15.4, z), (21.8, 15.4, z), 0.1, 0.12, "iron", caps=False)
            for i in range(8):
                p.beam((2.4 + i * 2.75, 14.4, z), (2.4 + i * 2.75, 15.4, z), 0.1, 0.1, "iron", up=(1, 0, 0), caps=False)
    # The casting house: three bays with ridge vents.
    p.gable(-20, 22, -17, -2, 7.0, 5.0, "brick", "slate", over=0.7)
    p.gable(-14, 16, -11.2, -7.8, 11.6, 1.6, "tarred", "slate", over=0.5, foot=9.5)
    if p.level < 2:
        for z, side in ((-2, "+z"), (-17, "-z")):
            p.row(-18.5, 20.5, 7, 1.6, z, side, 2.9, 4.2, "arched")
        for x, side in ((22, "+x"), (-20, "-x")):
            p.onto(x, 0, -9.5, side, 4.6, 5.4, "gate")
            p.onto(x, 7.4, -9.5, side, 2.4, 2.4, "arched")
    if p.level < 1:
        for i in range(8):
            x = -20.05 + i * 6.01
            p.box((x - 0.4, -1, -2.0), (x + 0.4, 6.6, -1.6), "brick")
            p.box((x - 0.4, -1, -17.4), (x + 0.4, 6.6, -17.0), "brick")
    for x, z, high in ((-16.5, 3.2, 27), (-11.0, 3.2, 23)):
        p.box((x - 1.9, -1, z - 1.9), (x + 1.9, 3.6, z + 1.9), "brick")
        p.lathe((x, 3.6, z), (x, 60, z), [(0, 1.6), (high - 5, 1.0), (high - 4.9, 1.35), (high - 4.0, 1.4), (high - 3.6, 1.05)], p.at(12, 8, 5), "brick", last="soot")
    p.gable(-25, -13, 9, 17, 4.6, 2.6, "brick", "slate", over=0.5)
    if p.level < 2:
        p.row(-24, -14, 3, 1.4, 17, "+z", 1.4, 2.2, "window")
        p.onto(-19, 0, 9, "-z", 1.9, 2.9, "door")
    p.cone(-4, 20, 6.5, 3.8, "coal", "coal-heap", y=-0.8)
    p.cone(-28, -8, 6.0, 4.0, "ore", "ore-heap", y=-0.8)
    if p.level < 2:
        p.cone(27, -12, 6.5, 4.6, "slag", "slag", y=-0.8)
        for i in range(p.at(6, 3)):
            p.box((24.5, 0.0 + 0.0, -2 + i * 1.5), (28.5, 0.7, -1.0 + i * 1.5), "iron")
    return {"doors": [[22.0, 0.0, -9.5]], "loading": [26.5, 0.0, 2.0]}


def colliery(p):
    """A colliery: two iron headframes, the engine house between them, screens over the loading place, a black tip."""
    headframe(p, -4, -4, 18.5, 3.6, "iron", lean=1)
    headframe(p, -4, 11, 14.5, 3.2, "iron", lean=1)
    p.gable(11, 20.5, -10, 16, 7.0, 3.6, "brick", "slate", over=0.7, along="z")
    if p.level < 2:
        p.row(-9, 15, 5, 1.6, 20.5, "+x", 2.2, 3.8, "arched")
        p.row(-9, 15, 5, 1.6, 11, "-x", 2.2, 3.8, "arched")
        p.onto(15.7, 0, 16, "+z", 3.6, 4.2, "gate")
        p.onto(15.7, 7.6, 16, "+z", 2.0, 2.0, "clock")
        p.onto(15.7, 1.4, -10, "-z", 2.6, 4.0, "arched")
    p.box((19.5, -1, -17.0), (23.5, 4.0, -13.0), "brick")
    p.lathe((21.5, 4.0, -15), (21.5, 60, -15), [(0, 1.7), (18, 1.05), (18.1, 1.4), (19.0, 1.45), (19.4, 1.1)], p.at(12, 8, 5), "brick", last="soot")
    # The screens: a boarded house on legs with a covered gangway from the shaft.
    x0, x1, z0, z1 = -27, -13, 5, 13
    for x in (x0 + 0.5, (x0 + x1) / 2, x1 - 0.5):
        for z in (z0 + 0.4, z1 - 0.4):
            p.beam((x, -0.8, z), (x, 5.2, z), 0.55, 0.55, "dark-oak", up=(1, 0, 0), caps=False)
    p.box((x0, 5.0, z0), (x1, 9.0, z1), "tarred", bottom=p.level < 2)
    p.gable(x0, x1, z0, z1, 9.0, 2.6, "tarred", "slate", over=0.5, foot=8.9)
    if p.level < 2:
        p.row(x0 + 0.8, x1 - 0.8, 4, 6.4, z1, "+z", 1.6, 1.8, "cottage")
        p.row(x0 + 0.8, x1 - 0.8, 4, 6.4, z0, "-z", 1.6, 1.8, "cottage")
        for i in range(3):
            x = x0 + 2.4 + i * 4.6
            chute = [(x - 0.9, 5.0, 8.0), (x + 0.9, 5.0, 8.0), (x + 0.6, 3.2, 10.0), (x - 0.6, 3.2, 10.0)]
            p.poly(chute, "iron")
            p.poly(chute[::-1], "iron")
    p.beam((-13, 8.0, 9.5), (-6.5, 9.2, 10.4), 2.4, 2.4, "tarred")
    p.cone(-17, -16, 15, 11.0, "coal", "tip-a")
    p.cone(-1, -23, 9, 5.5, "coal", "tip-b")
    p.cone(-20, 21, 5.5, 2.8, "coal", "tip-c", y=-0.8)
    if p.level < 2:
        # The pitmen's lamp house.
        p.gable(4, 13, 20, 26.5, 3.2, 2.0, "brick", "tile", over=0.5)
        p.row(4.4, 12.6, 3, 1.0, 20, "-z", 1.2, 1.6, "cottage")
        p.onto(4, 0, 23.2, "-x", 1.6, 2.6, "door")
    cart(p, -8, 24, "coal")
    fence(p, [(26, -4), (26, 12), (22, 22)])
    return {"doors": [[15.7, 0.0, 16.0]], "loading": [-20.0, 0.0, 9.0]}


# -- a town, its houses' fronts towards +z -----------------------------------------------------------------------------


def house_1(p):
    """A whitewashed cottage under clay tiles with a lean-to and a porch."""
    p.gable(-5, 5, -3.4, 3.4, 3.3, 3.3, "lime", "tile", over=0.55)
    p.chimney(-4.2, 0, 4.5, 8.4, 1.3, 1.1, "brick", 2)
    if p.level < 2:
        p.box((-5.1, -1, -3.5), (5.1, 0.45, 3.5), "rubble")
        p.onto(0.2, 0, 3.4, "+z", 1.5, 2.5, "door", off=0.14)
        for x in (-3.0, 3.2):
            p.onto(x, 1.0, 3.4, "+z", 1.5, 1.6, "cottage")
            p.onto(x, 1.0, -3.4, "-z", 1.5, 1.6, "cottage")
        for x, side in ((5, "+x"), (-5, "-x")):
            p.onto(x, 3.4, 0, side, 1.2, 1.5, "cottage")
        # The lean-to at the back.
        p.poly([(1.0, 3.3, -3.5), (5.2, 3.3, -3.5), (5.2, 2.0, -6.4), (1.0, 2.0, -6.4)][::-1], "tile")
        p.box((1.3, -1, -6.0), (4.9, 2.1, -3.4), "lime")
    if p.level < 1:
        p.poly([(-0.9, 2.7, 4.6), (1.3, 2.7, 4.6), (1.3, 3.2, 3.4), (-0.9, 3.2, 3.4)], "tile")
        for x in (-0.8, 1.2):
            p.beam((x, 0, 4.5), (x, 2.7, 4.5), 0.14, 0.14, "oak", up=(1, 0, 0), caps=False)
        p.lathe((-4.2, -0.2, 4.2), (-4.2, 9, 4.2), [(0, 0.4), (1.2, 0.4)], 8, "oak", last="water")
        p.box((-6.6, -0.5, 5.6), (-1.2, 0.9, 6.2), "hedge")
        p.box((1.6, -0.5, 5.6), (6.6, 0.9, 6.2), "hedge")
    return {"door": [0.2, 0.0, 3.4]}


def house_2(p):
    """A tall brick house with sash windows, stone quoins and a chimney at each end."""
    p.gable(-4.7, 4.7, -3.8, 3.8, 6.4, 3.0, "brick", "slate", over=0.4)
    for x in (-4.2, 4.2):
        p.chimney(x, 0, 7.0, 11.0, 1.0, 1.7, "brick", 1) if p.level < 2 or x < 0 else None
    if p.level < 2:
        p.box((-4.8, -1, -3.9), (4.8, 0.5, 3.9), "stone")
        p.box((-4.78, 3.35, -3.88), (4.78, 3.6, 3.88), "coping", bottom=p.level < 1)
        p.onto(0, 0.1, 3.8, "+z", 1.7, 2.8, "door", off=0.12)
        for z, side in ((3.8, "+z"), (-3.8, "-z")):
            for x in (-3.0, 3.0):
                p.onto(x, 0.9, z, side, 1.35, 2.1, "window")
            for x in (-3.0, 0, 3.0):
                p.onto(x, 4.1, z, side, 1.35, 1.9, "window")
        for x, side in ((4.7, "+x"), (-4.7, "-x")):
            p.onto(x, 4.2, 1.9, side, 1.2, 1.8, "window")
    if p.level < 1:
        for x in (-4.7, 4.7):
            for z in (-3.8, 3.8):
                for i in range(5):
                    w = 0.42 if i % 2 else 0.28
                    p.box((x - w, 0.5 + i * 1.18, z - w * 0.9), (x + w * 1.0, 1.08 + i * 1.18, z + w * 0.9), "coping") if abs(w) else None
        p.box((-1.1, 2.95, 3.8), (1.1, 3.15, 4.4), "coping", bottom=True)
        p.box((-1.1, -0.5, 3.8), (1.1, 0.12, 4.8), "coping")
        for x0, x1 in ((-5.0, -1.3), (1.3, 5.0)):
            p.box((x0, -0.5, 5.4), (x1, 0.75, 5.65), "brick")
    return {"door": [0.0, 0.1, 3.8]}


def house_3(p):
    """A thatched stone cottage with two dormers under the thatch."""
    p.gable(-5.8, 5.8, -3.3, 3.3, 3.0, 3.9, "rubble", "thatch", over=0.8, thick=0.5, trim="thatch")
    p.chimney(5.2, 0, 4.0, 8.6, 1.4, 1.4, "rubble", 1)
    p.chimney(-5.2, 0, 4.0, 8.4, 1.4, 1.4, "rubble", 1) if p.level < 2 else None
    if p.level < 2:
        p.onto(0, 0, 3.3, "+z", 1.5, 2.4, "door", off=0.1)
        for x in (-3.6, 3.4):
            p.onto(x, 0.9, 3.3, "+z", 1.5, 1.5, "cottage")
            p.onto(x, 0.9, -3.3, "-z", 1.5, 1.5, "cottage")
            p.gable(x - 1.0, x + 1.0, 0.6, 3.0, 4.6, 0.9, "rubble", "thatch", over=0.35, along="z", foot=3.0, ends="high", trim="thatch")
            p.onto(x, 3.45, 3.0, "+z", 1.3, 1.25, "cottage")
    if p.level < 1:
        p.beam((-6.5, 7.45, 0), (6.5, 7.45, 0), 0.7, 0.3, "oak")
        for x0, x1 in ((-7.4, -1.2), (1.2, 7.4)):
            p.box((x0, -0.5, 5.6), (x1, 0.8, 6.0), "rubble")
        p.ball((-2.2, 0.1, 4.0), (0.8, 0.9, 0.6), 7, 3, "leaf", "bush-a", 0.15, low=0)
        p.ball((5.0, 0.1, 4.1), (0.9, 1.1, 0.7), 7, 3, "leaf", "bush-b", 0.15, low=0)
    return {"door": [0.0, 0.0, 3.3]}


def house_4(p):
    """A pair of workers' houses in brick, one roof over two doors."""
    p.gable(-6, 6, -3.3, 3.3, 5.0, 2.7, "brick", "tile", over=0.35)
    p.chimney(0, 0, 6.6, 9.4, 2.2, 1.0, "brick", 4)
    if p.level < 2:
        p.box((-6.08, -1, -3.38), (6.08, 0.4, 3.38), "rubble")
        for x in (-1.1, 1.1):
            p.onto(x, 0, 3.3, "+z", 1.35, 2.4, "door", off=0.12)
        for x in (-4.0, 4.0):
            p.onto(x, 0.9, 3.3, "+z", 1.5, 1.7, "cottage")
            p.onto(x, 0.9, -3.3, "-z", 1.5, 1.7, "cottage")
        for z, side in ((3.3, "+z"), (-3.3, "-z")):
            for x in (-4.0, -1.4, 1.4, 4.0):
                p.onto(x, 3.2, z, side, 1.15, 1.35, "cottage")
        for side in (-1, 1):
            p.gable(side * 4 - 1.5, side * 4 + 1.5, -6.2, -3.3, 2.1, 0.9, "brick", "tile", over=0.25, along="z", ends="low")
    if p.level < 1:
        p.box((-0.12, 0.4, 3.3), (0.12, 5.0, 3.42), "coping")
        for x0, x1 in ((-6, -1.9), (1.9, 6)):
            p.box((x0, -0.5, 5.2), (x1, 0.7, 5.4), "white")
    return {"door": [-1.1, 0.0, 3.3]}


def house_5(p):
    """The inn: a shop floor of brick, a jettied half-timbered floor above and a cross gable to the street."""
    p.box((-5.6, -1, -3.8), (5.6, 3.2, 3.6), "brick")
    p.gable(-5.8, 5.8, -4.0, 4.2, 6.2, 3.7, "lime", "tile", over=0.5, foot=3.1)
    p.gable(-5.4, -0.6, 0.5, 4.8, 6.6, 2.7, "lime", "tile", over=0.45, along="z", foot=3.1, ends="high")
    p.chimney(3.6, -1.2, 7.5, 12.0, 1.8, 1.1, "brick", 3)
    if p.level < 2:
        p.onto(-3.0, 0, 3.6, "+z", 3.6, 2.9, "shop", off=0.1)
        p.onto(3.2, 0, 3.6, "+z", 3.6, 2.9, "shop", off=0.1)
        p.onto(-3.0, 4.2, 4.8, "+z", 1.9, 1.7, "window")
        for x in (1.2, 4.0):
            p.onto(x, 4.2, 4.2, "+z", 1.4, 1.6, "window")
        for x in (-3.8, 0, 3.8):
            p.onto(x, 4.2, -4.0, "-z", 1.4, 1.6, "window")
        for x, side in ((5.8, "+x"), (-5.8, "-x")):
            p.onto(x, 4.2, 0, side, 1.4, 1.6, "window")
    if p.level < 1:
        def timbers(z, x0, x1, side, eave, posts):
            for y in (3.2, eave - 0.1):
                p.beam((x0, y, z), (x1, y, z), 0.12, 0.26, "dark-oak", caps=False)
            for x in posts:
                p.beam((x, 3.2, z), (x, eave, z), 0.24, 0.12, "dark-oak", up=(0, 0, side), caps=False)
        timbers(4.24, -0.6, 5.8, 1, 6.2, (0.0, 2.6, 5.68))
        timbers(-4.04, -5.8, 5.8, -1, 6.2, (-5.68, -2.0, 2.0, 5.68))
        timbers(4.84, -5.4, -0.6, 1, 6.6, (-5.28, -4.3, -1.7, -0.72))
        for a, b in (((-5.4, 6.6), (-3.0, 9.3)), ((-0.6, 6.6), (-3.0, 9.3))):
            p.beam((a[0], a[1], 4.84), (b[0], b[1], 4.84), 0.12, 0.26, "dark-oak", caps=False)
        p.beam((-3.0, 6.6, 4.84), (-3.0, 9.2, 4.84), 0.24, 0.12, "dark-oak", up=(0, 0, 1), caps=False)
        for x in (5.84, -5.84):
            for z in (-3.9, -1.6, 1.7, 4.1):
                p.beam((x, 3.2, z), (x, 6.2, z), 0.12, 0.24, "dark-oak", up=(0, 0, 1), caps=False)
        # The sign.
        p.beam((0.3, 5.6, 4.2), (0.3, 5.6, 6.2), 0.1, 0.1, "iron")
        p.box((0.24, 4.2, 4.9), (0.36, 5.4, 6.1), "livery", bottom=True)
        barrel(p, 0.0, 0, 4.3)
        barrel(p, 0.9, 0, 4.4)
    return {"door": [-1.6, 0.0, 3.6]}


def house_6(p):
    """A stone villa: two storeys under a hipped slate roof, a portico and a wing."""
    p.box((-5.0, -1, -4.2), (5.0, 6.8, 4.2), "stone")
    p.hipped(-5.0, 5.0, -4.2, 4.2, 7.0, 2.7, "slate")
    p.box((5.0, -1, -3.6), (8.6, 3.8, 1.8), "stone", top="lead")
    for x in (-2.6, 2.6):
        p.chimney(x, -1.2, 8.0, 11.4, 1.7, 0.9, "stone", 3)
    if p.level < 2:
        p.box((-5.1, 3.55, -4.3), (5.1, 3.8, 4.3), "coping", bottom=p.level < 1)
        p.box((4.9, 3.8, -3.8), (8.8, 4.1, 2.0), "coping", bottom=p.level < 1, top="lead")
        p.onto(0, 0.1, 4.2, "+z", 1.7, 2.7, "door", off=0.12)
        for z, side in ((4.2, "+z"), (-4.2, "-z")):
            for x in (-3.4, 3.4):
                p.onto(x, 0.8, z, side, 1.5, 2.3, "window")
            for x in (-3.4, 0, 3.4):
                p.onto(x, 4.3, z, side, 1.5, 2.0, "window")
        p.row(-4.0, 4.0, 2, 4.3, -5.0, "-x", 1.4, 2.0, "window")
        p.row(-4.0, 4.0, 2, 0.8, -5.0, "-x", 1.4, 2.2, "window")
        p.row(-3.2, 1.4, 2, 0.8, 8.6, "+x", 1.4, 2.2, "window")
        p.onto(6.8, 0.8, 1.8, "+z", 1.7, 2.2, "window")
    if p.level < 1:
        for x in (-1.5, 1.5):
            p.lathe((x, 0, 5.5), (x, 9, 5.5), [(0, 0.3), (0.2, 0.22), (2.8, 0.19), (3.0, 0.3)], 8, "coping")
        p.box((-1.9, 3.0, 4.2), (1.9, 3.35, 5.9), "coping", bottom=True)
        p.box((-1.9, -0.6, 4.2), (1.9, 0.1, 6.2), "coping")
        for x0, x1 in ((-7.0, -1.6), (1.6, 9.0)):
            p.box((x0, -0.5, 7.0), (x1, 1.0, 7.8), "hedge")
        p.ball((-4.2, 0.2, 5.4), (0.9, 1.6, 0.9), 7, 4, "conifer", "yew-a", 0.08, low=-0.2)
        p.ball((4.2, 0.2, 5.4), (0.9, 1.6, 0.9), 7, 4, "conifer", "yew-b", 0.08, low=-0.2)
    return {"door": [0.0, 0.1, 4.2]}


def church(p):
    """A parish church: nave and lower chancel, buttresses, a west tower and its spire. The tower stands towards +x."""
    p.gable(-9.5, 6.0, -4.4, 4.4, 6.6, 5.2, "stone", "slate", over=0.4, ends="low")
    p.gable(-15.0, -9.5, -3.2, 3.2, 4.8, 3.9, "stone", "slate", over=0.35, ends="low")
    p.box((5.6, -1, -2.9), (11.4, 14.6, 2.9), "stone")
    p.box((5.35, 14.6, -3.15), (11.65, 15.1, 3.15), "coping", bottom=p.level < 2)
    n = 8 if p.level < 2 else 4
    p.lathe((8.5, 15.0, 0), (8.5, 60, 0), [(0, 3.0), (0.6, 2.7), (12.4, 0.0)] if p.level < 2 else [(0, 3.4), (12.4, 0.0)], n, "slate", phase=math.pi / n)
    if p.level < 2:
        p.row(-8.6, 5.0, 4, 1.8, 4.4, "+z", 1.5, 3.4, "lancet")
        p.row(-8.6, 5.0, 4, 1.8, -4.4, "-z", 1.5, 3.4, "lancet")
        p.onto(-15.0, 1.8, 0, "-x", 2.6, 4.4, "lancet")
        p.onto(11.4, -0.1, 0, "+x", 2.6, 3.8, "gate")
        for z, side in ((2.9, "+z"), (-2.9, "-z")):
            p.onto(8.5, 10.6, z, side, 1.8, 3.2, "lancet")
        for x, side in ((11.4, "+x"), (5.6, "-x")):
            p.onto(x, 10.6, 0, side, 1.8, 3.2, "lancet")
        p.onto(11.4, 7.6, 0, "+x", 1.9, 1.9, "clock", off=0.1)
        p.onto(8.5, 7.6, 2.9, "+z", 1.9, 1.9, "clock", off=0.1)
    if p.level < 1:
        for i in range(5):
            x = -9.3 + i * 3.75
            for side in (-1, 1):
                a, b = sorted((side * 4.4, side * 5.5))
                p.box((x - 0.35, -1, a), (x + 0.35, 3.6, b), "stone")
                slope = [(x - 0.35, 3.6, side * 5.5), (x + 0.35, 3.6, side * 5.5), (x + 0.35, 5.4, side * 4.4), (x - 0.35, 5.4, side * 4.4)]
                p.poly(slope if side > 0 else slope[::-1], "coping")
        for x in (5.6, 11.4):
            for z in (-2.9, 2.9):
                p.box((x - 0.45, -1, z - 0.45), (x + 0.45, 11.0, z + 0.45), "stone", top="coping")
                p.lathe((x, 15.1, z), (x, 40, z), [(0, 0.45), (1.0, 0.42), (2.6, 0.0)], 4, "coping", phase=math.pi / 4)
        p.beam((8.5, 27.0, 0), (8.5, 29.2, 0), 0.14, 0.14, "brass", up=(1, 0, 0))
        p.beam((8.5, 28.4, -0.6), (8.5, 28.4, 0.6), 0.14, 0.14, "brass")
        p.gable(-3.2, -0.2, 4.4, 7.0, 3.0, 1.6, "stone", "slate", over=0.3, along="z", ends="high")
        p.onto(-1.7, 0, 7.0, "+z", 1.8, 2.8, "gate")
        for i in range(9):
            x, z = -13 + between(0, 9, "grave", i), 9.5 + (i % 3) * 1.7
            p.box((x - 0.35, -0.4, z - 0.1), (x + 0.35, between(0.7, 1.1, "grave", i, 1), z + 0.1), "coping")
    return {"door": [11.4, 0.0, 0.0]}


# -- trees ------------------------------------------------------------------------------------------------------------


def conifer(high, wide, tiers, key):
    def build(p):
        n = p.at(8, 6, 4)
        if p.level < 2:
            p.lathe((0, -1.2, 0), (0, 30, 0), [(0, 0.45), (1.2 + high * 0.2, 0.32)], p.at(5, 3), "bark")
        count = p.at(tiers, 2, 1)
        crown = (0, high * 0.45, 0)
        base = high * 0.16
        for t in range(count):
            low = base + (high - base) * (t / count) * 0.92
            top = low + (high - low) * (0.55 if t < count - 1 else 1.0)
            radius = wide * (1 - 0.78 * t / count)
            rim = []
            for i in range(n):
                yaw = 2 * math.pi * (i + 0.5 * (t % 2)) / n
                r = radius * (between(0.82, 1.12, key, t, i) if p.level < 2 else 1.0)
                rim.append(v(r * math.cos(yaw), low + (between(-0.25, 0.35, key, t, i, 1) if p.level < 2 else 0), r * math.sin(yaw)))
            tip = v(0, top, 0)
            for i in range(n):
                a, b = rim[i], rim[(i + 1) % n]
                around = [Vector((a.x, wide * 0.55, a.z)), Vector((0, 1, 0)) + (a + b).normalized() * 0.4, Vector((b.x, wide * 0.55, b.z))]
                p.poly([a, tip, b], "conifer", around)
                if p.level < 1:
                    p.poly([a, b, v(0, low + radius * 0.35, 0)], "conifer", [(0, -1, 0)] * 3)
        return {"crown": list(crown)}
    return build


def broadleaf(high, blobs, key):
    def build(p):
        if p.level < 2:
            p.lathe((0, -1.2, 0), (0, 30, 0), [(0, 0.6), (1.4, 0.42), (high * 0.52, 0.3)], p.at(6, 4), "bark")
        middle = (0, high * 0.5, 0)
        for i, (x, y, z, r, tall) in enumerate(blobs if p.level < 1 else blobs[:3] if p.level < 2 else [(0, high * 0.63, 0, high * 0.36, high * 0.37)]):
            sides, rings = p.at(7, 5, 5), p.at(4, 3, 2)
            grow = 1.0 if p.level < 1 else 1.12 if p.level < 2 else 1.0
            p.ball((x, y, z), (r * grow, tall * grow, r * grow), sides, rings, "leaf", (key, i), 0.13 if p.level < 2 else 0.0, crown=(middle[0] + x * 0.35, middle[1] - 1, middle[2] + z * 0.35))
        return {"crown": list(middle)}
    return build


BUILDERS = {
    "engine": engine, "tender": tender, "wagon.coach": coach, "wagon.timber": timber, "wagon.ore": ore, "wagon.coal": coal_wagon, "wagon.van": van,
    "load.logs": logs_load, "load.ore": heap_load("ore", "ore-load"), "load.coal": heap_load("coal", "coal-load"),
    "track.straight": track, "track.buffer-stop": buffer_stop, "track.lever": lever, "track.diamond": diamond,
    "signal.block": block_signal, "signal.junction": junction_signal, "signal.arm-danger": signal_arm(False), "signal.arm-clear": signal_arm(True),
    "station.platform": platform, "station.platform-end": platform_end, "station.house": station_house, "station.water-tower": water_tower, "station.shelter": shelter, "station.footbridge": footbridge,
    "bridge.arch": arch, "bridge.girder": girder, "bridge.truss": truss, "bridge.pier": pier, "bridge.abutment": abutment,
    "bridge.over": over, "bridge.arch-wide": lambda p: arch(p, 3.7 + WIDE), "bridge.pier-wide": lambda p: pier(p, 3.7 + WIDE), "bridge.abutment-wide": lambda p: abutment(p, 4.2 + WIDE),
    "tunnel.portal-stone": portal("rubble", "coping", (0.0,)), "tunnel.portal-brick": portal("brick", "coping", (0.0,)),
    "tunnel.portal-wide-stone": portal("rubble", "coping", (-WIDE, WIDE)), "tunnel.portal-wide-brick": portal("brick", "coping", (-WIDE, WIDE)),
    "tunnel.lining": lining, "tunnel.wall-stone": cutting_wall("rubble", "coping"), "tunnel.wall-brick": cutting_wall("brick", "coping"), "tunnel.shaft": tunnel_shaft,
    "site.forest": forest, "site.sawmill": sawmill, "site.iron-mine": mine, "site.ironworks": works, "site.colliery": colliery,
    "town.house-1": house_1, "town.house-2": house_2, "town.house-3": house_3, "town.house-4": house_4, "town.house-5": house_5, "town.house-6": house_6,
    "town.church": church,
    "tree.conifer-1": conifer(14.5, 3.7, 4, "conifer-1"), "tree.conifer-2": conifer(11.5, 3.3, 3, "conifer-2"),
    "tree.broadleaf-1": broadleaf(13.0, [(0.2, 8.6, 0, 3.6, 3.9), (-2.3, 6.6, 1.2, 2.7, 2.5), (2.4, 6.9, -0.9, 2.6, 2.6), (0.3, 6.2, -2.4, 2.4, 2.2), (0.6, 6.4, 2.5, 2.3, 2.1)], "broadleaf-1"),
    "tree.broadleaf-2": broadleaf(10.5, [(0, 6.6, 0.2, 3.9, 3.0), (2.5, 5.2, 1.3, 2.4, 1.9), (-2.5, 5.4, -1.0, 2.5, 2.0), (0.4, 5.0, -2.6, 2.2, 1.8)], "broadleaf-2"),
}
PIECES = tuple(BUILDERS)


def kind(piece):
    return piece.split(".")[0]


# How far occlusion looks, and the ground under a piece; what hangs in the air has none.
REACH = {"engine": 2.5, "tender": 2.5, "wagon": 2.5, "load": 1.5, "track": 1.5, "signal": 2.0, "station": 6.0, "bridge": 5.0, "tunnel": 6.0, "site": 9.0, "town": 7.0, "tree": 5.0}
GROUND = {"engine": -0.45, "tender": -0.45, "wagon": -0.45, "load": 3.2, "track": 0.0, "bridge": None, "signal": 0.0, "signal.arm-danger": None, "signal.arm-clear": None, "tunnel.wall-stone": None, "tunnel.wall-brick": None}


def material(images):
    """The kit's one material on its two pages."""
    made = bpy.data.materials.get(MATERIAL)
    if made:
        return made
    made = bpy.data.materials.new(MATERIAL)
    made.use_nodes = True
    made.use_backface_culling = True
    nodes, links = made.node_tree.nodes, made.node_tree.links
    shader = next(node for node in nodes if node.type == "BSDF_PRINCIPLED")
    page = nodes.new("ShaderNodeTexImage")
    page.image = images[0]
    tint = nodes.new("ShaderNodeVertexColor")
    tint.layer_name = "Color"
    mix = nodes.new("ShaderNodeMix")
    mix.data_type, mix.blend_type = "RGBA", "MULTIPLY"
    mix.inputs[0].default_value = 1.0
    links.new(page.outputs["Color"], mix.inputs[6])
    links.new(tint.outputs["Color"], mix.inputs[7])
    links.new(mix.outputs[2], shader.inputs["Base Color"])
    packed = nodes.new("ShaderNodeTexImage")
    packed.image = images[1]
    split = nodes.new("ShaderNodeSeparateColor")
    links.new(packed.outputs["Color"], split.inputs["Color"])
    links.new(split.outputs["Green"], shader.inputs["Roughness"])
    links.new(split.outputs["Blue"], shader.inputs["Metallic"])
    return made


def build(piece, collection, level, images, location=(0, 0, 0), yaw=0.0):
    """One piece as one mesh object at ``location`` (glTF axes)."""
    part = Part(level)
    info = BUILDERS[piece](part)
    obj = part.mesh(f"railway.{piece}", material(images), collection, REACH[kind(piece)], GROUND.get(piece, GROUND.get(kind(piece), 0.0)))
    obj.location = C["to_blender"](location)
    obj.rotation_euler = (0, 0, math.radians(yaw))
    return obj, info


def pages():
    """The atlas as two packed images."""
    colour, packed = A["paint"]()
    return C["make_image"]("railway-colour", colour, True), C["make_image"]("railway-packed", packed, False)


def card(collection, images):
    """A square metre that carries the pages out of Blender."""
    part = Part(0)
    part.add([v(0, 0, 0), v(1, 0, 0), v(1, 1, 0), v(0, 1, 0)], [Vector((0, 0, 1))] * 4, [(0, 0), (1, 0), (1, 1), (0, 1)])
    return part.mesh("railway.atlas", material(images), collection, 1.0, None)


def validate(arguments, inputs):
    if not isinstance(arguments, dict) or arguments.get("schemaVersion") != 1 or set(arguments) != {"schemaVersion", "piece", "level"}:
        raise ValueError("railway-kit arguments must be {schemaVersion: 1, piece, level}")
    if arguments["piece"] != "atlas" and arguments["piece"] not in PIECES:
        raise ValueError(f"railway-kit piece must be atlas or one of {', '.join(PIECES)}")
    if arguments["level"] not in (0, 1, 2):
        raise ValueError("railway-kit level must be 0, 1 or 2")
    wanted = {"common", "atlas"} if arguments["piece"] == "atlas" else {"common", "atlas", "colour", "packed"}
    if set(inputs) != wanted:
        raise ValueError(f"railway-kit piece {arguments['piece']} takes the inputs {', '.join(sorted(wanted))}")


def generate(output_path, arguments, inputs):
    validate(arguments, inputs)
    use_common(inputs.load_source("common"))
    atlas = inputs.load_source("atlas")
    atlas["use_common"](inputs.load_source("common"))
    use_atlas(atlas)
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    piece, level = arguments["piece"], arguments["level"]
    collection, info = bpy.context.scene.collection, {}
    if piece == "atlas":
        obj = card(collection, pages())
    else:
        images = [bpy.data.images.load(str(inputs[name])) for name in ("colour", "packed")]
        images[0].name, images[1].name = "railway-colour", "railway-packed"
        images[1].colorspace_settings.name = "Non-Color"
        obj, info = build(piece, collection, level, images)
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=True, export_yup=True,
        export_texcoords=True, export_normals=True, export_tangents=False, export_vertex_color="MATERIAL", export_image_format="AUTO",
        export_animations=False, export_skins=False, export_morph=False, export_cameras=False, export_lights=False, export_extras=False)
    return {"recipe": RECIPE, "piece": piece, "level": level, "unit": "meter", "axes": "right-handed-y-up",
            "triangleCount": sum(len(polygon.vertices) - 2 for polygon in obj.data.polygons), **info}
