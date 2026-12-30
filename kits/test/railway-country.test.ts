// The country round Railhead's railways (kits/railway-country.md): a wood keeps its shape at every level, a hedge has its length, the
// ground and the crops have their pictures, and a page can take it all. The build skips unless ASSET_TOOLING_BLENDER names a Blender.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE, verifyAssetBundle } from "asset-tooling/asset-bundle.ts";
import { documentBounds, triangles } from "asset-tooling/kit-bundle.ts";
import { COUNTRY_GROUND, COUNTRY_HEDGES, COUNTRY_PLANTS, COUNTRY_BUDGET, HEDGE_METRES, buildRailwayCountry, countryKey } from "../railway-country.ts";
import { kitBudget, kitBudgetViolations, kitCost } from "asset-tooling/game-kit.ts";

test("the country is built from the released kits and one recipe", {
  skip: process.env.ASSET_TOOLING_BLENDER ? false : "set ASSET_TOOLING_BLENDER to a Blender (snap Blender: TMPDIR under $HOME)", timeout: 900_000,
}, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "railway-country-"));
  try {
    const built = await buildRailwayCountry({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    await verifyAssetBundle(built.bundleDir, built.exportRef, { profile: GLTF_RESOURCES_BUNDLE_PROFILE });
    assert.deepEqual(kitBudgetViolations(await kitCost(built.bundleDir), kitBudget(COUNTRY_BUDGET)), []);

    const level = (piece: string, index: number) => built.documents[`${countryKey(piece)}/${index === 0 ? "default" : `lod${index}`}`];
    const size = (piece: string, index: number) => { const { min, max } = documentBounds(level(piece, index)!); return [0, 1, 2].map((axis) => max[axis]! - min[axis]!); };
    for (const piece of [...Object.keys(COUNTRY_PLANTS), ...Object.keys(COUNTRY_HEDGES)]) {
      const whole = Math.hypot(...size(piece, 0));
      for (let i = 1; level(piece, i); i += 1) {
        assert.ok(triangles(level(piece, i)!) <= triangles(level(piece, i - 1)!) * 0.5, `${piece} lod${i} is hardly coarser`);
        const share = Math.hypot(...size(piece, i)) / whole;
        assert.ok(share > 0.75 && share < 1.1, `${piece} lod${i} is ${share.toFixed(2)} of its size`);
      }
    }
    // Hedges are laid end on end: their twigs reach a little into the next.
    for (const hedge of Object.keys(COUNTRY_HEDGES)) {
      const long = size(hedge, 0)[0]!;
      assert.ok(long > HEDGE_METRES && long < HEDGE_METRES + 2.5, `${hedge} is ${long} m long`);
    }
    for (const layer of Object.keys(COUNTRY_GROUND)) assert.equal(level(`ground.${layer}`, 0)!.getRoot().listTextures().length, 2, `${layer} has a colour and a normal map`);
    for (const crop of ["ripe", "green", "stubble", "plough", "roots"]) assert.equal(level(`crop.${crop}`, 0)!.getRoot().listTextures().length, 1);
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
});
