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
- **Upstream fixes, or fixes reported upstream.** Each patch is either
  upstream's own fix, merged on upstream's `main` after the base release and
  cherry-picked here with `git cherry-pick -x` (its ledger row names the
  upstream pull request and commit), or a fix of Viper's own for a defect
  reported upstream (its ledger row names the report). A patch is dropped
  when a crates.io release has its fix (or upstream's own fix of the same
  defect): the next branch, `viper/symphonia-<version>`, starts from that
  release's tag with only the patches still needed, and the fork goes with
  the last of them.
- **One crate per patch, no API change.** Each patch stays inside the crate
  its row names and changes none of that crate's public items, so a
  crates.io build of that crate still builds against the fork's other
  crates.
- **Licences.** Symphonia is MPL-2.0 (`LICENSE`). The patched files keep
  their notices and stay available under MPL-2.0 here; the licence file is
  unchanged.

## Ledger

| Id | Crate and file | What it changes | Upstream report |
|---|---|---|---|
| floor1-x-list-unique | symphonia-codec-vorbis, `src/floor.rs` | The floor1 setup's uniqueness check counts the two implicit x elements (0 and `1 << rangebits`), so a repeat of one is a decode error rather than a division by zero in `render_line` during decode (Vorbis I, 7.2.2) | https://github.com/pdeljanov/Symphonia/issues/658 |
| codeword-length-max | symphonia-codec-vorbis, `src/codebook.rs` | `synthesize_codewords` returns a decode error for a codeword length above 32, where it asserted in debug builds and indexed past its 33-entry table in release builds | https://github.com/pdeljanov/Symphonia/issues/659 |
| mp3-mixed-long-band-requantize | symphonia-bundle-mp3, `src/layer3/requantize.rs` | A mixed short block's requantization covers its last long scale factor band too (`bands[..=switch]`), where its Huffman values reached the synthesis unscaled | upstream's own fix: https://github.com/pdeljanov/Symphonia/pull/571, commit aac1b10c11adb0caed559f1e1320766c7a6ef967 |
| mp3-joint-stereo-block-types | symphonia-bundle-mp3, `src/layer3/stereo.rs` only (upstream #557 touches no other crate or file: 5 lines removed) | Joint stereo decodes a granule whose two channels have different block types, where it was a decode error (ISO/IEC 11172-3 signals the block type per channel) | upstream's own fix: https://github.com/pdeljanov/Symphonia/pull/557, commit 675ceb0a614301b2370079a2bab7419650c976a0 |
| mp3-mixed-antialias-short-bands | symphonia-bundle-mp3, `src/layer3/hybrid_synthesis.rs` | Antialiasing of a mixed short block no longer lowers `rzero` to its two long sub-bands, which made the synthesis treat every short sub-band as zero | upstream's own fix: https://github.com/pdeljanov/Symphonia/pull/613, commit 512451e5b6bd9ed3d558b2876bd18106c5e48ac8 |
| mp3-mixed-transitional-window | symphonia-bundle-mp3, `src/layer3/mod.rs`, `src/layer3/bitstream.rs`, `src/layer3/hybrid_synthesis.rs` | A start or stop block sent with `mixed_block_flag` set transforms its two lowest sub-bands with the normal window (ISO/IEC 11172-3 2.4.2.7), where they took the start or stop window | report pending: upstream forbids AI-written reports; the owner reports in their own words |
| vorbis-coupling-order | symphonia-codec-vorbis, `src/lib.rs` | Inverse coupling runs from the last coupling step to the first (Vorbis I, 4.3.5), where it ran first to last and garbled a channel that is in more than one step, as libvorbis's 5.1 below quality 5 couples FL/FR, BL/BR, FL/FC, then FL/BL | upstream's own fix: https://github.com/pdeljanov/Symphonia/pull/604, commit 0eac4c55c1eda8844f9ae70dddade05ebecdcfe4 |
| vorbis-residue-class-bound | symphonia-codec-vorbis, `src/residue.rs` | A residue's partition classes are decoded into a slice bounded at the channel's own partitions, where a channel's last classword overwrote the next channel's first classes (libvorbis's 3, 4, 5, 7 and 8 channels below quality 6). This file's half of upstream's change; its `symphonia-common` half is `vorbis-discrete-channels` | upstream's own fix, `src/residue.rs` half: https://github.com/pdeljanov/Symphonia/pull/592, commit d94a51f08ca4f0ba7d13110e4bb53759b8210f06 |
| vorbis-type2-pair-deinterleave | symphonia-codec-vorbis, `src/residue.rs` | A type 2 residue over two channels whose first is not channel 0 is deinterleaved into those two channels, where the second split took the second channel's absolute index on the slice that starts at the first, and so panicked or filled another channel | report pending (owner, own words): upstream forbids AI-written reports |
| mkv-empty-cluster-timestamp | symphonia-format-mkv, `src/demuxer.rs` | A cluster's `Timestamp` element of zero octets is read as 0, the value EBML (RFC 8794, 7.2) gives an empty unsigned integer, where it was read as none and every block of the cluster was dropped as having no cluster timestamp (WPT's `media/rgb100.webm`, which Chrome plays) | report pending (owner, not yet asked): upstream forbids AI-written reports |
| mkv-block-additions | symphonia-format-mkv, `src/segment.rs`, `src/demuxer.rs`, `src/lacing.rs`, `src/lib.rs`, `src/block_additions_tests.rs` | A `BlockGroup`'s `BlockAdditions` are read (each `BlockMore`'s `BlockAddID`, 1 when absent, and `BlockAdditional`; one with no `BlockAdditional` or an ID of 0 is ignored, as is a child running past its parent) and carried on the block's frames, where they were dropped; a track's `Video` `AlphaMode` is read too. New public items only: `BlockAddition`, `MkvReader::block_additions` (the last packet's) and `MkvReader::alpha_mode`, so a VP9 or VP8 track's alpha stream (`BlockAddID` 1 with `AlphaMode` 1) reaches the decoder | report pending (owner, not yet asked): upstream forbids AI-written reports |
| opus-head-families | symphonia-common, `src/xiph/audio/opus/mod.rs` | `OpusHead::read` takes channel mapping family 2 (ambisonics, at RFC 8486's channel counts) and family 255 (RFC 7845 5.1.1.3), checking their stream table, with discrete channels, where it refused every family but 0 and 1, so an Ogg Opus file of either family was no media and an MP4 `dOps` box lost its channel count; any other family stays refused | report pending (owner, not yet asked) |
| vorbis-discrete-channels | symphonia-common, `src/xiph/audio/vorbis/mod.rs` | A Vorbis stream of more than 8 channels gets `Channels::Discrete` of its channel count, in the stream's order (Vorbis I, 4.3.9: the order above 8 channels is the application's), where it had no channel map and the decoder and the Ogg reader refused it; a stream of 0 channels still has none | upstream's own fix, `symphonia-common` half: https://github.com/pdeljanov/Symphonia/pull/592, commit d94a51f08ca4f0ba7d13110e4bb53759b8210f06 |
| mp4a-asc-program-config | symphonia-common, `src/mpeg/audio/mod.rs` | An AudioSpecificConfig whose `channelConfiguration` is 0 takes its channels from the program config element its GASpecificConfig then holds (ISO/IEC 14496-3, 1.6.2.1 and Table 4.2), read whole: one channel per front, side and back element, two per channel pair, one per LFE element (1 a mono, 2 a stereo layout, more discrete), where it was refused and with it 288 of ISO/IEC 14496-26's 336 AAC-LC conformance streams, which FFmpeg, and so Chrome, decode | report pending (owner, not yet asked): upstream forbids AI-written reports |
| aac-program-config-element | symphonia-codec-aac, `src/aac/mod.rs` | A program config element in a raw data block (ID_PCE) is read past, its byte alignment from the block's start, where it refused the packet; the channels stay the configuration's | report pending (owner, not yet asked): upstream forbids AI-written reports |
| aac-pulse-requantize | symphonia-codec-aac, `src/aac/ics/pulse.rs` | The pulse tool requantizes a coefficient's scaled value divided by its scale factor's gain before adding the pulse (ISO/IEC 14496-3, 4.6.3.3), where it raised the scaled value itself, so every pulse landed at a wrong amplitude: ISO/IEC 14496-26's al04 streams, 0 of 12 within tolerance, all 12 with it | report pending (owner, own words): upstream forbids AI-written reports |
| aac-element-tags | symphonia-codec-aac, `src/aac/mod.rs` | With a program config element, each single channel, channel pair and LFE element decodes into the channels the element's element_instance_tag has there (ISO/IEC 14496-3, 4.5.2.1), where it took the next channels in stream order, so a stream whose blocks send their elements in changing order mixed its channels: ISO/IEC 14496-26's al17 streams | report pending (owner, own words): upstream forbids AI-written reports |

## Pins

Viper pins one commit of this branch at a time, each with the change that
moved the pin:

- `b9f8d3c512e266a3d2b6896c0957f55568d6e8dc`: `floor1-x-list-unique` and
  `codeword-length-max`, with Viper's MEDIA-SYMPHONIA-UPSTREAM-1 (Viper
  issue #5863, pull request #6063).
- The commit that adds this section, on `ed5eac69db90`: the four `mp3-*`
  patches, with Viper's MEDIA-MP3-DECODE-FIX-1 (Viper issue #5816, its pull
  request stacked on #6063). Its commits: upstream's #571 as `10dc9561c5`,
  #557 as `b9c854287d` and #613 as `18b02ea5b0` (each cherry-picked with
  `-x`), Viper's own `mp3-mixed-transitional-window` as `424d140f86`, the
  markers and ledger rows as `74e291da4f`, and the ledger's text as
  `168b645e7b` and `ed5eac69db`.
- The commit that adds this entry, on `86de1cb424`: the three `vorbis-*`
  patches, with Viper's MEDIA-VORBIS-MULTICHANNEL-FIX-1 (Viper issue #5817,
  its pull request stacked on MEDIA-MP3-DECODE-FIX-1's). Its commits:
  upstream's #604 as `c91c273b78`, the `src/residue.rs` half of #592 as
  `607f108ea1` (each cherry-picked, upstream's commit named in the message),
  Viper's own `vorbis-type2-pair-deinterleave` as `c252f2792f`, and the
  markers and ledger rows as `86de1cb424`.
- `8d2ecf62d8dbba09ba42a1fdd9af10fca3cc7889`, on `1dbed005eb`: `mkv-empty-cluster-timestamp`,
  with Viper's MEDIA-VP8-1 (Viper issue #5729), the patch, its marker and
  its ledger row in that one commit.
- `644c3bbc300bd908cfdd97f02bf9a03cc17ef3d8`, on `8d2ecf62d8`: `mkv-block-additions`,
  with Viper's MEDIA-VP9-ALPHA-1 (Viper issue #6225), the patch, its tests,
  its markers and its ledger row in that one commit.
- The commit that adds this entry, on `1c4c5b3258`: `opus-head-families`, with
  Viper's MEDIA-OPUS-1 (Viper issue #5728), Viper's own, its report pending
  (owner, not yet asked).
- The commit that adds this entry, on `2d7032f8c1`: `vorbis-discrete-channels`, with
  Viper's MEDIA-VORBIS-OVER-8-CHANNELS-1 (Viper issue #6062). Its commits:
  the `symphonia-common` half of upstream's #592 as `0a748044a5` (cherry-picked,
  upstream's commit named in the message) and the marker and ledger row as
  `2d7032f8c1`.
- The commit that adds this entry, on `c612748216`: `vorbis-discrete-channels`, with
  Viper's MEDIA-VORBIS-OVER-8-CHANNELS-1 (Viper issue #6062). Its commits:
  the `symphonia-common` half of upstream's #592 as `1053174402` (cherry-picked,
  upstream's commit named in the message) and the marker and ledger row as
  `c612748216`.
- The commit that adds this entry, on `2ea654b982`: `aac-pulse-requantize` and
  `aac-element-tags`, with Viper's MEDIA-H264-AAC-1 (Viper issue #5726), on
  `2ea654b982`, which added `mp4a-asc-program-config` and `aac-program-config-element`
  (on `29c0a721f3`), each commit with its patches, markers and ledger rows.

## Morph's line

`morph/symphonia-0.6.1-chrome` is Morph's line (morph #1800,
MOR-MP3-CHROME-DECODE-1, and morph #1913, MOR-VORBIS-CHROME-DECODE-1): this branch's commit Viper pins, plus one
`git revert` per Chrome-surface row, each named `MORPH-PATCH(<id>)` in its
commit message, and the manifest changes below, marked in the manifest. Morph
builds only the crates it names in its own `[patch.crates-io]` rows from this
line, and takes every other Symphonia crate as Viper pins it. Each move of
Viper's pin re-cuts the line: Viper's new commit merged in, with the reverts
kept. The rows above stay Viper's ledger, as Viper pins it; a row this line
reverts is named in the table below.

Cut on `53be8359832732781145f2c892be35eee5996d9a` (Viper's
MEDIA-MP3-DECODE-FIX-1, Viper pull request #6076).
Re-cut by merging `1dbed005ebd1b3bd0b6314e2d2243b2a379bac3e` (Viper's
MEDIA-VORBIS-MULTICHANNEL-FIX-1, Viper pull request #6086), the reverts
kept: it changes only `symphonia-codec-vorbis` and this ledger, so
`symphonia-bundle-mp3` and `symphonia-core` are unchanged on this line
(morph MOR-PIN-BASE-1DBED-1).
Re-cut by merging `8d2ecf62d8dbba09ba42a1fdd9af10fca3cc7889` (Viper's
MEDIA-VP8-1, Viper pull request #6244), the reverts kept: it changes only
`symphonia-format-mkv` and this ledger, so `symphonia-bundle-mp3`,
`symphonia-codec-vorbis` and `symphonia-core` are unchanged on this line
(morph MOR-PIN-BASE-8D2EC-1).
Re-cut by merging `644c3bbc300bd908cfdd97f02bf9a03cc17ef3d8` (Viper's
MEDIA-VP9-ALPHA-1, Viper pull request #6225), the reverts kept: it changes only
`symphonia-format-mkv` and this ledger, so `symphonia-bundle-mp3`,
`symphonia-codec-vorbis` and `symphonia-core` are unchanged on this line
(morph MOR-PIN-BASE-MKV-ADDITIONS-1).
Re-cut by merging `e6b00526ea841ef23928d16bc1f69aba604787b0` (Viper's
MEDIA-OPUS-1, Viper issue #5728), the reverts kept: it changes only
`symphonia-common` and this ledger, so `symphonia-bundle-mp3`,
`symphonia-codec-vorbis` and `symphonia-core` are unchanged on this line
(morph MOR-PIN-BASE-OPUS-HEAD-1).
Re-cut by merging `db393201ecf6e3918a797c502e1b9782de75f3cb` (Viper's
MEDIA-VORBIS-OVER-8-CHANNELS-1, Viper issue #6062), the reverts kept: it changes only
`symphonia-common` and this ledger, so `symphonia-bundle-mp3`,
`symphonia-codec-vorbis` and `symphonia-core` are unchanged on this line
(morph MOR-PIN-BASE-VORBIS-DISCRETE-1).
Re-cut by merging `96c3ddde22be9efc1b7897e33dd7565a1e7f4f3e` (Viper's
MEDIA-H264-AAC-1, Viper issue #5726), which holds `29c0a721f392f7e5ec378ece18d2dcc2ccdcba8e`
(Viper's MEDIA-VORBIS-OVER-8-CHANNELS-1, Viper issue #6062, re-based on `644c3bbc30`),
the reverts kept: it changes only `symphonia-common`, `symphonia-codec-aac` and this
ledger, so `symphonia-bundle-mp3`, `symphonia-codec-vorbis` and `symphonia-core` are
unchanged on this line (morph MOR-PIN-BASE-VORBIS-DISCRETE-1). `db393201ecf6`,
merged before it, was #6062's first cut, which Viper never pins; its
`vorbis-discrete-channels` change is byte for byte `1053174402`'s.

| Id | Crate and file | What it changes | Why |
|---|---|---|---|
| mp3-mixed-long-band-requantize-chrome | symphonia-bundle-mp3, `src/layer3/requantize.rs` | Reverts `mp3-mixed-long-band-requantize` (upstream #571) and its marker: a mixed short block's last long scale factor band is left unscaled again | Chrome 158's measured MP3 output equals Symphonia 0.6.1 with upstream #557 only; answers Viper's register row `media:mp3-mixed-blocks-chrome-surface` |
| mp3-mixed-antialias-short-bands-chrome | symphonia-bundle-mp3, `src/layer3/hybrid_synthesis.rs` | Reverts `mp3-mixed-antialias-short-bands` (upstream #613), its marker and its antialias tests: antialiasing of a mixed short block lowers `rzero` to its two long sub-bands again | as above |
| mp3-mixed-transitional-window-chrome | symphonia-bundle-mp3, `src/layer3/mod.rs`, `src/layer3/bitstream.rs`, `src/layer3/hybrid_synthesis.rs` | Reverts `mp3-mixed-transitional-window` (Viper's own fix), its markers and its unit test: a mixed start or stop block transforms its two lowest sub-bands with its own window again | as above |
| single-core-from-registry | symphonia-bundle-mp3, `Cargo.toml`; symphonia-codec-vorbis, `Cargo.toml` | Drops `path` from bundle-mp3's `symphonia-core` dependency and from codec-vorbis's `symphonia-core` and `symphonia-common` dependencies | A git `[patch]` of one of these crates alone would take those crates from this repository as second copies; without `path` they resolve through crates.io and the build's own `[patch]` rows |
| mp3-clamp-chrome | symphonia-bundle-mp3, `src/synthesis.rs` | Clamps every decoded sample to [-1, 1] where the polyphase synthesis writes it, the decoder's last step before the gapless trim and any resampling (the synthesis serves all three layers; Morph builds only `mp3`) | Chrome 158's MP3 decode path clamps there, on `decodeAudioData` and on the media element alike, while its Vorbis, Opus, AAC and float WAV keep samples past full scale (morph #1916, MOR-AUDIO-DECODE-CHROME-OUTPUT-1, step 0). No Viper register row: Viper's Basic keeps the decoder's samples, and the clamp is Morph's (the architect's rulings on morph #1916) |
| vorbis-coupling-order-chrome | symphonia-codec-vorbis, `src/lib.rs` | Reverts `vorbis-coupling-order` (upstream #604) and its marker: inverse coupling runs from the first step to the last again | Chrome 158's measured output on 6-channel Vorbis below quality 5 equals Symphonia 0.6.1 with #592 and without #604 (morph #1913); answers Viper's register row `media:vorbis-coupling-order-chrome-surface` |
| vorbis-deinterleave-chrome | symphonia-codec-vorbis, `src/residue.rs` | Reverts `vorbis-type2-pair-deinterleave` (Viper's own fix), its marker and its unit test: a two-channel type 2 residue whose first channel is not channel 0 takes the second channel's absolute index again, so 4 channels with channels 1 and 2 there fill channel 3 | Chrome 158's measured output on a hand-built 4-channel stream of that layout equals Symphonia 0.6.1 without the fix (morph #1913); answers Viper's register row `media:vorbis-deinterleave-chrome-surface` |
| vorbis-no-panic | symphonia-codec-vorbis, `src/residue.rs` | Where that index falls past the last channel (channels 1 and 2 of three), the packet is a decode error instead of a panic, with two unit tests; nothing that did not panic changes | Chrome 158's renderer crashes on such a 3-channel stream (morph #1913); Morph never panics and rejects it with `EncodingError` |

`mp3-joint-stereo-block-types` (upstream #557) stays: Chrome 158 has it. So does
`vorbis-residue-class-bound` (the residue half of upstream #592).
