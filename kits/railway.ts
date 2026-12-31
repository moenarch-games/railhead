// Build Railhead's railway kit (kits/railway.md) from the scripted recipes kits/recipes/railway_kit.py and
// railway_atlas.py:
//   ASSET_TOOLING_BLENDER=<blender> bun kits/railway.ts [--textures half]
// One external.blender.script@1 run paints the shared atlas, then every piece's level is a run that takes its pages as
// declared inputs, imported through scene.import.gltf@2. It builds in target/kits/railway and writes the finished models to
// assets/kits/railway.
import path from "node:path";
import { mkdir } from "node:fs/promises";
import { NodeIO, type Document } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec, type BlenderSpecInput } from "asset-tooling/blender-script-spec.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { canonicalJson } from "asset-tooling/canonical.ts";
import { sha256Bytes } from "asset-tooling/hash.ts";
import { buildKitPart, documentBounds, exportKitBundle, ktx2Assets, round, round3, scaledLodDistances, triangles, type KitPart } from "asset-tooling/kit-bundle.ts";
import type { AssetRef } from "asset-tooling/operations.ts";

/** Every piece, its triangle ceilings at the three levels, and what it is. */
export const RAILWAY_PIECES = {
  "engine": { ceiling: [4000, 1200, 300], origin: "rails" },
  "tender": { ceiling: [1500, 500, 160], origin: "rails" },
  "wagon.coach": { ceiling: [1500, 500, 100], origin: "rails" },
  "wagon.timber": { ceiling: [1000, 400, 80], origin: "rails" },
  "wagon.ore": { ceiling: [1000, 400, 80], origin: "rails" },
  "wagon.coal": { ceiling: [1000, 400, 80], origin: "rails" },
  "wagon.van": { ceiling: [1000, 400, 80], origin: "rails" },
  "load.logs": { ceiling: [600, 200, 80], origin: "rails" },
  "load.ore": { ceiling: [300, 80, 20], origin: "rails" },
  "load.coal": { ceiling: [300, 80, 20], origin: "rails" },
  "track.straight": { ceiling: [120, 16, 8], origin: "bed" },
  "track.buffer-stop": { ceiling: [400, 120, 50], origin: "bed" },
  "track.lever": { ceiling: [250, 100, 50], origin: "bed" },
  "track.diamond": { ceiling: [60, 30, 20], origin: "bed" },
  "signal.block": { ceiling: [300, 60, 30], origin: "bed" },
  "signal.junction": { ceiling: [400, 90, 40], origin: "bed" },
  "signal.arm-danger": { ceiling: [140, 70, 40], origin: "pivot" },
  "signal.arm-clear": { ceiling: [140, 70, 40], origin: "pivot" },
  "station.platform": { ceiling: [600, 100, 40], origin: "bed" },
  "station.platform-end": { ceiling: [120, 30, 30], origin: "bed" },
  "station.house": { ceiling: [4000, 1200, 400], origin: "bed" },
  "station.water-tower": { ceiling: [900, 300, 60], origin: "ground" },
  "station.shelter": { ceiling: [300, 100, 60], origin: "bed" },
  "station.footbridge": { ceiling: [1400, 400, 140], origin: "bed" },
  "bridge.arch": { ceiling: [600, 250, 90], origin: "bed" },
  "bridge.girder": { ceiling: [1000, 300, 70], origin: "bed" },
  "bridge.truss": { ceiling: [700, 300, 100], origin: "bed" },
  "bridge.pier": { ceiling: [60, 30, 20], origin: "foot" },
  "bridge.abutment": { ceiling: [200, 80, 40], origin: "bed" },
  "bridge.over": { ceiling: [600, 200, 80], origin: "bed" },
  "bridge.arch-wide": { ceiling: [600, 250, 90], origin: "bed" },
  "bridge.pier-wide": { ceiling: [60, 30, 20], origin: "foot" },
  "bridge.abutment-wide": { ceiling: [260, 80, 40], origin: "bed" },
  "tunnel.portal-stone": { ceiling: [900, 260, 120], origin: "bed" },
  "tunnel.portal-brick": { ceiling: [900, 260, 120], origin: "bed" },
  "tunnel.portal-wide-stone": { ceiling: [1500, 420, 160], origin: "bed" },
  "tunnel.portal-wide-brick": { ceiling: [1500, 420, 160], origin: "bed" },
  "tunnel.lining": { ceiling: [220, 60, 30], origin: "bed" },
  "tunnel.wall-stone": { ceiling: [160, 40, 20], origin: "top" },
  "tunnel.wall-brick": { ceiling: [160, 40, 20], origin: "top" },
  "tunnel.shaft": { ceiling: [900, 200, 80], origin: "ground" },
  "site.forest": { ceiling: [8000, 2000, 600], origin: "ground" },
  "site.sawmill": { ceiling: [8000, 2000, 600], origin: "ground" },
  "site.iron-mine": { ceiling: [8000, 2000, 600], origin: "ground" },
  "site.ironworks": { ceiling: [8000, 2000, 600], origin: "ground" },
  "site.colliery": { ceiling: [8000, 2000, 600], origin: "ground" },
  "town.house-1": { ceiling: [1200, 300, 60], origin: "ground" },
  "town.house-2": { ceiling: [1200, 300, 60], origin: "ground" },
  "town.house-3": { ceiling: [1200, 300, 60], origin: "ground" },
  "town.house-4": { ceiling: [1200, 300, 60], origin: "ground" },
  "town.house-5": { ceiling: [1200, 300, 80], origin: "ground" },
  "town.house-6": { ceiling: [1200, 300, 80], origin: "ground" },
  "town.church": { ceiling: [1600, 500, 100], origin: "ground" },
  "tree.conifer-1": { ceiling: [120, 40, 20], origin: "ground" },
  "tree.conifer-2": { ceiling: [120, 40, 20], origin: "ground" },
  "tree.broadleaf-1": { ceiling: [320, 110, 20], origin: "ground" },
  "tree.broadleaf-2": { ceiling: [320, 110, 20], origin: "ground" },
} as const satisfies Record<string, { ceiling: readonly [number, number, number]; origin: "rails" | "bed" | "ground" | "foot" | "pivot" | "top" }>;
export type RailwayPiece = keyof typeof RAILWAY_PIECES;
export const RAILWAY_PIECE_NAMES = Object.keys(RAILWAY_PIECES) as RailwayPiece[];
export const RAILWAY_VARIANTS = ["default", "lod1", "lod2"] as const;
/** One rolling release, never numbered. */
export const RAILWAY_KIT = "railway-kit";
/** What the kit may cost: materials, megabytes of textures on the graphics card and of download. */
export const RAILWAY_BUDGET = { materials: 1, textureMemoryMB: 12, downloadMB: 6 };
const RECIPES = path.join(import.meta.dirname, "recipes");
export const RAILWAY_TAR_NAME = "railway.kit.tar";
export const RAILWAY_MATERIAL = "railway";
export const RAILWAY_DESCRIPTOR_SCHEMA = "railway-kit-descriptor-v1";
export const RAILWAY_DESCRIPTOR_ATTACHMENT = "railway-kit-descriptor";
/** Where full detail and lod1 end for a piece up to 1 m across, in metres at the reference FOV; larger pieces keep them longer. */
export const RAILWAY_LOD_DISTANCES = [60, 180] as const;
/** The measures the pieces share: railway_kit.py's constants of the same names. */
export const RAILWAY_MEASURES = {
  gauge: 2.5, railTop: 0.9, couplingHeight: 1.15, track: 10, spacing: 10,
  platform: { unit: 15, top: 1.32, edge: 2.85, trackMiddle: 6.2 },
  bridge: { arch: 16, girder: 30, truss: 10, over: 15, pier: 4, archSeat: 8, girderSeat: 2.6 },
  tunnel: { top: 10, half: 7, depth: 3, wall: 5, wallHigh: 10 },
  lengths: { engine: 13, tender: 9, wagon: 14 },
};
const LOD_REFERENCE_FOV_Y = 60;
/** Observations a piece may declare that the descriptor passes on. */
const EXTRAS = ["axles", "wheelRadii", "chimney", "doors", "door", "seats", "load", "loading", "unit", "axis", "seat", "bed", "length", "platform", "awning", "arm", "bores", "smoke"] as const;

export const railwayKey = (piece: RailwayPiece) => `railway.${piece}`;

type Inputs = { script: BlenderSpecInput } & Record<string, BlenderSpecInput>;
export function createRailwaySpec({ piece, level, inputs, blenderVersion }: { piece: RailwayPiece | "atlas"; level: number; inputs: Inputs; blenderVersion: string }) {
  return blenderScriptSpec({ assetId: `railway.${piece}`, inputs, blenderVersion, arguments: { schemaVersion: 1, piece, level }, output: "railway.glb" });
}

type Built = KitPart & { piece: RailwayPiece; variant: (typeof RAILWAY_VARIANTS)[number] };

/** Run `work` over `items`, `width` at a time, keeping their order. */
async function pool<T, R>(items: readonly T[], width: number, work: (item: T) => Promise<R>): Promise<R[]> {
  const results = new Array<R>(items.length);
  let next = 0;
  await Promise.all(Array.from({ length: width }, async () => {
    for (let index = next++; index < items.length; index = next++) results[index] = await work(items[index]!);
  }));
  return results;
}

export async function buildRailwayKit({ outDir, log = () => {}, pieces = RAILWAY_PIECE_NAMES }: { outDir: string; log?: (line: string) => void; pieces?: readonly RailwayPiece[] }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  const [script, atlas, common] = await Promise.all(["railway_kit.py", "railway_atlas.py", "kit_common.py"].map((name) => readKitRecipe(RECIPES, name)));
  const blenderVersion = script!.blenderVersion;
  const files = { "railway_kit.py": script!.bytes, "railway_atlas.py": atlas!.bytes, "kit_common.py": common!.bytes };
  const sources: Inputs = {
    script: { path: "railway_kit.py", sha256: script!.sha256 }, atlas: { path: "railway_atlas.py", sha256: atlas!.sha256 }, common: { path: "kit_common.py", sha256: common!.sha256 },
  };

  log("paint the atlas");
  const card = await buildKitPart(root, { workspace: path.join(root, "pieces", "atlas"), files, spec: createRailwaySpec({ piece: "atlas", level: 0, inputs: sources, blenderVersion }) });
  const pages: Record<string, Uint8Array> = {};
  for (const texture of card.document.getRoot().listTextures()) pages[texture.getName().replace(/^railway-/, "")] = texture.getImage()!;
  if (!pages.colour || !pages.packed) throw new Error(`the atlas run gave the pages ${Object.keys(pages).join(", ")}`);
  const inputs: Inputs = { ...sources, colour: { path: "colour.png", sha256: sha256Bytes(pages.colour) }, packed: { path: "packed.png", sha256: sha256Bytes(pages.packed) } };

  const runs = pieces.flatMap((piece) => RAILWAY_VARIANTS.map((variant, level) => ({ piece, variant, level })));
  const all: Built[] = await pool(runs, 3, async ({ piece, variant, level }) => {
    log(`generate ${piece} ${variant}`);
    return { piece, variant, ...await buildKitPart(root, {
      workspace: path.join(root, "pieces", `${piece}.${variant}`), files: { ...files, "colour.png": pages.colour!, "packed.png": pages.packed! },
      spec: createRailwaySpec({ piece, level, inputs, blenderVersion }),
    }) };
  });

  // A level exists only if it has at most half the triangles of the one before (asset-tooling, docs/kit-standard.md).
  const built: Built[] = [];
  for (const piece of pieces) {
    let last = Infinity;
    for (const part of all.filter((each) => each.piece === piece)) {
      const count = triangles(part.document);
      if (part.variant !== "default" && count > last / 2) continue;
      const ceiling = RAILWAY_PIECES[piece].ceiling[RAILWAY_VARIANTS.indexOf(part.variant)]!;
      if (count > ceiling) throw new Error(`${piece} ${part.variant} has ${count} triangles, more than its ${ceiling}`);
      for (const texture of part.document.getRoot().listTextures()) {
        const page = pages[texture.getName().replace(/^railway-/, "")];
        if (!page || sha256Bytes(texture.getImage()!) !== sha256Bytes(page)) throw new Error(`${piece} ${part.variant}: '${texture.getName()}' is not the shared atlas`);
      }
      built.push(part);
      last = count;
    }
  }

  log("measure the descriptor");
  const tan = Math.tan((LOD_REFERENCE_FOV_Y / 2) * Math.PI / 180);
  const assets = pieces.map((piece) => {
    const levels = built.filter((part) => part.piece === piece);
    const { document, observations } = levels[0]!;
    const bounds = documentBounds(document);
    const radius = round(Math.hypot(...[0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!)) / 2);
    const distances = scaledLodDistances(RAILWAY_LOD_DISTANCES, bounds);
    const entry: Record<string, unknown> = {
      key: railwayKey(piece), role: piece.split(".")[0], origin: RAILWAY_PIECES[piece].origin, triangles: triangles(document), bounds,
      footprint: { width: round(bounds.max[0] - bounds.min[0]), depth: round(bounds.max[2] - bounds.min[2]), height: round(bounds.max[1]) },
      // Railhead's simulation knows tracks and sites, not shapes: one box says all a placement needs.
      collisionProxies: [{ name: piece, tag: "solid", center: round3([0, 1, 2].map((k) => (bounds.min[k]! + bounds.max[k]!) / 2)), size: round3([0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!)) }],
      lods: {
        boundingSphere: { center: round3([0, 1, 2].map((k) => (bounds.min[k]! + bounds.max[k]!) / 2)), radius },
        levels: levels.map((level, index) => {
          const distance = index < levels.length - 1 ? distances[index] : undefined;
          return { variant: level.variant, triangles: triangles(level.document), minScreenSize: distance ? round(Number((radius / (distance * tan)).toFixed(4))) : 0, referenceMaxDistance: distance ?? null };
        }),
      },
    };
    for (const extra of EXTRAS) if (observations[extra] !== undefined) entry[extra] = observations[extra];
    return entry;
  });
  const descriptor = {
    schema: RAILWAY_DESCRIPTOR_SCHEMA, units: "metre", up: "+Y", handedness: "right", material: RAILWAY_MATERIAL,
    facing: "+X is a vehicle's front, the way along the track and an industry's front; +Z is the front of a station and a town's house",
    origin: "rails: on the rails' top, mid length. bed: on the track's bed, the rails railTop above it. ground: on the ground, foundations reach 1 m below. foot: the foot of a course. pivot: where a signal's arm turns, its post's arm. top: the top of a cutting's wall at its face.",
    measures: RAILWAY_MEASURES,
    placement: "Couple vehicles buffer to buffer by measures.lengths. Bend track.straight along a line, one per ten metres. A platform's middle lies trackMiddle beside its track, which runs on its +Z side; platform-end meets a unit at x = 0. Arches and girders span one support to the next, truss bays repeat, piers repeat upwards from the ground to seat metres below the bed, an abutment looks away from the bridge. The wide arch, pier and abutment carry two tracks spacing apart, their middle between them. A signal stands beside the track on the left of the trains it is for, which run towards +X; its arm-danger or arm-clear stands at the post's arm. A diamond lies where two lines cross on the level. A footbridge stands in the middle between two tracks. A tunnel's portal looks out of the hill along +X, its face at x = 0; the ground behind it rises from its top. A lining stands in each of its bores. A cutting's wall has its back to +Z, its face 4.7 m from the track's middle. A shaft's tower stands on the land over a long bore.",
    lodSelection: {
      metric: "projected-bounding-sphere-height-fraction", referenceFovYDegrees: LOD_REFERENCE_FOV_Y,
      rule: "Use the first level whose minScreenSize is at most the asset's projected bounding-sphere diameter divided by the viewport height (radius / (distance * tan(fovY / 2)), scaled by the instance scale). referenceMaxDistance is the distance in metres at which that level ends for an unscaled instance at referenceFovYDegrees.",
    },
    assets,
  };
  const descriptorAsset = (await storeAssetObject(root, { bytes: Buffer.from(`${canonicalJson(descriptor)}\n`), kind: RAILWAY_DESCRIPTOR_ATTACHMENT, mediaType: "application/json" })).asset;

  log("encode the atlas as KTX2 (ktx create)");
  const io = new NodeIO();
  const plain: AssetRef[] = [];
  for (const part of built) plain.push((await storeAssetObject(root, { bytes: await io.writeBinary(part.document), kind: "scene", mediaType: "model/gltf-binary" })).asset);
  const delivered = await ktx2Assets(root, RAILWAY_KIT, plain);
  const selections = built.map((part, index) => ({ key: railwayKey(part.piece), variant: part.variant, ...(index === 0 ? { attachments: [{ name: RAILWAY_DESCRIPTOR_ATTACHMENT }] } : {}) }));
  const packed = await exportKitBundle(root, {
    tarName: RAILWAY_TAR_NAME, log,
    invocation: { parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: selections }, inputs: { assets: delivered, attachments: [descriptorAsset] } },
  });
  return {
    ...packed, descriptor,
    documents: Object.fromEntries(built.map((part) => [`${part.piece}/${part.variant}`, part.document])) as Record<string, Document>,
    lineage: {
      recipe: { script: "kits/recipes/railway_kit.py", sha256: script!.sha256, atlas: { script: "kits/recipes/railway_atlas.py", sha256: atlas!.sha256 }, common: { script: "asset-tooling/adapters/blender/kit_common.py", sha256: common!.sha256 }, blenderVersion },
      release: RAILWAY_KIT, descriptor: descriptorAsset,
    },
  };
}

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: "railway", budget: RAILWAY_BUDGET, build: buildRailwayKit });
