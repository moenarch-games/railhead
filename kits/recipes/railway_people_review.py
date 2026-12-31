"""Everybody of the railway people (kits/railway-people.md) from the built kit, dressed and as a wireframe with its triangles, and
the things they handle. Drawn on the processor:

    <blender> -b --factory-startup -P kits/recipes/railway_people_review.py -- <unpacked bundle> <picture.png>
"""

import json
import math
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

KEY = "railway-people."
bundle, picture = (Path(value) for value in sys.argv[sys.argv.index("--") + 1:][:2])
manifest = json.loads((bundle / "manifest.json").read_text())
scenes = {(entry["key"].removeprefix(KEY), entry["variant"]): bundle / entry["path"] for entry in manifest["assets"]}
people = sorted({key for key, _ in scenes if key.startswith("person.")})
things = sorted({key for key, _ in scenes if key.startswith(("thing.", "animal."))})

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine, scene.cycles.device, scene.cycles.samples = "CYCLES", "CPU", 24
scene.view_settings.view_transform = "Standard"


def plain(name, color, strength=0.0):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    shader = next(node for node in made.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = 0.95
    if strength:
        shader.inputs["Emission Color"].default_value = (*color, 1)
        shader.inputs["Emission Strength"].default_value = strength
    return made


clay, line, ink = plain("clay", (0.62, 0.60, 0.56)), plain("line", (0.02, 0.05, 0.12)), plain("ink", (0.05, 0.05, 0.05))
world = bpy.data.worlds.new("sky")
world.use_nodes = True
next(node for node in world.node_tree.nodes if node.type == "BACKGROUND").inputs[0].default_value = (0.70, 0.78, 0.88, 1)
scene.world = world
sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
sun.data.energy, sun.data.angle, sun.rotation_euler = 2.6, 0.05, (math.radians(40), 0, math.radians(-35))
scene.collection.objects.link(sun)
ground = bpy.data.meshes.new("ground")
ground.from_pydata([(-80, -80, 0), (80, -80, 0), (80, 80, 0), (-80, 80, 0)], [], [(0, 1, 2, 3)])
ground.materials.append(plain("ground", (0.42, 0.40, 0.34)))
scene.collection.objects.link(bpy.data.objects.new("ground", ground))


def stand(piece, variant, x, y, yaw, wire=False):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(scenes[piece, variant]))
    made = [o for o in bpy.data.objects if o not in before]
    rig = next((o for o in made if o.type == "ARMATURE"), None)
    if rig and piece.startswith("person."):
        # The arms down: about the way the figure looks.
        for side, sign in (("l", 1), ("r", -1)):
            bone = rig.pose.bones[f"upperarm_{side}"]
            place = bone.matrix.copy()
            turn = Matrix.Translation(place.translation) @ Matrix.Rotation(math.radians(72 * sign), 4, "Y") @ Matrix.Translation(-place.translation)
            bone.matrix = turn @ place
        bpy.context.view_layer.update()
    for o in [o for o in made if o.parent is None]:
        o.location, o.rotation_mode, o.rotation_euler = (x, y, 0), "XYZ", (0, 0, yaw)
    count = 0
    for o in [o for o in made if o.type == "MESH" and not o.name.startswith("Icosphere")]:
        count += sum(len(polygon.vertices) - 2 for polygon in o.data.polygons)
        if wire:
            copy = o.copy()
            copy.data = o.data.copy()
            scene.collection.objects.link(copy)
            copy.data.materials.clear()
            copy.data.materials.append(line)
            net = copy.modifiers.new("net", "WIREFRAME")
            net.thickness, net.use_even_offset = 0.007, False
            o.data.materials.clear()
            o.data.materials.append(clay)
    return count


def write(text, x, y, size=0.26):
    made = bpy.data.curves.new("text", "FONT")
    made.body, made.size, made.align_x = text, size, "CENTER"
    made.materials.append(ink)
    o = bpy.data.objects.new("text", made)
    o.location, o.rotation_euler = (x, y, 0.02), (0, 0, 0)
    scene.collection.objects.link(o)


for i, who in enumerate(people):
    x, y = (i % 8 - 3.5) * 2.6, -(i // 8) * 6.9
    stand(who, "default", x - 0.55, y, 0.35)
    stand(who, "default", x + 0.62, y + 0.35, math.pi + 0.5)
    fine = stand(who, "default", x - 0.55, y - 2.6, 0.35, wire=True)
    coarse = stand(who, "lod1", x + 0.62, y - 2.6, 0.35, wire=True)
    write(f"{who.removeprefix('person.')}", x, y - 3.6)
    write(f"{fine} and {coarse}", x, y - 3.98, 0.22)
wide = 0
for i, piece in enumerate(things):
    x, y = (i % 6 - 2.5) * 3.4, -15.2 - (i // 6) * 4.6
    count = stand(piece, "default", x, y, 0.9)
    write(f"{piece.split('.')[1]}: {count}", x, y - 1.9, 0.24)
camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
pitch, middle = math.radians(38), Vector((0, -9.0, 0))
camera.data.type, camera.data.ortho_scale = "ORTHO", 21.5
camera.location = middle + Vector((0, -math.cos(pitch), math.sin(pitch))) * 70
camera.rotation_euler = (math.pi / 2 - pitch, 0, 0)
scene.collection.objects.link(camera)
scene.camera = camera
scene.render.resolution_x, scene.render.resolution_y = 1800, 1420
scene.render.image_settings.file_format = "JPEG" if picture.suffix == ".jpg" else "PNG"
scene.render.filepath = str(picture)
picture.parent.mkdir(parents=True, exist_ok=True)
bpy.ops.render.render(write_still=True)
