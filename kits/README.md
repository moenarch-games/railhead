# The models

Everything Railhead draws from Blender is made here, and only Railhead uses it.

| Kit | What it is | Built by |
| --- | --- | --- |
| [`railway`](railway.md) | trains, track, signals, stations, bridges, tunnels, works, towns | `railway.ts` |
| [`railway-country`](railway-country.md) | woods, hedges, ground, crops and what stands on a farm | `railway-country.ts` |
| [`railway-people`](railway-people.md) | people, their movements, animals, carts and luggage | `railway-people.ts` |
| [`railhead-sounds`](railhead-sounds.md) | whistles, hammers, coins and a bell: recordings, not from Blender | `railhead-sounds.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`. `scripts/pack-kits.sh` packs those into `target/` for the game. Nobody needs Blender to build or play it.

## Changing a model

[asset-tooling](https://github.com/moritzbrantner/asset-tooling) is the tool: a checkout beside this repository, with `bun install` done, Blender (`mise run setup:blender` there) and KTX-Software's `ktx`.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/railway.ts
```

That builds in `target/kits/railway`, checks what the kit may cost, and writes `assets/kits/railway`. Commit the recipe and the models together. Files there are named by their contents, so a changed piece adds only itself. Do not commit pictures of the models.

`ASSET_TOOLING_BLENDER=<blender> bun test kits/test/<name>.test.ts` builds a kit and checks how its parts join. CI does not run it.

`railway-country` and `railway-people` take plants, ground, movements and animals from asset-tooling's published kits. `lineage.json` beside the models names the versions they were built from.

## Licence

The `railway` models are original and were published on 2026-12-30 under [CC BY-SA 4.0 with an extra permission for games](https://github.com/moenarch-games/kit-places#licence).
