# Decision Atlas

The canonical map of product intent for Railhead. **Decisions** are approved by the owner.
**Questions** are open: each says what is implemented meanwhile, which is an interim choice and not
a decision. Answered entries are never rewritten; a later Decision links to and supersedes them. New
entries take an issue-derived ID (`D2.i12`, `Q3.i12`) so parallel pull requests never collide.

What works today is described in the [README](../../README.md).

## Decisions

- **D1** (owner, 2026-12-24): Railhead is a top-down railway building and management game. The
  player lays track across generated terrain, connects towns and industries, buys trains, sets
  their routes and makes the line pay.
- **D2** (owner, 2026-12-24): The camera is an elevated free camera looking down on the land (pan,
  rotate, zoom).
- **D3** (owner, 2026-12-24): Single-player.
- **D4** (owner, 2026-12-24): Railhead is built on the owner's stack: render-engine, worldgen,
  asset-tooling, game-audio, input-bindings and settings. Foundations are pinned by commit and never
  forked into the game; what they lack is asked for on the owning repository.

## Questions

None recorded yet.
