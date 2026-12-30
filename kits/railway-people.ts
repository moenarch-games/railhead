// Build the people of Railhead's railways (kits/railway-people.md), the rolling release `railway-people`: passengers, staff and
// workers of 1838 on the shared humanoid skeleton with their movements, the animals of a pasture, and what people push and carry.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/railway-people.ts [--textures half]
// Everybody is made in one external.blender.script@1 run (kits/recipes/railway_people.py). Their movements are recordings of the
// live release `humanoid-animations`, fitted to them; the animals are those of `animal-animations` with small textures and few clips.
import path from "node:path";
import { mkdir, readFile } from "node:fs/promises";
import { KHRTextureBasisu, Logger, NodeIO, cloneDocument, prune, type Accessor, type Animation, type Document } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec, type BlenderSpecInput } from "asset-tooling/blender-script-spec.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { canonicalJson } from "asset-tooling/canonical.ts";
import { measureFeet } from "asset-tooling/foot-contacts.ts";
import { fitClips, openAnimationKit } from "asset-tooling/humanoid-animation-fit.ts";
import { HUMANOID_LEGS } from "asset-tooling/humanoid-retarget.ts";
import { buildKitPart, documentBounds, exportKitBundle, round, round3, triangles } from "asset-tooling/kit-bundle.ts";
import type { AssetRef } from "asset-tooling/operations.ts";
import { openKit, sceneOf } from "asset-tooling/released-scenes.ts";
import { releasedKit } from "asset-tooling/released-kit.ts";
import { add, denseClip, qmul, restPoseOf, rigOf, rotate, worldOf, writeClip, type Q4, type Rig, type V3 } from "asset-tooling/skeletal-clip.ts";

type Json = Record<string, any>;
/** One rolling release, never numbered. */
export const PEOPLE_KIT = "railway-people";
/** What the kit may cost: materials, megabytes of textures on the graphics card and of download, and what one entry may. */
export const PEOPLE_BUDGET = { materials: 6, textureMemoryMB: 1, downloadMB: 3, maxTriangles: 900, maxDrawCalls: 1 };
const RECIPES = path.join(import.meta.dirname, "recipes");
export const PEOPLE_TAR_NAME = "railway-people.kit.tar";
export const PEOPLE_DESCRIPTOR = "railway-people-descriptor";
export const peopleKey = (piece: string) => `${PEOPLE_KIT}.${piece}`;

/** What people do, by the names they have here, and the recordings of it. */
export const PEOPLE_MOTIONS: Readonly<Record<string, string>> = {
  "stand": "Stand_Easy_Loop", "shift": "Wait_Shift_Loop", "wait": "Wait_Bus_Loop", "hips": "Wait_Hips_Loop", "arms": "Idle_FoldArms_Loop", "talk": "Idle_Talking_Loop",
  "look": "Check_Handheld_Loop", "sit": "Sit_Chair_Loop", "wave": "Emote_Wave",
  "walk": "Walk_Easy_Loop", "stroll": "Walk_Relaxed_Loop", "brisk": "Walk_Brisk_Loop", "skip": "Walk_Happy_Loop", "jog": "Jog_Easy_Loop",
  "barrow": "Wheelbarrow_Loop", "carry": "Carry_Box_Walk_Loop",
  "pick": "Gather_Mine_Loop", "chop": "Gather_Chop_Loop", "dig": "Dig_Loop", "saw": "Saw_Loop", "sweep": "Sweep_Loop",
};
/** The animals of a pasture, by their name in `animal-animations`, and the clips they keep. */
export const PEOPLE_ANIMALS: Readonly<Record<string, readonly string[]>> = {
  "cow": ["Idle", "Eat", "LookAround", "Walk", "Rest"], "cow-brown": ["Idle", "Eat", "LookAround", "Walk", "Rest"],
  "sheep": ["Idle", "Eat", "LookAround", "Walk", "Rest"], "horse": ["Idle", "Eat", "LookAround", "Walk", "Shake"],
};
const ANIMAL_EDGE = 128;
/** A planted foot may move this far over the ground, in metres: seven centimetres are a pixel of the nearest view. */
export const PEOPLE_SLIDE = 0.035;
/** How far a key may be from the recording, as a quaternion's part: half a degree. */
const TOLERANCE = 0.005;
/** The levels of a person end here, in metres at the reference field of view. */
const PERSON_END = 70, LOD_REFERENCE_FOV_Y = 60;

const io = new NodeIO().registerExtensions([KHRTextureBasisu]);
const quiet = (document: Document) => document.setLogger(new Logger(Logger.Verbosity.WARN));
const matrix = (q: Q4) => [0, 1, 2].map((row) => [0, 1, 2].map((column) => rotate(q, [0, 1, 2].map((k) => (k === column ? 1 : 0)) as V3)[row]!));

/** A turn needs no more than sixteen bits a number, a time no more than a float. */
function small(document: Document) {
  const seen = new Set<Accessor>();
  for (const animation of document.getRoot().listAnimations()) for (const channel of animation.listChannels()) {
    const output = channel.getSampler()!.getOutput()!;
    if (channel.getTargetPath() !== "rotation" || seen.has(output)) continue;
    seen.add(output);
    output.setArray(Int16Array.from(output.getArray()!, (value) => Math.round(Math.max(-1, Math.min(1, value)) * 32767))).setNormalized(true);
  }
}

/** Takes a movement out with all its keys. */
function forget(animation: Animation) {
  const samplers = animation.listSamplers(), keys = new Set(samplers.flatMap((sampler) => [sampler.getInput()!, sampler.getOutput()!]));
  for (const part of [...animation.listChannels(), ...samplers]) part.dispose();
  animation.dispose();
  for (const accessor of keys) if (accessor.listParents().every((parent) => parent.propertyType === "Root")) accessor.dispose();
}

/** Where the joints of the man of the animation kit rest, and how his right hand holds a tool. */
async function figureOf(directory: string) {
  const manifest = JSON.parse(await readFile(path.join(directory, "manifest.json"), "utf8")) as { assets: { key: string; variant: string; path: string; attachments?: { name: string; path: string }[] }[] };
  const man = manifest.assets.find(({ key, variant }) => key === "humanoid-animations.mannequin" && variant === "male")!;
  const rig = rigOf(await io.read(path.join(directory, man.path))), rest = worldOf(rig, restPoseOf(rig));
  const { sockets } = JSON.parse(await readFile(path.join(directory, man.attachments!.find(({ name }) => name === "humanoid-sockets")!.path), "utf8")) as { sockets: { id: string; joint: string; translation: V3; rotation: Q4 }[] };
  const socket = sockets.find(({ id }) => id === "hand_r.weapon")!, hand = rig.index.get(socket.joint)!, turn = rest.r[hand]!;
  const wanted = ["root", "pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "Head", ...["l", "r"].flatMap((side) => ["clavicle", "upperarm", "lowerarm", "hand", "thigh", "calf", "foot", "ball"].map((joint) => `${joint}_${side}`))];
  return {
    joints: Object.fromEntries(wanted.map((joint) => [joint, rest.p[rig.index.get(joint)!]!.map((value) => round(value))])),
    grip: { at: add(rest.p[hand]!, rotate(turn, socket.translation)).map((value) => round(value)), turn: matrix(qmul(turn, socket.rotation)).map((row) => row.map((value) => round(value))) },
  };
}

export type PeopleClip = { name: string; clip: string; seconds: number; loop: boolean; metresPerSecond: number; metresPerLoop: number; slide?: number };

export async function buildRailwayPeople({ outDir, log = () => {} }: { outDir: string; log?: (line: string) => void }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  log("fetch the movements and the animals");
  const [moves, herd] = await Promise.all([releasedKit("humanoid-animations", "humanoid-animations.kit.tar"), openKit({ release: "animal-animations", tar: "animal-animations.tar", prefix: "animal." })]);
  const recipe = await readKitRecipe(RECIPES, "railway_people.py");
  log("dress everybody");
  const part = await buildKitPart(root, {
    workspace: path.join(root, "everybody"), files: { "railway_people.py": recipe.bytes }, use: "source", allowedValidatorWarnings: ["NODE_SKINNED_MESH_NON_ROOT"],
    spec: blenderScriptSpec({
      assetId: peopleKey("everybody"), blenderVersion: recipe.blenderVersion, output: "railway-people.glb", arguments: { schemaVersion: 1, ...await figureOf(moves.directory) } as Json,
      inputs: { script: { path: "railway_people.py", sha256: recipe.sha256 } } as { script: BlenderSpecInput } & Record<string, BlenderSpecInput>,
    }),
  });
  const whole = quiet(part.document), { people, things } = part.observations as { people: Record<string, { child: boolean; tool: string | null }>; things: Record<string, Json> };
  const built: { key: string; variant: string; asset: AssetRef; document: Document }[] = [], assets: Json[] = [];
  const store = async (piece: string, variant: string, document: Document) => {
    const { asset } = await storeAssetObject(root, { bytes: await io.writeBinary(document), kind: "scene", mediaType: "model/gltf-binary" });
    built.push({ key: peopleKey(piece), variant, asset, document });
  };
  /** The whole with one mesh node, and the skeleton if that has a skin. */
  const alone = async (name: string) => {
    const document = quiet(cloneDocument(whole)), kept = document.getRoot().listNodes().find((node) => node.getName() === name)!;
    for (const node of document.getRoot().listNodes()) if (node.getMesh() && node !== kept) node.dispose();
    if (kept.getSkin()) document.getRoot().listScenes()[0]!.addChild(kept);
    else for (const skin of document.getRoot().listSkins()) { for (const joint of skin.listJoints()) joint.dispose(); skin.dispose(); }
    await document.transform(prune());
    return document;
  };
  const described = (documents: readonly Document[], end: number) => {
    const bounds = documentBounds(documents[0]!), radius = round(Math.hypot(...[0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!)) / 2), tan = Math.tan((LOD_REFERENCE_FOV_Y / 2) * Math.PI / 180);
    return {
      bounds, collision: "none", lods: {
        boundingSphere: { center: round3([0, 1, 2].map((k) => (bounds.min[k]! + bounds.max[k]!) / 2)), radius },
        levels: documents.map((document, level) => ({ variant: level === 0 ? "default" : `lod${level}`, triangles: triangles(document), minScreenSize: level < documents.length - 1 ? round(Number((radius / (end * tan)).toFixed(4))) : 0, referenceMaxDistance: level < documents.length - 1 ? end : null })),
      },
    };
  };

  for (const [who, { child, tool }] of Object.entries(people)) {
    const documents = await Promise.all([who, `${who}.lod1`].map(alone));
    for (const [level, document] of documents.entries()) await store(`person.${who}`, level === 0 ? "default" : "lod1", document);
    assets.push({ key: peopleKey(`person.${who}`), role: "person", child, ...(tool ? { tool } : {}), ...described(documents, PERSON_END) });
  }
  for (const [thing, { triangles: _, ...said }] of Object.entries(things)) {
    const document = await alone(thing);
    await store(`thing.${thing}`, "default", document);
    assets.push({ key: peopleKey(`thing.${thing}`), role: "thing", ...said, ...described([document], PERSON_END) });
  }

  log("teach them to move");
  const figure = await alone(Object.keys(people)[0]!);
  const report = await fitClips(await openAnimationKit(moves.directory), figure, { clips: PEOPLE_MOTIONS });
  const rig: Rig = rigOf(figure), dense = figure.getRoot().listAnimations().map((animation) => ({ name: animation.getName(), clip: denseClip(rig, animation) }));
  for (const animation of figure.getRoot().listAnimations()) forget(animation);
  const clips: PeopleClip[] = dense.map(({ name, clip }) => {
    writeClip(figure, rig, { ...clip, name }, { tolerance: TOLERANCE });
    const said = report[name]!, slide = said.metresPerSecond > 0 ? round(measureFeet(rig, clip, HUMANOID_LEGS, { loop: said.loop, travels: true }).slide) : undefined;
    if (slide !== undefined && slide > PEOPLE_SLIDE) throw new Error(`${name}: a planted foot slides ${slide} m`);
    return { name, ...said, ...(slide === undefined ? {} : { slide }) };
  });
  // Only the skeleton stays.
  for (const node of figure.getRoot().listNodes()) if (node.getMesh()) node.dispose();
  for (const part of [...figure.getRoot().listMeshes(), ...figure.getRoot().listSkins()]) part.dispose();
  small(figure);
  await figure.transform(prune({ keepLeaves: true }));
  await store("motion.people", "default", figure);

  const animals: Json = {};
  for (const [animal, kept] of Object.entries(PEOPLE_ANIMALS)) {
    log(`lead the ${animal} here`);
    const document = await sceneOf(herd, animal, "default", { edge: ANIMAL_EDGE, maps: "colour" }), skin = document.getRoot().listSkins()[0]!;
    const own = rigOf(document, skin.listJoints()[0]!.getName()), catalogue = herd.catalogues.get(`${herd.source.prefix}${animal}`)!;
    for (const animation of document.getRoot().listAnimations()) {
      const name = animation.getName(), clip = kept.includes(name) ? denseClip(own, animation) : undefined;
      forget(animation);
      if (clip) writeClip(document, own, { ...clip, name }, { tolerance: TOLERANCE });
    }
    small(document);
    await document.transform(prune());
    await store(`animal.${animal}`, "default", document);
    assets.push({ key: peopleKey(`animal.${animal}`), role: "animal", ...described([document], PERSON_END) });
    animals[animal] = Object.fromEntries(kept.map((name) => {
      const clip = (catalogue.clips as Json[]).find((each) => each.name === name)!;
      return [name, { seconds: clip.seconds, loop: clip.loop, metresPerSecond: clip.travel?.metresPerSecond ?? 0 }];
    }));
  }

  const descriptor = {
    schema: `${PEOPLE_DESCRIPTOR}-v1`, units: "metre", up: "+Y", handedness: "right", facing: "+Z", origin: "on the ground between the feet; a barrow and a trunk have the origin of who holds them",
    sizes: "everybody is a man 1.83 m tall in height; scale a woman to 0.93 and a child to 0.62 to 0.75, whose head is large already",
    motions: { key: peopleKey("motion.people"), clips }, animals, assets,
    lodSelection: {
      metric: "projected-bounding-sphere-height-fraction", referenceFovYDegrees: LOD_REFERENCE_FOV_Y,
      rule: "Use the first level whose minScreenSize is at most the asset's projected bounding-sphere diameter divided by the viewport height (radius / (distance * tan(fovY / 2)), scaled by the instance scale).",
    },
  };
  const descriptorAsset = (await storeAssetObject(root, { bytes: Buffer.from(`${canonicalJson(descriptor as never)}\n`), kind: PEOPLE_DESCRIPTOR, mediaType: "application/json" })).asset;
  const packed = await exportKitBundle(root, {
    tarName: PEOPLE_TAR_NAME, log,
    invocation: {
      parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: built.map(({ key, variant }, index) => ({ key, variant, ...(index === 0 ? { attachments: [{ name: PEOPLE_DESCRIPTOR }] } : {}) })) },
      inputs: { assets: built.map(({ asset }) => asset), attachments: [descriptorAsset] },
    },
  });
  return {
    ...packed, descriptor: descriptor as Json, documents: Object.fromEntries(built.map(({ key, variant, document }) => [`${key}/${variant}`, document])) as Record<string, Document>,
    lineage: {
      release: PEOPLE_KIT, descriptor: descriptorAsset, recipe: { "kits/recipes/railway_people.py": recipe.sha256 }, blenderVersion: recipe.blenderVersion,
      releases: { "humanoid-animations": moves.sha256, "animal-animations": herd.sha256 },
      provenance: "people and things: original; movements: the humanoid animation kit (CMU motion capture, free to use; Universal Animation Library, CC0); animals: the animal animation kit, after Quaternius (CC0)",
    },
  };
}

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: "railway-people", budget: PEOPLE_BUDGET, build: buildRailwayPeople });
