"""What stands on the farmland round a railway (kits/railway-country.md) and the crops themselves: ricks, stooks, hay
cocks, gates and post-and-rail fences on one small atlas, and a tile of every crop as seen from the air.

The tools and most of the paint are the railway kit's (railway_kit.py, the input ``kit``, and railway_atlas.py, the input
``atlas``), so that a rick's thatch is a cottage's. Authored in glTF axes: metres, +Y up, the origin on the ground in the
middle; a fence and a gate run along x. One run writes everything as nodes named after their pieces; a crop is a square
of ``CROP_METRES`` that carries its picture, its rows along x.
"""

import math

import bpy
import numpy as np
from mathutils import Vector

RECIPE = "railway-country-v1"
CROP_METRES = 10.0
CROP_EDGE = 256
K, A, C = {}, {}, {}


def v(*p):
    return Vector(p[0] if len(p) == 1 else p)


# -- the farm ---------------------------------------------------------------------------------------------------------


def rick(p):
    """A stack of hay under a thatched ridge, on a staddle of timber."""
    p.box((-3.2, 0.0, -2.0), (3.2, 0.35, 2.0), "oak")
    n = 3
    rows = [(3.0, 1.8, 0.35), (3.5, 2.2, 1.5), (3.6, 2.3, 2.6)]
    for (x0, z0, y0), (x1, z1, y1) in zip(rows, rows[1:]):
        for side in (-1, 1):
            quad = [(-x0, y0, side * z0), (x0, y0, side * z0), (x1, y1, side * z1), (-x1, y1, side * z1)]
            p.poly(quad if side > 0 else quad[::-1], "hay")
            quad = [(side * x0, y0, z0), (side * x0, y0, -z0), (side * x1, y1, -z1), (side * x1, y1, z1)]
            p.poly(quad if side > 0 else quad[::-1], "hay")
    # The thatch: rounded at the ridge, hipped at the ends.
    eave, ridge = (3.95, 2.65, 2.45), (2.5, 4.7)
    ring = [(eave[0], eave[1]), (eave[0] * 0.86, eave[1] * 0.62), (ridge[0], 0.0)]
    high = [eave[2], eave[2] + 1.35, ridge[1]]
    for i in range(n - 1):
        (xa, za), (xb, zb), ya, yb = ring[i], ring[i + 1], high[i], high[i + 1]
        for side in (-1, 1):
            quad = [(-xa, ya, side * za), (xa, ya, side * za), (xb, yb, side * zb), (-xb, yb, side * zb)]
            p.poly(quad if side > 0 else quad[::-1], "thatch")
            quad = [(side * xa, ya, za), (side * xa, ya, -za), (side * xb, yb, -zb), (side * xb, yb, zb)]
            p.poly(quad if side > 0 else quad[::-1], "thatch")
    p.poly([(-eave[0], eave[2], eave[1]), (-eave[0], eave[2], -eave[1]), (eave[0], eave[2], -eave[1]), (eave[0], eave[2], eave[1])], "hay")


def cocks(p):
    """Three cocks of hay, as they stand in a meadow."""
    for i, (x, z, size) in enumerate(((-2.1, 0.4, 1.0), (0.7, -1.1, 1.12), (2.2, 1.0, 0.92))):
        p.ball((x, 0.1, z), (1.15 * size, 1.75 * size, 1.15 * size), 7, 4, "hay", ("cock", i), 0.1, low=0.0)


def stooks(p):
    """Stooks of six sheaves in two rows, leaned against each other."""
    for i, (x, z) in enumerate(((-2.6, -1.4), (0.1, -1.6), (2.7, -1.3), (-2.4, 1.5), (0.2, 1.4), (2.5, 1.6))):
        for side in (-1, 1):
            for k in range(3):
                a = v(x + 0.42 * (k - 1), 0.0, z + side * 0.42)
                b = v(x + 0.36 * (k - 1) + 0.05 * C["rnd"]("sheaf", i, side, k), 1.35, z + side * 0.06)
                p.lathe(a, b, [(0, 0.24), (0.62, 0.16), (1.40, 0.24)], 4, "straw")


def gate(p):
    """A field gate of five bars between two posts, 3.4 m wide."""
    for x in (-1.75, 1.75):
        p.beam((x, -0.3, 0), (x, 1.6, 0), 0.24, 0.24, "oak", up=(1, 0, 0))
    for y in (0.3, 0.55, 0.8, 1.05, 1.32):
        p.beam((-1.6, y, 0), (1.6, y, 0), 0.07, 0.10, "lime-wood", caps=False)
    for x in (-1.55, 1.55):
        p.beam((x, 0.2, 0), (x, 1.42, 0), 0.10, 0.09, "lime-wood", up=(1, 0, 0))
    p.beam((-1.5, 1.28, 0.03), (1.5, 0.32, 0.03), 0.07, 0.08, "lime-wood", caps=False)


def rails(p):
    """Eight metres of post and rail."""
    for x in (-4.0, -2.0, 0.0, 2.0):
        lean = 0.05 * (C["rnd"]("post", x) - 0.5)
        p.beam((x, -0.3, 0), (x + lean, 1.25, lean), 0.17, 0.15, "oak", up=(1, 0, 0))
    for y in (0.45, 0.8, 1.12):
        p.beam((-4.0, y, 0.07), (4.0, y, 0.07), 0.05, 0.12, "lime-wood", caps=False)


THINGS = {"rick": rick, "cocks": cocks, "stooks": stooks, "gate": gate, "rails": rails}

# -- the atlas of the things ------------------------------------------------------------------------------------------

EDGE, GUTTER = 512, 8
CELLS = {"thatch": (0, 0, 256, 256, 6.0, 0.97), "hay": (256, 0, 256, 256, 5.0, 0.97), "straw": (0, 256, 128, 128, 2.5, 0.95)}
PAINTS = {"oak": (0x6E5238, 0.8, 0.0), "lime-wood": (0xA89B83, 0.85, 0.0)}


def small_atlas(atlas):
    """The railway kit's painter, on a page of this kit's own cells."""
    surface = atlas["surface"]

    def painted(name, size):
        if name == "hay":
            return atlas["pick"]((0x8C7A45, 0xA8955A, 0xBBA96B), atlas["noise"](size, 7, 311, 4, stretch=(2, 5)))
        if name == "straw":
            return atlas["pick"]((0xB8973F, 0xD0B25A, 0xE0C878), atlas["noise"](size, 6, 321, 4, stretch=(9, 1)))
        return surface(name, size)

    atlas.update(EDGE=EDGE, GUTTER=GUTTER, CELLS=CELLS, DECALS={}, PAINTS=PAINTS, SWATCHES=(256, 256, 32, 8), surface=painted)
    return atlas


# -- crops --------------------------------------------------------------------------------------------------------------


def rows(size, count, wave, seed):
    """0 on the middle of a row and 1 half way to the next, the rows along x and a little crooked."""
    x, y = A["grid"](size)
    bend = wave * (A["noise"](size, 4, seed, 2) - 0.5)
    return np.abs(((y + bend) * count) % 1 - 0.5) * 2


def ripe(size):
    """Corn ready to cut: drilled rows, and where the wind has laid it."""
    image = A["pick"]((0xA98A3C, 0xC7A752, 0xD9BE6E), 0.25 + 0.6 * A["noise"](size, 6, 401, 4, stretch=(1, 3)))
    laid = np.clip((A["noise"](size, 3, 407, 2) - 0.58) / 0.12, 0, 1)
    return image * (1 - 0.16 * rows(size, 22, 0.02, 403) * (1 - laid) - 0.10 * laid)[..., None]


def green(size):
    """Corn in the blade."""
    image = A["pick"]((0x5C7A2F, 0x73923B, 0x8BA64C), 0.2 + 0.7 * A["noise"](size, 6, 411, 4, stretch=(1, 3)))
    return image * (1 - 0.22 * rows(size, 18, 0.02, 413))[..., None]


def stubble(size):
    """A field that has been cut: pale, the straw in swathes."""
    band = rows(size, 4, 0.05, 421)
    image = A["pick"]((0xA89760, 0xBCAB74, 0xCDBE8A), A["noise"](size, 9, 423, 4, stretch=(3, 1)))
    swathe = np.clip((0.42 - band) / 0.16, 0, 1)[..., None]
    straw = A["pick"]((0xC9AE62, 0xDCC47C), A["noise"](size, 20, 425, 3, stretch=(2, 1)))
    return image * (1 - swathe) + straw * swathe


def plough(size):
    """Turned earth: a furrow every 0.7 m, one side of it in the light."""
    furrow = (A["grid"](size)[1] * 14 + 0.6 * (A["noise"](size, 4, 431, 2) - 0.5)) % 1
    image = A["pick"]((0x5B4330, 0x6D523A, 0x7E6147), A["noise"](size, 12, 433, 4))
    light = 1 + 0.26 * np.sin(2 * np.pi * furrow) - 0.18 * np.clip(1 - np.abs(furrow - 0.85) / 0.12, 0, 1)
    return image * light[..., None]


def roots(size):
    """Turnips: tufts in rows a metre apart over brown earth."""
    x, y = A["grid"](size)
    earth = A["pick"]((0x64503A, 0x786148), A["noise"](size, 10, 441, 4))
    random = np.random.RandomState(443)
    count, along = 10, 22
    row = np.floor(y * count).astype(int) % count
    shift, tone = random.rand(count), random.rand(count, along)
    place = (x * along + shift[row]) % along
    column = np.floor(place).astype(int) % along
    far = np.hypot((place % 1 - 0.5) * 1.0, (y * count % 1 - 0.5) * along / count) + 0.35 * (A["noise"](size, 40, 445, 2) - 0.5)
    leaf = np.clip((0.55 + 0.12 * tone[row, column] - far) / 0.16, 0, 1)[..., None]
    crown = A["pick"]((0x4B6B2C, 0x628237, 0x7F9C4B), np.clip(0.9 - far, 0, 1))
    return earth * (1 - leaf) + crown * leaf


CROPS = {"ripe": ripe, "green": green, "stubble": stubble, "plough": plough, "roots": roots}


def crop(name, collection):
    """A square of a crop on the ground with its picture."""
    image = C["make_image"](f"railway-country-{name}", np.clip(CROPS[name](CROP_EDGE), 0, 1), True)
    material = bpy.data.materials.new(f"railway-country-{name}")
    material.use_nodes = True
    material.use_backface_culling = True
    nodes = material.node_tree.nodes
    shader = next(node for node in nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Roughness"].default_value = 0.95
    page = nodes.new("ShaderNodeTexImage")
    page.image = image
    material.node_tree.links.new(page.outputs["Color"], shader.inputs["Base Color"])
    half = CROP_METRES / 2
    mesh = bpy.data.meshes.new(f"crop.{name}")
    corners = [(-half, 0, half), (half, 0, half), (half, 0, -half), (-half, 0, -half)]
    mesh.from_pydata([C["to_blender"](corner) for corner in corners], [], [(0, 1, 2, 3)])
    mesh.materials.append(material)
    layer = mesh.uv_layers.new(name="UVMap")
    layer.data.foreach_set("uv", [0, 0, 1, 0, 1, 1, 0, 1])
    collection.objects.link(bpy.data.objects.new(f"crop.{name}", mesh))


def validate(arguments, inputs):
    if arguments != {"schemaVersion": 1}:
        raise ValueError("railway-country arguments must be {schemaVersion: 1}")
    if set(inputs) != {"common", "atlas", "kit"}:
        raise ValueError("railway-country takes the inputs common, atlas and kit")


def generate(output_path, arguments, inputs):
    validate(arguments, inputs)
    common, atlas, kit = (inputs.load_source(name) for name in ("common", "atlas", "kit"))
    C.update({name: common[name] for name in common["NAMES"]})
    atlas["use_common"](common)
    A.update(atlas)
    kit["use_common"](common)
    kit["use_atlas"](small_atlas(atlas))
    kit["MATERIAL"] = "railway-country"
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    collection = bpy.context.scene.collection
    colour, packed = atlas["paint"]()
    images = [C["make_image"]("railway-country-colour", colour, True), C["make_image"]("railway-country-packed", packed, False)]
    pieces = {}
    for name, make in THINGS.items():
        part = kit["Part"](0)
        make(part)
        part.mesh(name, kit["material"](images), collection, 2.5, 0.0)
        pieces[name] = {}
    for name in CROPS:
        crop(name, collection)
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=False, export_yup=True,
        export_texcoords=True, export_normals=True, export_tangents=False, export_vertex_color="MATERIAL", export_image_format="AUTO",
        export_animations=False, export_skins=False, export_morph=False, export_cameras=False, export_lights=False, export_extras=False)
    count = sum(len(polygon.vertices) - 2 for obj in collection.objects if obj.type == "MESH" for polygon in obj.data.polygons)
    return {"recipe": RECIPE, "unit": "meter", "axes": "right-handed-y-up", "triangleCount": count, "pieces": pieces, "crops": {name: {"metres": CROP_METRES} for name in CROPS}}
