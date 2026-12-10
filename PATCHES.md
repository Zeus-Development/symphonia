# Viper's Symphonia fork: patch ledger

This repository is a fork of [Symphonia](https://github.com/pdeljanov/Symphonia)
kept by the Viper project. Its `viper/*` branches carry a small set of
patches on top of exact Symphonia release commits; `main` and every other
branch are not Viper's and follow their own history. Viper builds the
`symphonia-*` crates it uses from one exact commit of a `viper/*` branch,
through Cargo `[patch.crates-io]` entries.

This file is the canonical ledger of those patches. Viper's own record of
the fork (how the pin moves, the gate step that checks it, the cargo-deny
source and the licence obligations) is its ADR 0079, "Media decoding".

Base: ee35874b571a35a9a6e15d3bc9a3aaf8f11fbeee
Branch: viper/symphonia-0.6.1

## Rules

- **Branches.** One long-lived branch per Symphonia release,
  `viper/symphonia-<version>`, created at the commit of the release's tag
  (`v0.6.1` is the commit the crates.io packages name). A `viper/*` branch is
  never force-pushed, and never deleted while any Viper revision pins a
  commit on it.
- **Markers.** Every changed hunk carries `VIPER-PATCH(<id>)` in a comment,
  with `<id>` matching `[a-z0-9-]+` and naming a row of the ledger below.
  Every file that differs from the base, apart from this one, carries a
  marker. Viper's gate step `symphonia-fork` fails when the marker ids in
  the pinned commit differ from the ledger ids, or when a changed file
  carries no marker.
- **Fixes reported upstream.** Each patch is a fix of Viper's own for a
  defect reported upstream, and its ledger row names the report. A patch
  is dropped when a crates.io release has its fix (or upstream's own fix of
  the same defect): the next branch, `viper/symphonia-<version>`, starts
  from that release's tag with only the patches still needed, and the fork
  goes with the last of them.
- **Licences.** Symphonia is MPL-2.0 (`LICENSE`). The patched files keep
  their notices and stay available under MPL-2.0 here; the licence file is
  unchanged.

## Ledger

| Id | Crate and file | What it changes | Upstream report |
|---|---|---|---|
| floor1-x-list-unique | symphonia-codec-vorbis, `src/floor.rs` | The floor1 setup's uniqueness check counts the two implicit x elements (0 and `1 << rangebits`), so a repeat of one is a decode error rather than a division by zero in `render_line` during decode (Vorbis I, 7.2.2) | https://github.com/pdeljanov/Symphonia/issues/658 |
| codeword-length-max | symphonia-codec-vorbis, `src/codebook.rs` | `synthesize_codewords` returns a decode error for a codeword length above 32, where it asserted in debug builds and indexed past its 33-entry table in release builds | https://github.com/pdeljanov/Symphonia/issues/659 |
