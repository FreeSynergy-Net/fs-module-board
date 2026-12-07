# fs-module-board

Board module for FreeSynergy: a stored arrangement of objects of any kind in columns and lanes. A board holds references, never
the objects.

**Status: working version, not for end users.** Crate `fs-module-board` holds the model, the hand order and the repository over
`fs-objects`; crate `fs-rank` the rank keys of the hand order. Crate
`fs-module-board-service` serves the contract `board.capnp` and the form `cards-in-columns` (card ids only). No card is read from
other modules yet, and there are no rights per person yet.

## About the AI help

This repository is written with the help of Claude (Anthropic), an AI. The commits say so (`Co-Authored-By`). Every change is checked
by tests and by a second review before it lands on `main`.

Licence: MIT OR Apache-2.0.
