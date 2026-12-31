# Railhead's sounds

Steam whistles, a track gang's hammers, coins and a station bell.

`kits/railhead-sounds.ts` builds them as a [sound bundle](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/sound-bundles.md) from recordings that are all CC0, into `assets/kits/railhead-sounds`:

```sh
bun kits/railhead-sounds.ts   # needs FFmpeg and an asset-tooling checkout beside this repository, with `bun install` and `git lfs pull` done there
bun test kits/test/railhead-sounds.test.ts
```

- **In the game.** The entry `railhead-sounds.sound-manifest` is what game-audio's `SoundManifest::from_json` reads; the addresses of its clips count from the kit's folder. The game still plays its generated tones: the kit has their voice limits, cooldowns, jitter and attenuation, so that its manifest can take their place. A cue's name needs a dot, so some differ from the game's.
- **Mix.** The gains put each cue's loudest 100 ms about 3 dB under the tone it is for, or at 0 dB where a clip is too quiet for that. They were set by measurement. **Nobody has listened to them in the game yet.**
- **Sources.** Packs and single files from OpenGameArt, previews from Freesound, and Kenney's packs. asset-tooling's `src/sound-library.ts` has their addresses and authors, and the kit's descriptor names them for every clip.

## Clips

| Clip | ms | Gain | Sounds like | Source |
| --- | --- | --- | --- | --- |
| `train.depart.1` | 1300 | -16 | steam whistle | Steam whistle (steam_whistle) |
| `train.depart.2` | 1300 | -16 | steam whistle | Steam whistle (steamwhistle) |
| `trade.paid.1` | 341 | -1 | a few coins | 80 CC0 RPG SFX — item_coins_01 |
| `trade.paid.2` | 500 | -1 | a few coins | 80 CC0 RPG SFX — item_coins_02 |
| `trade.paid.3` | 453 | -1 | a few coins | 80 CC0 RPG SFX — item_coins_03 |
| `track.built.1` | 450 | -3 | hammer on a spike in ballast | 100 CC0 metal and wood SFX — hammer_01 + Impact Sounds — impactMining_000 (at 0.8×) |
| `track.built.2` | 450 | -3 | hammer on a spike in ballast | 100 CC0 metal and wood SFX — hammer_02 + Impact Sounds — impactMining_001 (at 0.8×) |
| `ui.refused.1` | 139 | -5 | short low denial | Interface Sounds — error_008 |
| `news.bell.1` | 1174 | -3 | station bell, struck once | 100 CC0 SFX — bell_01 |
