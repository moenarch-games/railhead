// The CC0 sound set for Railhead (kits/railhead-sounds.md), as a sound bundle recipe (asset-tooling's docs/sound-bundles.md): steam whistles,
// a track gang's hammers, coins and a station bell. Voice limits, cooldowns and jitter are those of the
// generated tones it replaces (Railhead's crates/railhead-client/src/sound.rs).
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { FILES, gameSounds, metalWood, own, rpgSfx, sfx } from "asset-tooling/sound-library.ts";
import { buildSoundBundle } from "asset-tooling/sound-bundle-build.ts";
import { kenneyImpact as impact, kenneyInterface as ui, oneShot as one, SOUND_RULES } from "asset-tooling/sound-bundle.ts";

export const RAILHEAD_SOUNDS = gameSounds({
  release: "railhead-sounds",
  recipeSource: "kits/railhead-sounds.ts", recipeRoot: path.join(import.meta.dirname, ".."),
  rules: SOUND_RULES,
  cues: [
    {
      kind: "train.depart", event: "a train left a station", sound: "steam whistle", ...own,
      maxVoices: 2, cooldownMs: 900, pitchJitter: 0.06, gainDb: -16, durationMs: [500, 1300], fades: { fadeInMs: 15, cutFadeOutMs: 350 },
      clips: [one("train.depart.1", FILES.steamWhistle), one("train.depart.2", FILES.steamWhistleShrill)],
    },
    {
      kind: "trade.paid", event: "a delivery was paid", sound: "a few coins", ...own,
      maxVoices: 2, cooldownMs: 250, gainDb: -1, durationMs: [100, 500],
      clips: [one("trade.paid.1", rpgSfx("item_coins_01")), one("trade.paid.2", rpgSfx("item_coins_02")), one("trade.paid.3", rpgSfx("item_coins_03"))],
    },
    {
      kind: "track.built", event: "track or a building was laid", sound: "hammer on a spike in ballast", ...own,
      maxVoices: 2, gainDb: -3, durationMs: [80, 450],
      clips: [
        { id: "track.built.1", layers: [{ source: metalWood("hammer_01"), gain: [2, 3] }, { source: impact("impactMining_000"), rate: 0.8, gain: [1, 2] }] },
        { id: "track.built.2", layers: [{ source: metalWood("hammer_02") }, { source: impact("impactMining_001"), rate: 0.8, gain: [1, 3] }] },
      ],
    },
    {
      kind: "ui.refused", event: "something can't be built there", sound: "short low denial", ...own,
      maxVoices: 1, cooldownMs: 200, gainDb: -5, durationMs: [40, 200],
      clips: [one("ui.refused.1", ui("error_008"))],
    },
    {
      kind: "news.bell", event: "news for the player", sound: "station bell, struck once", ...own,
      maxVoices: 1, cooldownMs: 500, gainDb: -3, durationMs: [300, 1300],
      clips: [one("news.bell.1", sfx("bell_01"))],
    },
  ],
});

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: RAILHEAD_SOUNDS.release, build: (options) => buildSoundBundle(RAILHEAD_SOUNDS, options) });
