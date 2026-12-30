# The people of a railway

Passengers, station staff and workers of about 1838 for this game, the animals of its pastures, and what people push and carry. 2.2 MB.


## Reading them from far away

The nearest camera is 70 m away, where a person is 26 to 40 pixels high. So a person is an outline and two or three colours, and nobody has a texture.

| Entry `railway-people.person.<who>` | From above |
| --- | --- |
| `gentleman`, `clerk` | a tall hat, a frock coat with a light waistcoat |
| `elder`, `farmer` | a wide hat; white beard and dark coat, or straw and a smock |
| `labourer` | shirt sleeves, a waistcoat, a red scarf |
| `lady`, `matron`, `maid`, `countrywoman` | a wide skirt to the ground with a bonnet and a shawl, or a white apron |
| `boy`, `girl` | short, with a cap or a bonnet |
| `porter`, `guard` | green corduroy and a cap; a blue frock coat with brass and a tall hat |
| `miner`, `smith`, `woodman` | a pick, a shovel and a leather apron, an axe |

Everybody has 490 to 590 triangles and a `lod1` of about 250, on the same 23 joints, one surface of rings along them with the skirt's hem on the thighs. A man is 1.83 m; scale a woman to 0.93 and a child to 0.62 to 0.75. A child's head is large already.

## Movements

`motion.people` holds the skeleton and its clips without a mesh; they fit everybody. They are recordings from the [humanoid animation kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/humanoid-animations.md) under the names in `PEOPLE_MOTIONS`: ways to stand and wait, `talk`, `look` (at a watch), `wave`, `sit`; the gaits `walk`, `stroll`, `brisk`, `skip` and `jog`; `barrow` and `carry`; and `pick`, `chop`, `dig`, `saw` and `sweep`. The descriptor's `motions.clips` has the speed each goes at. Play it at `speed / metresPerSecond` and no foot slides; the build measures that and refuses more than 35 mm, half a pixel.

`barrow` goes with `thing.barrow`, `-ore`, `-coal` and `-dust`, `carry` with `thing.trunk`: they stand at the figure's origin. `thing.cart` says where its `horse` and its `wheels` are, `thing.wheel` turns about x.

## Animals

`animal.cow`, `.cow-brown`, `.sheep` and `.horse` are those of the [animal kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/animal-animations.md) with a 128 px colour map and five clips each. `animals` in the descriptor has their speeds.

## Build

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/railway-people.ts
<blender> -b --factory-startup -P kits/recipes/railway_people_review.py -- assets/kits/railway-people <picture.jpg>
```

A few seconds. It fetches the live releases `humanoid-animations` and `animal-animations` and names their checksums in `lineage.json`.

## Adding somebody

A line in `PEOPLE` of [`railway_people.py`](recipes/railway_people.py): coat or skirt, colours, one of the hats, perhaps an apron, a shawl or a tool. A movement is a line in `PEOPLE_MOTIONS`, an animal one in `PEOPLE_ANIMALS` ([`railway-people.ts`](railway-people.ts)).
