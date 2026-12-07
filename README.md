# fs-module-board

Board module for FreeSynergy: a stored arrangement of objects of any kind in columns and lanes. A board holds references, never
the objects.

**Status: working version, not for end users.** Crate `fs-module-board` holds the model, the hand order and the repository over
`fs-objects`; the library `fs-lib-rank` (registry) the rank keys of the hand order. Crate
`fs-module-board-service` serves the contract `board.capnp` and the form `cards-in-columns`. Cards of the kind `Task` are read from
the planning module for the person who asks; the rights of a board are checked per request.

**Package:** `metainfo.xml` says what the package offers and needs. `.github/workflows/release.yml` calls fs-tool-release and builds, from
a version tag only, the RPM `fs-module-board` and a Windows MSI (kind module, binary `fs-module-board-service`). Nothing is released
yet, and the MSI is not proven for this module.

## About the AI help

This repository is written with the help of Claude (Anthropic), an AI. The commits say so (`Co-Authored-By`). Every change is checked
by tests and by a second review before it lands on `main`.

Licence: MIT OR Apache-2.0.
