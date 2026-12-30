# The country round a railway

Woods, hedges, reeds, ground, crops and what stands on a farm, for this game, whose trains, stations and works are the [railway kit](railway.md). 2.9 MB.


The camera is 70 m from the nearest thing and sees a map of 4 × 4 km with some 40,000 plants on it. So most of the kit is not new: it is the released Greyhaven kits, thinned to what is seen from there.

## What is in it

Keys are `railway-country.<piece>`. Metres, +Y up.

| Pieces | From |
| --- | --- |
| `tree.oak-1`, `-2`, `.beech`, `.birch`, `.alder`, `.young` | [Greyhaven trees](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/greyhaven-trees.md) |
| `tree.spruce-1`, `-2`, `.fir` | [Greyhaven pines](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/greyhaven-pines.md) |
| `bush.hazel`, `.hawthorn`, `.bramble` | [woodland bushes](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/woodland-bushes.md) |
| `hedge.1`, `.2` | 8 m of hedge along x, four of those bushes in one mesh |
| `water.reeds` | [marsh plants](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/greyhaven-marsh-plants.md) |
| `ground.grass`, `.forest`, `.sand`, `.gravel`, `.rock` | [Greyhaven terrain](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/greyhaven-terrain.md): a colour and a small normal map each, for a layered surface; `metresPerTile` says how far one repeat is stretched |
| `crop.ripe`, `.green`, `.stubble`, `.plough`, `.roots` | a square with the picture of 10 × 10 m of the crop, its rows along u |
| `farm.rick`, `.cocks`, `.stooks`, `.gate`, `.rails` | made for this kit on a 512 px atlas |

## Levels

A tree goes about 980, 370, 110, 44 and 16 triangles, a run of hedge 1,540, 550, 215 and 70. Every level is the source's `lod1` with fewer and larger leaf cards ([`src/thinned-tree.ts`](https://github.com/moritzbrantner/asset-tooling/blob/main/src/thinned-tree.ts), as in the [siege field](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/siege-field.md)), so a wood keeps its ragged outline and its colours from the nearest tree to the horizon. The third level and those after it have no wood of their own.

Plants keep their colour map only, 256 px long: from 70 m no bark has relief. [`src/released-scenes.ts`](https://github.com/moritzbrantner/asset-tooling/blob/main/src/released-scenes.ts) opens a live release and leaves out maps and mip levels; use it for another kit that is a farther view of a released one.

A game may leave reeds, gates and stooks undrawn from about a kilometre.

## Build

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/railway-country.ts
```

A few seconds. It fetches the live releases it takes from and names their checksums in `lineage.json`; a change to one of them reaches this kit when it is built again. It needs KTX-Software's `ktx`. The crops and the farm come from [`railway_country.py`](recipes/railway_country.py), which paints and builds with the railway kit's own tools ([`railway_kit.py`](recipes/railway_kit.py), [`railway_atlas.py`](recipes/railway_atlas.py)), so a rick's thatch is a cottage's.

## Where it departs from the standard

- **Materials.** The plants' are the source kits' own; every crop has one, since its picture repeats.
- **No impostors.** The last level is cheaper than one here: 16 triangles on a texture that is there already.
- **No collision.** Track goes where the player lays it, and the game fells what is in the way.

## Adding a piece

A line in `COUNTRY_PLANTS` for something released, in `COUNTRY_HEDGES` for another run of hedge, a function in `THINGS` or `CROPS` of the recipe for something new.
