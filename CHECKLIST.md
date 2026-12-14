# Checklist: fs-module-board

- [x] (14.12.2026) Placement kind `free` (WB-2): `Placement` trait, `ColumnRank`, `Free`, `place.set`, connectors; see the changelog.
- [ ] A conversion command between placement kinds (the kind of a board that holds cards is fixed today, `placement-kind-fixed`).
- [ ] Form `cards-on-canvas` (the canvas component is built by c4): shows the `free` places and the connectors; not in this repo yet.
- [ ] The hard-coded level set (`OWNER`, `OWNER_BOT`, `STRANGER`) in `crates/fs-module-board-service/src/rules.rs` against profiles (CLAUDE.md section 7a.11): the rights come from a permit profile of the settings module.
- [ ] `card.move` becomes an alias of `place.set` (card) for the kind `column-rank` later.
- [x] (14.12.2026) Read scopes `connectors:<board>` and `places:<board>` (free places) of `rows@1.0.0`; a gone end carries its id only for an asker who knew the card (`End::Vanished` otherwise, advisor item K1).
- [ ] A person-level list of the cards that are on a board for anybody (to tell "hidden" from "gone" exactly): until then an unplaced card the asker does not see reads as gone, without an id.
- [ ] The contract `board.capnp` (repo fs-kernel-interfaces, `schema/board.capnp`, additive step there, not here): `struct Board` needs `placement @6 :Text`, `free @7 :List(FreePlace)` (card id, x, y, width, height as decimal text, z as rank text) and `connectors @8 :List(Connector)` (id, from, to, label, style); `Boards::editColumns` and `moveCard` are the calls the new commands are declared against.
- [ ] Geometry (`Point`, `Extent`) is a local copy; it moves to fs-types (c3, post-0.7.0), then this copy is deleted.

Prepared with the help of an AI assistant (Claude).
