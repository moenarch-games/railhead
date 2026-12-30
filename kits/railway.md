# Railway kit

Early steam railway for this game (asset-tooling#1362), built to the [kit standard](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kit-standard.md): an engine and tender, five wagons with their loads, track, signals, stations, bridge parts for one track and for two, tunnel mouths with the walls of their cuttings, five industries, a town and its church, and four trees. It has 57 pieces on one opaque material. The recipes are [`railway_kit.py`](recipes/railway_kit.py) (the pieces) and [`railway_atlas.py`](recipes/railway_atlas.py) (their atlas, painted with numpy). Nothing in it comes from a third party.

## Build

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/railway.ts
```

[`kits/railway.ts`](railway.ts) paints the atlas in one run, then builds every piece and level in a run of its own that takes the atlas pages as inputs. It needs KTX-Software's `ktx` CLI, but no network, GPU or LFS payloads.

## Style

The player looks at a whole valley from 70 m to 3,600 m, mostly 250–1,200 m, so shape and colour do the work:

- **Vehicles** tell their cargo by outline and colour: a red and cream coach, a low open wagon with stakes for timber, a rust-red ore wagon, a black coal wagon with raised ends, and a pale van with a round roof. The engine is green with a brass dome, red wheels and a tall chimney.
- **Industries** each own a silhouette: wheels over a timber headframe and red spoil (iron mine), two black headframes and a black tip (colliery), stone furnaces and stacks (ironworks), a long open shed among stacks of boards (sawmill), a clearing of stumps and logs (forest camp).
- **Signals** are semaphores with lamps. A block signal is a plain white post with a red arm, level for danger and lowered for clear; a junction signal is taller and carries a white diamond below the arm. The arm and the lamp tell the state up to about 300 m; from farther away a game has to mark it.
- **Towns** mix six houses that differ in height, plan, wall and roof.

Pieces are modelled directly and not baked [high to low](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/high-to-low.md). At the closest camera a pixel covers more than 4 cm of the ground, so relief a bake would carry (1–2 cm) can't be seen. Relief that can be seen, such as sleepers, straps, stakes and copings, is modelled. The occlusion of each piece against itself and the ground is computed per corner and ships in `COLOR_0`.

## Frame

Metres, +Y up, right-handed. **+X** is a vehicle's front, the way along the track, and an industry's front. **+Z** is the front of a station and of a town's house. Each key is `railway.<piece>`, and the descriptor's `origin` says what y = 0 is:

| `origin` | y = 0 | Pieces |
| --- | --- | --- |
| `rails` | the rails' top, at mid length | `engine`, `tender`, `wagon.*`, `load.*` |
| `bed` | the bed under the ballast; the rails' top is `railTop` above it | `track.*`, `station.platform`, `station.platform-end`, `station.house`, `.shelter`, `.footbridge`, `signal.block`, `.junction`, `bridge.arch`, `.girder`, `.truss`, `.over`, `.abutment`, `.arch-wide`, `.abutment-wide`, `tunnel.portal-*`, `tunnel.lining` |
| `ground` | the ground; foundations reach about 1 m below it | `station.water-tower`, `tunnel.shaft`, `site.*`, `town.*`, `tree.*` |
| `foot` | the foot of a course | `bridge.pier`, `.pier-wide` |
| `top` | the top of a cutting's wall, at its face | `tunnel.wall-stone`, `.wall-brick` |
| `pivot` | the pivot of a signal's arm | `signal.arm-danger`, `.arm-clear` |

## Measures

The descriptor (the `railway-kit-descriptor` attachment on `railway.engine`) carries them in `measures`:

| Measure | Value |
| --- | --- |
| `gauge`, `railTop`, `couplingHeight` | 2.5 (wide on purpose: a true gauge vanishes at this distance), 0.9, 1.15 above the rails |
| `lengths` | buffer to buffer: engine 13, tender 9, every wagon 14 |
| `track` | 10, one unit of `track.straight` |
| `spacing` | 10, between the middles of two tracks side by side |
| `platform` | a unit is 15 long; its edge is 2.85 from the track's middle, its own middle `trackMiddle` 6.2; `top` 1.32 above the bed |
| `bridge` | spans: arch 16, girder 30, truss bay 10, `over` 15; a pier's course 4; a pier ends `archSeat` 8 or `girderSeat` 2.6 below the bed |
| `tunnel` | a portal's wall is `top` 10 over the bed, `half` 7 to either side of a bore and `depth` 3 deep; a unit of `wall` is 5 long and `wallHigh` 10 high |

Pieces add their own: `axles` and `wheelRadii`, `chimney` (where smoke leaves), `load` (where a load lies and its size), `loading` (where an industry loads), `arm` (where a signal's arm hangs), `doors`, `seat`, `bed`, `bores` (where a portal's bores lie across the track) and `smoke` (where a shaft smokes).

## Placement

- **Trains:** couple vehicles buffer to buffer. A `load.*` shares its wagon's origin.
- **Track:** bend `track.straight` along the line, one unit per ten metres. A unit's rails and ballast are straight, so on a 120 m curve they leave the line by at most 0.1 m.
- **Crossings on the level:** `track.diamond` lies where two lines cross at any angle, its top just below the rails, which run through it.
- **Signals:** a post stands beside the track, on the left of the trains it is for, which run towards its +X; about 4.6 m from the track's middle keeps it clear. `signal.arm-danger` or `signal.arm-clear` stands at the post's `arm`, turned like the post.
- **Stations:** repeat `station.platform` beside the track, which runs on its +Z side. A `station.platform-end` meets a unit at its x = 0 and ramps towards +X; turn one half round for the other end. `station.house` stands on a platform's middle. Across two tracks `station.shelter` stands where two units meet, clear of their lamps, and `station.footbridge` in the middle between the tracks, its stairs down to a platform on either side.
- **Bridges:** an arch and a girder run from one support to the next and may be scaled a little along X. Truss bays repeat, and stand on one pier per span. Piers repeat upwards from the ground. An abutment stands at each end and looks away from the bridge (+X towards the land). `bridge.over` crosses another track: its deck is shallow, so 10 m between the two lines' beds are enough. The `-wide` arch, pier and abutment carry two tracks `spacing` apart, their own middle between them; iron spans stand side by side on them.

- **Tunnels:** `tunnel.portal-stone` or `-brick` looks out of the hill along +X, its face at x = 0. The ground stands `top` above the bed behind its parapet. The `-wide` ones have two bores `spacing` apart under one wall, their own middle between them. A `tunnel.lining` stands in every bore, 15 m that end in the dark, so nothing behind it needs a model. Before the mouth `tunnel.wall-stone` or `-brick` holds the cutting back: its face 4.7 m from the track's middle, its back to +Z; shear it along Y to let its top fall with the ground. It hides ground up to 1.7 m behind its face. `tunnel.shaft` stands on the land over a long bore.

Levels follow the descriptor's `lodSelection` and per-piece `lods`. A level that would not halve the triangles of the one before is not in the kit, so a piece has one to three.

## Edit

Every piece is one function in the recipe and registered in `BUILDERS`; `Part` holds the shapes they share (boxes, beams, lathes, saddle roofs, windows). A surface names a cell of the atlas (`CELLS`), a picture (`DECALS`) or a plain colour (`PAINTS`). At lower levels every cell becomes its mean colour. To see a change, run the recipe in a live Blender, in its own scene:

```python
import bpy, runpy
kit = runpy.run_path("kits/recipes/railway_kit.py")
kit["use_common"](runpy.run_path("../asset-tooling/adapters/blender/kit_common.py"))
kit["use_atlas"](runpy.run_path("kits/recipes/railway_atlas.py"))
images = [bpy.data.images.load(page) for page in ("<colour page>", "<packed page>")]
images[1].colorspace_settings.name = "Non-Color"
kit["build"]("engine", bpy.context.scene.collection, 0, images)
```

**Cost:** one opaque material, one draw call per piece, 5.7 MB of texture memory (a 2048 px colour page, a 512 px roughness and metal page) and a 5.6 MB download, most of it geometry.

