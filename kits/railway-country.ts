// Build the country round Railhead's railways (kits/railway-country.md), the rolling release `railway-country`: woods, hedges, reeds,
// the ground's layers, crops and what stands on a farm, for a camera that is never nearer than 70 m.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/railway-country.ts [--textures half]
// Trees, bushes, reeds and ground come from the live Greyhaven releases, thinned to what is seen from there; ricks, gates, fences and
// the crops are one external.blender.script@1 run (kits/recipes/railway_country.py) with the railway kit's own tools.
import path from "node:path";
import { mkdir } from "node:fs/promises";
import { KHRTextureBasisu, Logger, NodeIO, cloneDocument, joinPrimitives, prune, type Document } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { resolveAssetObject, storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec, type BlenderSpecInput } from "asset-tooling/blender-script-spec.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { canonicalJson } from "asset-tooling/canonical.ts";
import { buildKitPart, documentBounds, exportKitBundle, ktx2Assets, round, round3, triangles } from "asset-tooling/kit-bundle.ts";
import type { AssetRef } from "asset-tooling/operations.ts";
import { openKit, sceneOf, type KitSource, type OpenKit } from "asset-tooling/released-scenes.ts";
import { thinTree } from "asset-tooling/thinned-tree.ts";

/** One rolling release, never numbered. */
export const COUNTRY_KIT = "railway-country";
/** What the kit may cost: materials, megabytes of textures on the graphics card and of download, and what one entry may. */
export const COUNTRY_BUDGET = { materials: 24, textureMemoryMB: 6, downloadMB: 4, maxTriangles: 1700, maxDrawCalls: 2 };
const RECIPES = path.join(import.meta.dirname, "recipes");
export const COUNTRY_TAR_NAME = "railway-country.kit.tar";
export const COUNTRY_DESCRIPTOR = "railway-country-descriptor";
export const countryKey = (piece: string) => `${COUNTRY_KIT}.${piece}`;

const SOURCES = {
  trees: { release: "greyhaven-trees", tar: "greyhaven-trees.kit.tar", prefix: "greyhaven-trees.kit." },
  pines: { release: "greyhaven-pines", tar: "greyhaven-pines.kit.tar", prefix: "greyhaven-pines.kit." },
  bushes: { release: "woodland-bushes", tar: "woodland-bushes.kit.tar", prefix: "woodland-bushes.kit." },
  marsh: { release: "greyhaven-marsh-plants", tar: "greyhaven-marsh-plants.kit.tar", prefix: "greyhaven-marsh-plants.kit." },
  ground: { release: "greyhaven-terrain", tar: "greyhaven.terrain.tar", prefix: "greyhaven.terrain." },
} as const satisfies Record<string, KitSource>;
type From = keyof typeof SOURCES;

/** The share of a plant's cards and of its wood's triangles that stay at each level. */
type Levels = readonly (readonly [cards: number, wood: number])[];
type Plant = { from: From; piece: string; variant: string; edge: number; levels: Levels };
const LEAFY: Levels = [[0.85, 0.08], [0.36, 0.02], [0.12, 0], [0.045, 0], [0.018, 0]], NEEDLES: Levels = [[0.8, 0.16], [0.32, 0.02], [0.11, 0], [0.04, 0], [0.018, 0]];
const BUSH: Levels = [[0.6, 0.1], [0.22, 0], [0.085, 0], [0.028, 0]];
const plant = (from: From, piece: string, levels: Levels, edge = 256, variant = "lod1"): Plant => ({ from, piece, variant, edge, levels });
/** Every plant, by its key here. A railway's camera is 70 m away at the nearest, where a leaf is less than a pixel. */
export const COUNTRY_PLANTS: Readonly<Record<string, Plant>> = {
  "tree.oak-1": plant("trees", "oak", LEAFY), "tree.oak-2": plant("trees", "oak-3", LEAFY), "tree.beech": plant("trees", "beech-2", LEAFY),
  "tree.birch": plant("trees", "birch-2", LEAFY), "tree.alder": plant("trees", "alder", LEAFY), "tree.young": plant("trees", "oak-young-2", LEAFY),
  "tree.spruce-1": plant("pines", "spruce", NEEDLES), "tree.spruce-2": plant("pines", "spruce-young-2", NEEDLES),
  "tree.fir": plant("pines", "spruce-3", NEEDLES),
  "bush.hazel": plant("bushes", "hazel-1", BUSH), "bush.hawthorn": plant("bushes", "hawthorn-2", BUSH), "bush.bramble": plant("bushes", "bramble-1", BUSH),
  "water.reeds": plant("marsh", "reeds-edge", [[0.5, 1], [0.2, 1]], 256),
};
/** How long a run of hedge is, along x, and what grows in it: the bush, where, how it is turned (quarters) and its size. */
export const HEDGE_METRES = 8;
type Hedge = readonly { bush: string; at: readonly [number, number]; turn: number; size: number }[];
export const COUNTRY_HEDGES: Readonly<Record<string, Hedge>> = {
  "hedge.1": [
    { bush: "bush.hawthorn", at: [-3.1, 0.1], turn: 0.2, size: 0.95 }, { bush: "bush.hazel", at: [-1.1, -0.15], turn: 1.6, size: 0.92 },
    { bush: "bush.hawthorn", at: [1.0, 0.1], turn: 2.3, size: 0.9 }, { bush: "bush.hawthorn", at: [3.0, -0.1], turn: 3.1, size: 1.0 },
  ],
  "hedge.2": [
    { bush: "bush.hazel", at: [-3.0, -0.1], turn: 1.1, size: 0.9 }, { bush: "bush.hawthorn", at: [-0.9, 0.12], turn: 0.7, size: 1.05 },
    { bush: "bush.bramble", at: [1.2, 0.0], turn: 2.0, size: 1.15 }, { bush: "bush.hawthorn", at: [3.1, 0.05], turn: 1.4, size: 0.92 },
  ],
};
/** The ground's layers, and the metres a game may let one repeat cover from this height. */
export const COUNTRY_GROUND = { grass: 24, forest: 15, sand: 13, gravel: 3.4, rock: 14 } as const;
const GROUND_EDGE = 512, GROUND_RELIEF = 128;
/** Until where a level is meant to be drawn, in metres at the reference field of view, for a plant 10 m high; a bush changes at half of that. */
const LEVEL_ENDS = [120, 260, 520, 1100] as const;
const LOD_REFERENCE_FOV_Y = 60;

const io = new NodeIO().registerExtensions([KHRTextureBasisu]);
const quiet = (document: Document) => document.setLogger(new Logger(Logger.Verbosity.WARN));

/** Few, large cards stand off a crown's edge: draws a coarse level in until it is no larger than `bounds`. */
function fitted(document: Document, bounds: { min: readonly number[]; max: readonly number[] }): Document {
  const own = documentBounds(document);
  // The foot stays where it is.
  const about = [0, 1, 2].map((k) => (k === 1 ? 0 : (own.min[k]! + own.max[k]!) / 2)), to = [0, 1, 2].map((k) => (k === 1 ? 0 : (bounds.min[k]! + bounds.max[k]!) / 2));
  const scale = [0, 1, 2].map((k) => Math.min(1, k === 1 ? bounds.max[1]! / own.max[1]! : (bounds.max[k]! - bounds.min[k]!) / (own.max[k]! - own.min[k]!)));
  for (const mesh of document.getRoot().listMeshes()) for (const primitive of mesh.listPrimitives()) {
    const position = primitive.getAttribute("POSITION")!;
    for (let i = 0; i < position.getCount(); i += 1) position.setElement(i, position.getElement(i, []).map((value, k) => { const moved = to[k]! + (value - about[k]!) * scale[k]!; return k === 1 ? Math.max(bounds.min[1]!, moved) : moved; }));
  }
  return document;
}

/** What is made for this kit, in one Blender run, its textures as KTX2. */
async function authored(root: string) {
  const names = { script: "railway_country.py", kit: "railway_kit.py", atlas: "railway_atlas.py", common: "kit_common.py" };
  const recipes = await Promise.all(Object.entries(names).map(async ([input, name]) => ({ input, name, ...await readKitRecipe(RECIPES, name) })));
  const { blenderVersion } = recipes[0]!;
  const inputs = Object.fromEntries(recipes.map(({ input, name, sha256 }) => [input, { path: name, sha256 }])) as { script: BlenderSpecInput } & Record<string, BlenderSpecInput>;
  const part = await buildKitPart(root, {
    workspace: path.join(root, "things"), files: Object.fromEntries(recipes.map(({ name, bytes }) => [name, bytes])),
    spec: blenderScriptSpec({ assetId: countryKey("things"), inputs, blenderVersion, arguments: { schemaVersion: 1 }, output: "railway-country.glb" }),
  });
  const { asset } = await storeAssetObject(root, { bytes: await new NodeIO().writeBinary(part.document), kind: "scene", mediaType: "model/gltf-binary" });
  const [delivered] = await ktx2Assets(root, COUNTRY_KIT, [asset]);
  const document = await io.readBinary(new Uint8Array(await resolveAssetObject(root, delivered!)));
  const { pieces, crops } = part.observations as { pieces: Record<string, object>; crops: Record<string, { metres: number }> };
  return { document, pieces: Object.keys(pieces), crops, recipe: Object.fromEntries(recipes.map(({ name, sha256 }) => [`kits/recipes/${name}`, sha256])), blenderVersion };
}

/** A run of hedge: bushes of the kit side by side, one mesh with one part for each material. */
async function hedge(parts: Hedge, bushes: ReadonlyMap<string, Document>): Promise<Document> {
  const document = quiet(cloneDocument(bushes.get("bush.hawthorn")!)), root = document.getRoot(), scene = root.listScenes()[0]!;
  const material = (cut: boolean) => root.listMaterials().find((candidate) => (candidate.getAlphaMode() === "MASK") === cut);
  for (const node of root.listNodes()) node.dispose();
  const mesh = document.createMesh("hedge"), buffer = root.listBuffers()[0]!;
  const groups = new Map<boolean, ReturnType<Document["createPrimitive"]>[]>();
  for (const { bush, at, turn, size } of parts) {
    const source = bushes.get(bush)!, sin = Math.sin(turn) * size, cos = Math.cos(turn) * size;
    for (const node of source.getRoot().listNodes()) for (const primitive of node.getMesh()?.listPrimitives() ?? []) {
      const cut = primitive.getMaterial()!.getAlphaMode() === "MASK", own = material(cut);
      if (!own) continue;
      const placed = document.createPrimitive().setMaterial(own);
      for (const semantic of ["POSITION", "NORMAL", "TEXCOORD_0", "COLOR_0"]) {
        const from = primitive.getAttribute(semantic);
        if (!from) continue;
        const to = document.createAccessor().setType(from.getType()).setNormalized(from.getNormalized()).setArray(from.getArray()!.slice()).setBuffer(buffer);
        if (semantic === "POSITION" || semantic === "NORMAL") {
          const scale = semantic === "NORMAL" ? 1 / size : 1;
          for (let i = 0; i < to.getCount(); i += 1) {
            const [x, y, z] = to.getElement(i, []) as [number, number, number];
            const moved = [(x * cos + z * sin) * scale, y * size * scale, (z * cos - x * sin) * scale];
            to.setElement(i, semantic === "POSITION" ? [moved[0]! + at[0], moved[1]!, moved[2]! + at[1]] : moved);
          }
        }
        placed.setAttribute(semantic, to);
      }
      placed.setIndices(document.createAccessor().setType("SCALAR").setArray(primitive.getIndices()!.getArray()!.slice()).setBuffer(buffer));
      groups.set(cut, [...(groups.get(cut) ?? []), placed]);
    }
  }
  for (const primitives of groups.values()) mesh.addPrimitive(primitives.length > 1 ? joinPrimitives(primitives) : primitives[0]!);
  scene.addChild(document.createNode("hedge").setMesh(mesh));
  await document.transform(prune());
  return document;
}

export async function buildRailwayCountry({ outDir, log = () => {} }: { outDir: string; log?: (line: string) => void }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  log("fetch the released kits");
  const kits = Object.fromEntries(await Promise.all(Object.entries(SOURCES).map(async ([name, source]) => [name, await openKit(source)]))) as Record<From, OpenKit>;
  const built: { key: string; variant: string; asset: AssetRef; document: Document }[] = [], assets: Record<string, unknown>[] = [];
  const tan = Math.tan((LOD_REFERENCE_FOV_Y / 2) * Math.PI / 180);
  const add = async (piece: string, documents: readonly Document[], said: Record<string, unknown> = {}) => {
    const bounds = documentBounds(documents[0]!), size = [0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!), radius = round(Math.hypot(...size) / 2);
    const ends = LEVEL_ENDS.map((end) => Math.round(end * Math.min(1, Math.max(0.5, Math.max(...size) / 10))));
    for (const [level, document] of documents.entries()) {
      const { asset } = await storeAssetObject(root, { bytes: await io.writeBinary(document), kind: "scene", mediaType: "model/gltf-binary" });
      built.push({ key: countryKey(piece), variant: level === 0 ? "default" : `lod${level}`, asset, document });
    }
    assets.push({
      key: countryKey(piece), role: piece.split(".")[0], bounds, collision: "none", ...said,
      lods: {
        boundingSphere: { center: round3([0, 1, 2].map((k) => (bounds.min[k]! + bounds.max[k]!) / 2)), radius },
        levels: documents.map((document, level) => {
          const end = level < documents.length - 1 ? ends[level]! : undefined;
          return { variant: level === 0 ? "default" : `lod${level}`, triangles: triangles(document), minScreenSize: end ? round(Number((radius / (end * tan)).toFixed(4))) : 0, referenceMaxDistance: end ?? null };
        }),
      },
    });
  };

  const thinned = new Map<string, Document[]>();
  for (const [piece, { from, piece: name, variant, edge, levels }] of Object.entries(COUNTRY_PLANTS)) {
    log(`thin ${piece} (${kits[from].source.release} ${name})`);
    const documents = await Promise.all(levels.map(async ([cards, wood]) => {
      const document = await sceneOf(kits[from], name, variant, { edge, maps: "colour" });
      await thinTree(document, { cards, wood });
      return document;
    }));
    const bounds = documentBounds(documents[0]!);
    for (const document of documents.slice(1)) fitted(document, bounds);
    thinned.set(piece, documents);
    const crown = kits[from].described.get(`${kits[from].source.prefix}${name}`)?.crown;
    await add(piece, documents, crown ? { crown } : {});
  }
  for (const [piece, parts] of Object.entries(COUNTRY_HEDGES)) {
    log(`plant ${piece}`);
    const documents = await Promise.all(BUSH.map((_, level) => hedge(parts, new Map([...thinned].map(([name, levels]) => [name, levels[level]!])))));
    await add(piece, documents, { metres: HEDGE_METRES });
  }
  for (const [layer, metres] of Object.entries(COUNTRY_GROUND)) {
    log(`take the ground's ${layer}`);
    await add(`ground.${layer}`, [await sceneOf(kits.ground, layer, "default", { edge: GROUND_EDGE, maps: "relief", relief: GROUND_RELIEF })], { metresPerTile: metres });
  }

  log("make the crops and what stands on a farm");
  const farm = await authored(root);
  for (const [piece, said] of [...farm.pieces.map((name) => [name, {}] as const), ...Object.entries(farm.crops).map(([name, { metres }]) => [`crop.${name}`, { metresPerTile: metres }] as const)]) {
    const document = quiet(cloneDocument(farm.document));
    for (const node of document.getRoot().listNodes()) if (node.getName() !== piece) node.dispose();
    await document.transform(prune());
    await add(piece.startsWith("crop.") ? piece : `farm.${piece}`, [document], said);
  }

  const descriptor = {
    schema: `${COUNTRY_DESCRIPTOR}-v1`, units: "metre", up: "+Y", handedness: "right", origin: "on the ground in the middle; a hedge, a gate and rails run along x",
    placement: "Lay hedges and rails end on end, 8 m each. A ground layer and a crop repeat every metresPerTile; a crop's rows run along its u.",
    lodSelection: {
      metric: "projected-bounding-sphere-height-fraction", referenceFovYDegrees: LOD_REFERENCE_FOV_Y,
      rule: "Use the first level whose minScreenSize is at most the asset's projected bounding-sphere diameter divided by the viewport height (radius / (distance * tan(fovY / 2)), scaled by the instance scale). referenceMaxDistance is the distance in metres at which that level ends for an unscaled instance at referenceFovYDegrees.",
    },
    assets,
  };
  const descriptorAsset = (await storeAssetObject(root, { bytes: Buffer.from(`${canonicalJson(descriptor as never)}\n`), kind: COUNTRY_DESCRIPTOR, mediaType: "application/json" })).asset;
  const packed = await exportKitBundle(root, {
    tarName: COUNTRY_TAR_NAME, log,
    invocation: {
      parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: built.map(({ key, variant }, index) => ({ key, variant, ...(index === 0 ? { attachments: [{ name: COUNTRY_DESCRIPTOR }] } : {}) })) },
      inputs: { assets: built.map(({ asset }) => asset), attachments: [descriptorAsset] },
    },
  });
  return {
    ...packed, descriptor: descriptor as Record<string, any>, documents: Object.fromEntries(built.map(({ key, variant, document }) => [`${key}/${variant}`, document])) as Record<string, Document>,
    lineage: {
      release: COUNTRY_KIT, descriptor: descriptorAsset, recipe: farm.recipe, blenderVersion: farm.blenderVersion,
      releases: Object.fromEntries(Object.values(kits).map(({ source, sha256 }) => [source.release, sha256])),
      provenance: "trees, bushes and reeds: the Greyhaven releases (original, bark and twigs after Quaternius and Poly Haven, CC0); ground: Poly Haven scans (CC0); crops and farm: original",
    },
  };
}

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: "railway-country", budget: COUNTRY_BUDGET, build: buildRailwayCountry });
