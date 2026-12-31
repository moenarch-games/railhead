// Railhead's sounds (kits/railhead-sounds.md): that each recording is pinned, and a real build with FFmpeg.
import test from "node:test";
import { RAILHEAD_SOUNDS } from "../railhead-sounds.ts";
import { assertBundleBuild, assertRecipeCatalog, buildSkipReason } from "../../../asset-tooling/test/sound-bundle-checks.ts";

test("each cue has its own name, and each recording is pinned", () => assertRecipeCatalog(RAILHEAD_SOUNDS));

test("the build packs a verified, repeatable bundle", { skip: await buildSkipReason(RAILHEAD_SOUNDS), timeout: 300_000 }, async () => {
  await assertBundleBuild(RAILHEAD_SOUNDS);
});
