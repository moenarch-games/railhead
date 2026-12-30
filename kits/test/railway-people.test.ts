// The people of Railhead's railways (kits/railway-people.md): everybody on the joints their movements turn, dressed to the ground, with
// feet that stay where they stand. The build skips unless ASSET_TOOLING_BLENDER names a Blender.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE, verifyAssetBundle } from "asset-tooling/asset-bundle.ts";
import { triangles } from "asset-tooling/kit-bundle.ts";
import { PEOPLE_ANIMALS, PEOPLE_MOTIONS, PEOPLE_BUDGET, PEOPLE_SLIDE, buildRailwayPeople, peopleKey, type PeopleClip } from "../railway-people.ts";
import { kitBudget, kitBudgetViolations, kitCost } from "asset-tooling/game-kit.ts";

test("everybody is dressed in one run and moves with the released recordings", {
  skip: process.env.ASSET_TOOLING_BLENDER ? false : "set ASSET_TOOLING_BLENDER to a Blender (snap Blender: TMPDIR under $HOME)", timeout: 900_000,
}, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "railway-people-"));
  try {
    const built = await buildRailwayPeople({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    await verifyAssetBundle(built.bundleDir, built.exportRef, { profile: GLTF_RESOURCES_BUNDLE_PROFILE });
    assert.deepEqual(kitBudgetViolations(await kitCost(built.bundleDir), kitBudget(PEOPLE_BUDGET)), []);

    const document = (piece: string, variant = "default") => built.documents[`${peopleKey(piece)}/${variant}`]!;
    const motions = document("motion.people").getRoot(), joints = new Set(motions.listNodes().map((node) => node.getName()));
    assert.deepEqual(motions.listAnimations().map((animation) => animation.getName()).sort(), Object.keys(PEOPLE_MOTIONS).sort());
    const people = Object.keys(built.documents).filter((key) => key.startsWith(peopleKey("person.")) && key.endsWith("/default")).map((key) => key.slice(peopleKey("").length, -"/default".length));
    assert.ok(people.length >= 16);
    for (const who of people) {
      const [near, far] = ["default", "lod1"].map((variant) => document(who, variant)) as [ReturnType<typeof document>, ReturnType<typeof document>];
      assert.ok(triangles(far) <= triangles(near) * 0.6, `${who} lod1 is hardly coarser`);
      for (const skin of near.getRoot().listSkins()) for (const joint of skin.listJoints()) assert.ok(joints.has(joint.getName()), `${who} has a joint ${joint.getName()} nothing moves`);
      // The arms are as thick as they are deep.
      const position = near.getRoot().listMeshes()[0]!.listPrimitives()[0]!.getAttribute("POSITION")!;
      const elbow = Array.from({ length: position.getCount() }, (_, i) => position.getElement(i, []) as number[]).filter(([x, y]) => Math.abs(x! - 0.443) < 0.02 && y! > 1.3);
      const thick = [1, 2].map((axis) => Math.max(...elbow.map((p) => p[axis]!)) - Math.min(...elbow.map((p) => p[axis]!)));
      assert.ok(thick.every((metres) => metres > 0.07 && metres < 0.16), `${who} has an elbow ${thick.join(" by ")} m thick`);
    }
    for (const clip of built.descriptor.motions.clips as PeopleClip[]) if (clip.metresPerSecond > 0) assert.ok(clip.slide! <= PEOPLE_SLIDE, `${clip.name} slides`);
    for (const [animal, clips] of Object.entries(PEOPLE_ANIMALS)) {
      assert.deepEqual(document(`animal.${animal}`).getRoot().listAnimations().map((animation) => animation.getName()).sort(), [...clips].sort());
      assert.ok(built.descriptor.animals[animal].Walk.metresPerSecond > 0.8);
    }
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
});
