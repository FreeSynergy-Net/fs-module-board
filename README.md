# fs-module-board

Board module for FreeSynergy: a stored arrangement of objects of any kind in columns and lanes. A board holds references, never
the objects.

**Status: working version, not for end users.** Crate `fs-module-board` holds the model, the hand order and the repository over
`fs-objects`; the library `fs-lib-rank` (registry) the rank keys of the hand order. Crate
`fs-module-board-service` serves the contract `board.capnp` and the form `cards-in-columns`. Cards of the kind `Task` are read from
the planning module for the person who asks; the rights of a board are checked per request.

**Commands** (form door, owner only): `board.create`, `board.rename`, `board.delete`, `column.create`, `column.limit`, `card.move`, and the
lane set `lane.add`, `lane.rename`, `lane.move`, `lane.remove`. A lane is an object (`model::Lane`: identity `LaneRef`, name, place,
a membership kind behind one trait: `manual` or `by-field`, the old projection over a field value). Lanes are moved by naming a
neighbour (`after`, `before`), never by a number. A manual lane that holds cards is removed only with a `target` lane for the cards;
without one the command is refused and nothing is lost. `catalog/commands.json` is generated from `commands.toml` with
`fs-blueprint commands`.

**Placement and connectors:** where the cards of a board stand is the trait `Placement` (`model::placement`; one table of the kinds,
`KINDS`). The kind is board data: `column-rank` (the default; a column and a rank key per card, as before) or `free` (cards at free places
on a canvas). A kind is chosen when the board is made (`board.create` with `placement`) and is not changed by a write. On a `free` board
the command `board.place.set` writes ONE card: `x`, `y`, `width`, `height` (exact decimals, width and height above zero) and `front` to bring it
in front; the stacking order is a rank key. A `free` board has no columns and no lanes: `card.move` and `lane.*` are refused with a typed
reason, as is `board.place.set` on a column board (`wrong-kind-for-this-board`). Connectors (`board.connector.add`, `board.connector.edit`,
`board.connector.remove`) are arrows between two cards with a label and a style NAME, on a board of any kind; a connector whose card is gone is
read as dangling and stays, only `board.connector.remove` deletes it.

**Package:** `metainfo.xml` says what the package offers and needs. `.github/workflows/release.yml` calls fs-tool-release and builds, from
a version tag only, the RPM `fs-module-board` and a Windows MSI (kind module, binary `fs-module-board-service`). Nothing is released
yet, and the MSI is not proven for this module.

## About the AI help

This repository is written with the help of Claude (Anthropic), an AI. The commits say so (`Co-Authored-By`). Every change is checked
by tests and by a second review before it lands on `main`.

Licence: MIT OR Apache-2.0.
