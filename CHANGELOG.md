# Changelog

## Unreleased

- Crate `fs-module-board`: the stored board, the hand order and the repository, moved from `fs-tasks-core` (module planning).
  Renames only: `label` to `sources` (`Source { kind, filter, by }`), `progress` to `values`, `BoardTask` to `Card`.
  The repository reads no card: `board_layout` takes the cards. The crate `fs-rank` (rank keys over `fracindex`) is moved
  too, with one more test.
- Crate `fs-module-board-service`: the module as a service (contract `board.capnp`, form `cards-in-columns` with card ids,
  commands `board.create`, `column.create`, `column.limit`, `card.move`), moved from the planning module. One source per
  board. No card fields and no rights rules yet.
- `fs-module-board`: `board_add`, `board_write` (compare and set) and the history (changes, undo, feed) for the service.
