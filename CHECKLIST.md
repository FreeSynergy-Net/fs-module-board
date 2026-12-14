# Checklist: fs-module-board

- [ ] Placement kind `free` (WB-2 step 2): `Free` placement, `place.set`, connectors; see the changelog.
- [ ] A conversion command between placement kinds (the kind of a board that holds cards is fixed today, `placement-kind-fixed`).
- [ ] Form `cards-on-canvas` (the canvas component is built by c4): shows the `free` places and the connectors; not in this repo yet.
- [ ] The contract `board.capnp` carries no `free` places and no connectors yet (additive step).
- [ ] The hard-coded level set (`OWNER`, `OWNER_BOT`, `STRANGER`) in `crates/fs-module-board-service/src/rules.rs` against profiles (CLAUDE.md section 7a.11): the rights come from a permit profile of the settings module.
- [ ] `card.move` becomes an alias of `place.set` (card) for the kind `column-rank` later.
- [ ] Geometry (`Point`, `Extent`) is a local copy; it moves to fs-types (c3, post-0.7.0), then this copy is deleted.

Prepared with the help of an AI assistant (Claude).
