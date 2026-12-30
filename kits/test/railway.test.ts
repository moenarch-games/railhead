// Railhead's railway kit (kits/railway.md): the recipe builds a verified gltf-resources-v1 bundle of every piece on one
// atlas, whose levels at least halve and whose parts join where the descriptor says.
// The build skips unless ASSET_TOOLING_BLENDER names a Blender.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE, readAssetBundleAttachment, verifyAssetBundle } from "asset-tooling/asset-bundle.ts";
import { RAILWAY_DESCRIPTOR_ATTACHMENT, RAILWAY_MATERIAL, RAILWAY_MEASURES, RAILWAY_PIECE_NAMES, RAILWAY_PIECES, RAILWAY_BUDGET, buildRailwayKit, createRailwaySpec, railwayKey } from "../railway.ts";
import { kitBudget, kitBudgetViolations, kitCost } from "asset-tooling/game-kit.ts";

test("a railway spec runs the packaged recipe for exactly one piece and level", () => {
  const input = (name: string) => ({ path: `${name}.py`, sha256: "a".repeat(64) });
  const spec = createRailwaySpec({ piece: "engine", level: 1, inputs: { script: input("railway_kit") }, blenderVersion: "5.2.2" });
  assert.deepEqual(spec.parameters, { blenderVersion: "5.2.2", arguments: { schemaVersion: 1, piece: "engine", level: 1 } });
  assert.equal(spec.assetId, "railway.engine");
});

test("the recipe builds a verified kit on one atlas whose parts join", {
  skip: process.env.ASSET_TOOLING_BLENDER ? false : "set ASSET_TOOLING_BLENDER to a Blender (snap Blender: TMPDIR under $HOME)", timeout: 2_400_000,
}, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "railway-kit-"));
  try {
    const built = await buildRailwayKit({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    const { manifest } = await verifyAssetBundle(built.bundleDir, built.exportRef, { profile: GLTF_RESOURCES_BUNDLE_PROFILE });
    assert.deepEqual([...new Set(manifest.assets.map((entry) => entry.key))].sort(), RAILWAY_PIECE_NAMES.map(railwayKey).sort());

    // One opaque material on two pages, inside the cost limit.
    const resources = await readdir(path.join(built.bundleDir, "resources"));
    assert.equal(resources.filter((name) => name.endsWith(".ktx2")).length, 2);
    const cost = await kitCost(built.bundleDir);
    assert.deepEqual(cost.materials, [RAILWAY_MATERIAL]);
    assert.equal(cost.maxima.drawCalls, 1);
    assert.deepEqual(kitBudgetViolations(cost, kitBudget(RAILWAY_BUDGET)), []);
    for (const [piece, document] of Object.entries(built.documents)) {
      for (const mesh of document.getRoot().listMeshes()) for (const primitive of mesh.listPrimitives()) {
        const colour = primitive.getAttribute("COLOR_0");
        assert.ok(colour, `${piece} carries its occlusion in COLOR_0`);
        const uv = primitive.getAttribute("TEXCOORD_0")!;
        assert.ok(uv.getMinNormalized([]).every((value) => value >= 0) && uv.getMaxNormalized([]).every((value) => value <= 1), `${piece} stays on the atlas`);
      }
    }

    const descriptor = JSON.parse((await readAssetBundleAttachment(built.bundleDir, manifest, railwayKey(RAILWAY_PIECE_NAMES[0]!), "default", RAILWAY_DESCRIPTOR_ATTACHMENT)).toString("utf8"));
    const byKey = Object.fromEntries(descriptor.assets.map((asset: any) => [asset.key, asset]));
    const near = (actual: number, wanted: number, within: number, what: string) => assert.ok(Math.abs(actual - wanted) <= within, `${what}: ${actual}, not ${wanted}`);
    for (const piece of RAILWAY_PIECE_NAMES) {
      const asset = byKey[railwayKey(piece)];
      const levels = asset.lods.levels;
      for (let index = 1; index < levels.length; index += 1) assert.ok(levels[index].triangles * 2 <= levels[index - 1].triangles, `${piece}: ${levels[index].variant} at least halves`);
      assert.equal(levels.at(-1).minScreenSize, 0);
      // What a map draws by the hundred gets down to its last ceiling.
      if (/^(tree|town|wagon|engine|site)/.test(piece)) assert.ok(levels.at(-1).triangles <= RAILWAY_PIECES[piece].ceiling[2], `${piece}: ${levels.at(-1).triangles} triangles far away`);
      if (piece.startsWith("site.")) for (const corner of [asset.bounds.min, asset.bounds.max]) assert.ok(Math.abs(corner[0]) <= 36 && Math.abs(corner[2]) <= 36, `${piece} stays in its yard`);
      // Buildings reach into uneven ground.
      if (/^(town|site)/.test(piece)) assert.ok(asset.bounds.min[1] <= -0.5, `${piece} has a foundation`);
    }
    const size = (piece: string, axis: number) => byKey[piece].bounds.max[axis] - byKey[piece].bounds.min[axis];
    const { lengths, bridge, platform, railTop } = RAILWAY_MEASURES;
    near(size("railway.engine", 0), lengths.engine, 1.2, "the engine's length");
    near(size("railway.tender", 0), lengths.tender, 1.2, "the tender's length");
    for (const wagon of ["coach", "timber", "ore", "coal", "van"]) near(size(`railway.wagon.${wagon}`, 0), lengths.wagon, 0.3, `the ${wagon}'s length`);
    near(size("railway.track.straight", 0), RAILWAY_MEASURES.track, 1e-3, "a unit of track");
    near(byKey["railway.track.straight"].bounds.max[1], railTop, 1e-3, "the rails' top");
    near(size("railway.station.platform", 0), platform.unit, 1e-3, "a unit of platform");
    // A repeated bridge part may overlap its neighbour a little, and leaves no gap.
    for (const [piece, unit] of [["arch", bridge.arch], ["girder", bridge.girder], ["truss", bridge.truss], ["over", bridge.over], ["arch-wide", bridge.arch]] as const) {
      assert.ok(size(`railway.bridge.${piece}`, 0) >= unit - 1e-3, `${piece} spans its unit`);
      near(size(`railway.bridge.${piece}`, 0), unit, 0.6, `a unit of ${piece}`);
    }
    for (const pier of ["pier", "pier-wide"]) near(size(`railway.bridge.${pier}`, 1), bridge.pier, 1e-3, `a course of a ${pier}`);
    // What carries two tracks is wider by the space between them.
    for (const part of ["arch", "pier", "abutment"]) near(size(`railway.bridge.${part}-wide`, 2) - size(`railway.bridge.${part}`, 2), RAILWAY_MEASURES.spacing, 1e-2, `the ${part} under two tracks`);
    // An engine passes below a span over its track, with the beds ten metres apart.
    const engine = byKey["railway.engine"].bounds.max[1] + railTop;
    assert.ok(engine < 10 + byKey["railway.bridge.over"].bounds.min[1], "an engine fits below a span");
    // A diamond's floor lies below the rails that run through it.
    assert.ok(byKey["railway.track.diamond"].bounds.max[1] <= 1.75 && size("railway.track.diamond", 0) > 10, "a diamond fills the crossing");
    for (const kind of ["block", "junction"]) {
      const { arm, bounds } = byKey[`railway.signal.${kind}`];
      assert.ok(arm[1] > 6 && arm[1] < bounds.max[1], `the ${kind} signal's arm hangs on its post`);
    }
    // Lowered, the arm reaches down; level, it reaches away from the track. Neither reaches over the track beside it.
    assert.ok(byKey["railway.signal.arm-clear"].bounds.min[1] < byKey["railway.signal.arm-danger"].bounds.min[1] - 1.5, "a clear arm is lowered");
    for (const arm of ["arm-danger", "arm-clear"]) assert.ok(byKey[`railway.signal.${arm}`].bounds.max[2] < 1.5, `${arm} stays clear of trains`);
    // An engine fits through a tunnel's bore, and two bores lie under one wall as far apart as two tracks.
    const { tunnel } = RAILWAY_MEASURES;
    for (const stone of ["stone", "brick"]) {
      const [portal, wide, wall] = [`railway.tunnel.portal-${stone}`, `railway.tunnel.portal-wide-${stone}`, `railway.tunnel.wall-${stone}`];
      near(size(wide!, 2) - size(portal!, 2), RAILWAY_MEASURES.spacing, 1e-2, `the ${stone} portal of two bores`);
      assert.deepEqual(byKey[wide!].bores, [-RAILWAY_MEASURES.spacing / 2, RAILWAY_MEASURES.spacing / 2]);
      assert.ok(byKey[portal!].bounds.max[1] > tunnel.top, `the ${stone} portal's parapet holds the ground back`);
      near(size(wall!, 0), tunnel.wall, 1e-2, `a unit of ${stone} wall`);
      near(byKey[wall!].bounds.min[1], -tunnel.wallHigh, 1e-2, `the foot of the ${stone} wall`);
    }
    const lining = byKey["railway.tunnel.lining"].bounds;
    assert.ok(engine < lining.max[1] && size("railway.engine", 2) < lining.max[2] - lining.min[2], "an engine fits through the bore");
    assert.ok(byKey["railway.tunnel.shaft"].smoke[1] >= byKey["railway.tunnel.shaft"].bounds.max[1] - 0.2, "a shaft smokes at its top");
    // Between a double track's platforms the footbridge reaches both.
    assert.ok(size("railway.station.footbridge", 2) >= RAILWAY_MEASURES.spacing + 2 * platform.trackMiddle, "the footbridge reaches both platforms");
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
});
