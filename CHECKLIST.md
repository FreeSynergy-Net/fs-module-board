# Checklist: fs-module-board

- [x] (14.12.2026) Placement kind `free` (WB-2): `Placement` trait, `ColumnRank`, `Free`, `place.set`, connectors; see the changelog.
- [ ] A conversion command between placement kinds (the kind of a board that holds cards is fixed today, `placement-kind-fixed`).
- [ ] Form `cards-on-canvas` (the canvas component is built by c4): shows the `free` places and the connectors; not in this repo yet.
- [ ] The contract `board.capnp` carries no `free` places and no connectors yet (additive step).
- [ ] The hard-coded level set (`OWNER`, `OWNER_BOT`, `STRANGER`) in `crates/fs-module-board-service/src/rules.rs` against profiles (CLAUDE.md section 7a.11): the rights come from a permit profile of the settings module.
- [ ] `card.move` becomes an alias of `place.set` (card) for the kind `column-rank` later.
- [ ] The service has no read scope for the connectors yet (`connectors:<board>` as rows with the derived dangling and hidden ends); the model reads them (`Board::connectors_seen`). The set of cards that are on the board for anybody (to tell "hidden" from "gone") needs a person-level card list; until then a bot reads an unplaced card as gone.
- [ ] The contract `board.capnp` carries neither `free` places nor `placement`; `Boards::editColumns` and `moveCard` are the calls the new commands are declared against.
- [ ] Geometry (`Point`, `Extent`) is a local copy; it moves to fs-types (c3, post-0.7.0), then this copy is deleted.

Prepared with the help of an AI assistant (Claude).
