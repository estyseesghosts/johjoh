# Rust workspace architecture, contracts and execution model

This document describes the durable architecture. The current product contract
is `docs/20-appliance-ui.md`; modes and partial builds described in older
design notes are intentionally gone.

## Cargo workspace

```text
johjoh/
  Cargo.toml, Cargo.lock, rust-toolchain.toml
  crates/
    johjoh-rom/          NDS header, FNT/FAT, overlay tables, NARC
    johjoh-pak/          PLATPAK v1 streaming writer + reader
    johjoh-art/          NDS banner, title-scene compositor, CGFX
    johjoh-ctr/          SMDH, external tool runner, CIA inspector
    johjoh-profiles/     fixed edition contracts + bundle manifest
    johjoh-release/      fresh GitHub release resolution and download
    johjoh-core/         orchestration, progress, atomic commit, validation
    johjoh-cli/          headless CLI (clap)
    johjoh-gui/          GPUI + Silvestris UI and app-owned artwork
  bundled/
    manifests/           versions, hashes, ROM support
    native/              target-specific makerom + bannertool + licences
    game/                forwarder ELF/RSF templates only
    banner/              banner audio
  tests/                 synthetic fixtures only
  tools/                 developer parity and staging scripts
  docs/
```

There is no bundled runtime `.3dsx` and no programmer art. The installer
downloads the current stable release on every install and only ships the
forwarder template it personalizes with ROM-derived art. `johjoh-gui` is the
only crate depending on GPUI/Silvestris; core and CLI stay headless.

## Shared domain types

```rust
pub enum Game { HeartGold, SoulSilver, Platinum }

pub struct VerifiedRom {
    pub path: PathBuf, pub game: Game, pub sha1: [u8; 20], pub length: u64, ...
}

// The only build input that represents product decisions.
pub struct BuildRequest {
    pub roms: Vec<PathBuf>,           // one to three verified ROMs
    pub destination: PathBuf,         // SD-root tree always
    pub overwrite_generated: bool,    // explicit consent, not persisted
    pub title_image: Option<PathBuf>, // developer CLI diagnostic only
    pub dry_run: bool,
}

pub enum Stage {
    VerifyRom, ParseNitroFs, WritePak, VerifyPak, ReadBanner,
    ComposeTitle, WriteSmdh, AssembleCia, InspectCia, StageApp,
    FetchRelease, Commit, Done,
}

pub struct Event { pub game: Option<Game>, pub stage: Stage,
                   pub done: u64, pub total: Option<u64>, pub note: String }
```

There are no `ArtMode`, `PackageKind`, `Layout` or release-policy types. A plan
always contains `.pak`, manifest, freshly downloaded `.3dsx`, forwarder CIA and
`johjoh-build.json`. `AppOrigin` always records `latest-release` provenance
(repository, tag, URL, digest source, SHA-256, version).

Avoid status events for every tiny file; batch progress for UI responsiveness.
Worker outputs are structured results or errors, not parsed print statements.
Native process stderr is captured as diagnostics mapped to explicit stages.

## Build state machine

```text
Plan(verify) -> Stage(private dir) -> Verify(read-back) -> Commit(journal) -> Done
                       |                   |                  |
                       +--------- Cancel / failure -----------+--> rollback
```

- `plan` verifies each ROM by hash allowlist, fixes output paths under the
  SD root, refuses source-ROM aliases, symlinks/junctions and save-like paths,
  and reports conflicts that require explicit overwrite consent.
- Every output is staged in a private directory inside the destination
  (same filesystem) and read-back verified before commit.
- A cancellation or failure before commit leaves the destination untouched;
  a failure during commit rolls back files already moved.
- Files already present with identical bytes are left untouched. Only differing
  Johjoh-owned files are replaced, and only with consent. Saves and unrelated
  files are never touched.
- `johjoh-build.json` merges with earlier Johjoh records so other games on the
  same card survive; it stores no ROM bytes.

## Key boundaries

- `TitleComposer` takes verified ROM-backed data only. It never reads downloaded
  screenshots or cached Nintendo art.
- `CiaAssembler` uses only hash-verified bundled tools and forwarder templates.
- `johjoh-release` verifies exact asset name, size, digest and `3DSX` magic;
  the install path forces a fresh download. The cache is diagnostic-only.
- `inspect::describe` carries the decoded 32×32 banner icon to the GUI in an
  in-memory, `#[serde(skip_serializing)]` field. JSON inspection never emits
  ROM-derived pixels.

## Security and performance

- Bounded `Read + Seek` over untrusted ROM structures, checked arithmetic and
  allocation caps; stream `.pak` in 1 MiB chunks.
- Subprocess paths come from the verified manifest; argument vectors only,
  never a shell; private ASCII working directory; timeout and kill/reap.
- NN-scaled ROM icons stay in process memory: no temporary PNG, no artifact
  committed to the repository, never shown before hash verification.
- All long work happens off the GPUI render thread over a bounded channel;
  cancellation reaches downloads, writers and child processes.

## Dependency discipline

Lock every git revision (GPUI and Silvestris) in `Cargo.toml`/`Cargo.lock`;
never depend on a moving branch. Keep GUI logic out of core/CLI and keep
ROM-derived art generation independent of GPUI state. Do not broaden the
supported ROM set without exact parity evidence.
