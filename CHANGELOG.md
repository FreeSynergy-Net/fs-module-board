# Changelog

## Unreleased

- WB-2 read side (advisor 3d, K1). SECURITY: `End::Gone(id)` told the id of a removed card that the asker never saw. `Board::connectors_seen` now takes a third set, `known` (the cards the asker was shown before); a card that left the board reads as `End::Gone(id)` only if it is in `known`, else as the new `End::Vanished` without any id (breaking for a library user: the third argument, the new variant). The service gives `known` only to an asker who acts in person (the right to the fields), and then only the cards that stand at a place; nobody else has a proof, so nobody else gets an id of a gone card. New scopes of `rows@1.0.0`: `connectors:<board>` (one row per connector: `from`, `from-end`, `to`, `to-end` as `card`, `hidden` or `gone`, `label`, `style`, `dangling`; an end the asker may not see has an empty id) and `places:<board>` (the free places of the cards the asker sees: `x`, `y`, `width`, `height`, `z`, bottom of the stack first; a column board is refused). Rights: the read right of the board; another person gets nothing. The new row fields are board data (`BOARD_FIELDS`), so a bot reads them like the column places. A board is written whole against the revision that was read: two writers who meet get the typed conflict for the later one, nothing partial is written, and its retry keeps both places (test `two_writers_move_different_cards`). Written with AI help (Claude Sonnet 5.5, worker).
- WB-2 step 2, the kind `free` and the connectors. New placement kind `free` (`model::Free`): its own appended board field `free` (the card id to a `FreePlace`: x, y, width, height as exact `fs_types::Decimal`, stored as text, and the stacking order as a `fs-lib-rank` key), merged per card, so one card is one field and x, y, width, height are never merged separately. Width and height must be above zero (`size-not-positive`); bringing a card to the front writes that one card. The kind has no columns and no lanes: `card.move` and `lane.*` are refused by the placement object (`no-columns`, `no-lanes`). New command `place.set` (rights of `card.move`: `Act::Move`) takes the arguments of the board's kind; on a column board it is refused (`wrong-kind-for-this-board`). `board.create` takes the optional `placement`; the kind of a board is never changed by a write (`placement-kind-fixed`). Typed refusals carry their code first in the detail (`column-unknown`, `size-not-positive`, `wrong-kind-for-this-board`, `no-lanes`, `no-columns`, `card-not-placed`, `argument-missing`, `not-a-number`).
- New appended board field `connectors` (the connector id to `Connector { from, to, label, style }`), merged per connector, independent of the placement kind; the style is a NAME (`StyleName`), never a colour. New commands `connector.add`, `connector.edit`, `connector.remove` (rights of the board edit). A connector whose card is no longer on the board is read as dangling (`Board::connectors_seen`, derived, never stored, never deleted silently); an end the asker may not see reads as `End::Hidden` without its card id. Only `connector.remove` deletes.
- The geometry (`Point`, `Extent`, `GeometryProblem`) is a LOCAL DEV COPY of `fs-drawing-module` geometry (b03a095) in `model/geometry.rs`; it is deleted when c3 moves the types into fs-types. New dependency `fs-types` in the model crate. Breaking for a library user: `Board` has the new public fields `free` and `connectors`.
- WB-2 step 1, no change of behaviour: where the cards stand is the trait `Placement` (`model::placement`), the one table `KINDS` is the only place that maps a kind name to its object. Today's hand order is the kind `column-rank` (`ColumnRank`: column and rank key per card, the field `place` stays exactly as it is, no migration). The board names its kind as data in the appended field `placement` (default `column-rank`, a board without it reads unchanged). `Board::move_card`, `place_card`, `set_order_seen` ask the placement first; `lane.*` ask `Placement::lanes`. The kind of a board is not changed by a write (`placement-kind-fixed`). Breaking for a library user: `Board` has the new public field `placement` (use `Board::new`) and `Board::moved_since` returns `Option<String>`. Written with AI help (Claude Sonnet 5.5, worker).
- The lane is an object. `model::Lane` has the identity `LaneRef` (a checked name, never changes by a rename or a move), the board it belongs to, a name (`LaneName`, one checked text; text objects do not exist yet and replace it later), its place (`order`) and a membership kind behind ONE trait (`Membership`): `manual` (the cards named at the lane) and `by-field` (the old projection over a field value). A new kind is a new object and one line of the table in `lane_membership.rs`.
- Lanes stored the old way (`Board::lanes`, the axis to the values) read the same as before: they are lanes of the kind `by-field`, their identity is `<axis>:<value>` and their name the value. A new appended board field `laneObjects` stores the new lanes; a board without it reads with none. Breaking for a library user: `Board` has the new public field `lane_objects` (use `Board::new` or `..` in a struct literal).
- New commands `lane.add`, `lane.rename`, `lane.move`, `lane.remove` (form door, declared in `commands.toml`, rights of `column.remove` for `lane.remove`, those of `column.create` for the others: the owner of the store). A lane is placed by naming a neighbour (`after`, `before`), never by a number. `lane.remove` of a manual lane that holds cards needs a `target` lane; without one it is refused and nothing is lost. A lane that only shows a field value (an old lane) is named as such and not changed by a command. The one place where `lane.remove` will refuse a lane that workflow steps still point at (`step.lane`) is `Board::check_no_step_points_at`; it refuses nothing today because such steps do not exist yet.
- New scope `lanes:manual:<board>`: the lane objects of one board in their order.
- The new help texts are English only; `texts/de.mf2` carries the English words for the new ids until they are translated (the test of the texts wants the same ids in both files).
- Written with AI help (Claude Sonnet 5.5, worker).

## 0.1.0

First version, everything below is part of it.

- The owner source and the waiting for "me" come from the module person (`installation_owner`, `Waiting`); the copies here are gone (`person_owner`, `wait_for_owner`, `serve_waiting`, `OWNER_RETRY_*`: breaking for a library user). Written with AI help (Claude Sonnet 5.5, worker).
- Auf Deutsch: Eigentümer-Quelle und Warten auf „me“ kommen aus dem module person; die Kopien hier sind weg. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5, worker).
- SECURITY (review before release): owner rules and card fields are for a person acting in person only; a run on the person's own seat gets what a bot gets. The command of every unit of change is noted in the log and `command_of` answers it (the original one for an undo, `None` for who may not see the boards); only such a change can be taken back (older changes and column removals are refused). Needs the module person at least 0.5.0 and planning at least 0.6.0. Written by a worker with the help of Claude (Anthropic).
- Auf Deutsch: SICHERHEIT (vor dem Release prüfen): Eigentümerregeln und Kartenfelder nur für eine selbst handelnde Person; ein run auf ihrem Platz bekommt, was ein Bot bekommt. Zu jeder Änderungseinheit wird der Befehl festgehalten, `command_of` nennt ihn; nur eine solche Änderung lässt sich zurücknehmen. Braucht person mindestens in 0.5.0 und planning mindestens in 0.6.0. Mit KI-Hilfe geschrieben (Claude Sonnet 5.5, worker).

- The service follows the contract 0.6.0: `BoardCore` is `ModuleRead` and `ModuleCore`; the declaration comes from `catalog/commands.json`, now generated from `commands.toml` (`object`, `activity`); `Boards` asks every changing key with `Ports::clears_declared` (`data/doors.json` adds `column.remove`). `BoardCore::new` and `Board::new`, `with_actor`, `with_ports` take the `Underway` of the serving, so a stop waits for the writes. All FreeSynergy crates come from the registry `freesynergy` (`fs-rpc` 0.6.0, `fs-objects` 0.2); the git `[patch]` block is gone. Written with AI help (Claude Sonnet 5.5, worker).

### lib-rank

- The local crate `fs-rank` is removed: the hand order comes from `fs-lib-rank` 0.1.0 (registry `freesynergy`, same code, same stored text form of the keys, same `fracindex` pin). No change of behaviour. The pinned planning commit still brings its own `fs-rank` into the lock until that pin moves. Written with AI help (Claude Sonnet 5.5, worker).

### board-door

- Security: every method of the contract `board.capnp` now asks the profile of the connection (`fs_rpc::Ports::clears`) before the rights of the board and the store, on the one seat it shares with the form. A bot without a run gets nothing at either door. `editColumns` that adds a column asks `column.create`.
- New `Board::with_ports` and `Board::door` (the door of one run). Needs the fs-rpc release with run seats; it does not build against fs-rpc 0.4.0 of the registry. Written with AI help (Claude Sonnet 5.5, worker).

### board-package

- Package: `release.yml` (RPM `fs-module-board` and Windows MSI on a version tag), `windows.yml`, `semver.yml`, CI pinned to fs-tool-release `2a63db92`. Written with AI help (Claude Sonnet 5.5, worker).

### board-keyword

- Filter `task.keyword` (argument `keyword`, JSCalendar `keywords`) on the card source `Task`; `board.create` takes an optional `keyword`. Contract pin raised to fs-kernel-interfaces `90f14a51`. Written with AI help (Claude Sonnet 5.5, worker).

### board-gaps

- Lane lists of the axes `state`, `assignee`, `lane` (and `column`) as `rows` (`lanes:<axis>[:<board>]`), moved from the planning module.
- `--sample`: the sample board, read only, on `board-sample.sock`, over the tasks of `fs-modules-planning --sample`.

### board-cards

- Card source `Task` (tasks of the planning module, read for the asker) and column source `list`; a card is kind + id as its source gives it.
- A move or a column edit never removes the place of a card the caller does not see; order, counts and over-limit are per asker.
- `board.rename`, `board.delete` (owner only) and the columns of a board as `rows` (`lanes:column:<board>`).
- A stored board is an AS2 `Collection` (no data migration).

### start

- Crate `fs-module-board`: the stored board, the hand order and the repository, moved from `fs-tasks-core` (module planning).
  Renames only: `label` to `sources` (`Source { kind, filter, by }`), `progress` to `values`, `BoardTask` to `Card`.
  The repository reads no card: `board_layout` takes the cards. The crate `fs-rank` (rank keys over `fracindex`) is moved
  too, with one more test.
- Crate `fs-module-board-service`: the module as a service (contract `board.capnp`, form `cards-in-columns` with card ids,
  commands `board.create`, `column.create`, `column.limit`, `card.move`), moved from the planning module. One source per
  board. No card fields and no rights rules yet.
- `fs-module-board`: `board_add`, `board_write` (compare and set) and the history (changes, undo, feed) for the service.
