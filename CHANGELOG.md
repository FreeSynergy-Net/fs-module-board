# Changelog

## Unreleased

- Crate `fs-module-board`: the stored board, the hand order and the repository, moved from `fs-tasks-core` (module planning).
  Renames only: `label` to `sources` (`Source { kind, filter, by }`), `progress` to `values`, `BoardTask` to `Card`.
  The repository reads no card: `board_layout` takes the cards. The crate `fs-rank` (rank keys over `fracindex`) is moved
  too, with one more test.
