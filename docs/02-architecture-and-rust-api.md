# Rust workspace architecture, contracts and execution model

## Cargo workspace

```text
gamepack/
  Cargo.toml
  Cargo.lock
  rust-toolchain.toml
  crates/
    gamepack-rom/          NDS header, FNT/FAT, overlay tables, NARC
    gamepack-pak/          PLATPAK v1 streaming pack writer + reader
    gamepack-art/          NDS banner, NCGR/NCLR/NSCR/NSBMD, scene compositor
    gamepack-ctr/          SMDH, icon tiles, external 3DS tool runner, inspectors
    gamepack-profiles/     versioned manifest, 3 supported game editions
    gamepack-core/         orchestration, progress, atomic stages, validation
    gamepack-cli/          CLI interface (clap)
    gamepack-gui/          GPUI + Silvestris UI
  bundled/
    templates/             redistributable generic art, RSFs
    manifests/             versions, hashes, ROM support
    native/                target-specific makerom + bannertool + licenses
    game/                  verified forwarder ELFs + release 3DSX
  tests/                   synthetic fixtures only
  tools/                   developer parity and local-reference scripts
  docs/
```

Where licensing/sourcing makes static linking inappropriate, bundle the target's portable native binaries as resources installed alongside the app. In Rust code, use `include_bytes!` only for small redistributable resources; don't embed large proprietary data or unnecessary megabytes of executable payloads into the GUI.

## Shared domain types (proposed, not existing)

```rust
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub enum Game { HeartGold, SoulSilver, Platinum }

pub enum ArtMode { OriginalFromRom, ProgrammerArt }
pub enum PackageKind { CiaOnly, GameDataOnly, FullSdBundle }

pub struct VerifiedRom {
    pub path: PathBuf,
    pub game: Game,
    pub revision: RomRevision,
    pub sha1: [u8; 20],
    pub length: u64,
    pub banner_offset: u32,
}

pub struct BuildRequest {
    pub roms: Vec<PathBuf>, // empty only for generic CIA-only builds
    pub game_without_rom: Option<Game>,
    pub artwork: ArtMode,
    pub kind: PackageKind,
    pub destination: PathBuf,
    pub language_override: Option<Locale>,
    pub replace_generated: ReplacePolicy,
}

pub enum Stage {
    VerifyRom, ParseNitroFs, WritePak, ReadBanner,
    DecodeTitleResources, ComposeTitleFrame, WriteSmdh,
    MakeBanner, AssembleCia, InspectOutputs, PublishOutputs,
}

pub struct ProgressEvent {
    pub job_id: Uuid,
    pub game: Game,
    pub stage: Stage,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub note: String,
}
```

Avoid status events for every tiny file; batch progress for UI responsiveness. All worker outputs should be structured results or errors, not text parsing of print statements. Native process stderr is captured as diagnostics and mapped to explicit failure stages.

## Build state machine

```text
Pending -> Validating -> Planning -> Staging -> FinalValidating -> Committing -> Completed
                  |           |              |               |
                  +-----------+--------------+---------------+--> Failed
                                    |
                                    +--------------------------------> Cancelled
```

- `plan` resolves profiles, locks source-file identity/size, compares target paths, computes disk needs and outputs an immutable `BuildPlan`.
- Every stage produces files **inside a private temporary directory on the same destination filesystem when feasible**.
- Verification occurs **before commit**. An incomplete `.pak`, missing `3dsx`, unsupported title image, missing binaries or failing makerom leaves the previous destination untouched.
- Cancel is supported between file reads, streaming writes and subprocess stages; terminate spawned subprocess and wait/reap it before cleaning.
- For direct SD-card output, use per-file temp writes and a journal/manifest to support safe restart if atomic whole-directory replacement is impossible; never delete user's unrelated files.
- Compute and retain SHA-256 of generated outputs, input SHA-1, profile version, tool versions and source build manifest in `gamepack-build.json` (private, no ROM bytes).

## Key trait boundaries

```rust
pub trait RomReader {
    fn inspect(&self, path: &Path) -> Result<VerifiedRom, RomError>;
    fn entries(&self, rom: &VerifiedRom) -> Result<Vec<SourceEntry>, RomError>;
}

pub trait TitleComposer {
    fn render_static(&self, rom: &VerifiedRom, recipe: &SceneRecipe)
        -> Result<ComposedScene, ArtError>;
}

pub trait CiaAssembler {
    fn build(&self, inputs: &ForwarderInputs, target: &Path)
        -> Result<CiaReport, CiaError>;
}

pub trait PackageVerifier {
    fn verify(&self, plan: &BuildPlan, staging_root: &Path)
        -> Result<VerificationReport, VerifyError>;
}
```

`TitleComposer` takes ROM-backed references only. It must not read downloaded stock screenshots, cached user-specific Nintendo art, or source-tree asset blobs. The composition code should be covered by synthetic NARC/3D test data in public CI and local verified-ROM tests on a machine with legitimate dumps.

## Scene data types

```rust
pub struct ComposedScene {
    pub upper_screen_rgba8: ImageBuffer<Rgba<u8>, Vec<u8>>, // 256x192
    pub banner_rgba8: ImageBuffer<Rgba<u8>, Vec<u8>>,       // 256x128
    pub selected_frame: u32,
    pub scene_recipe_version: u32,
    pub layers: Vec<LayerAudit>,
}

pub struct LayerAudit {
    pub source_narc_member: u32,
    pub kind: LayerKind,
    pub bounds: Rect,
    pub blend: BlendMode,
}
```

Keep unscaled native 256x192 scene and cropped 256x128 output separately. Export optional local debug images in `--debug-art` only to an explicit, nontracked directory (warn that they contain copyrighted material).

## Security and performance interfaces

- `Read + Seek` on ROM file and bounded subregion readers: no unbounded `.read_to_end()` for 128 MiB ROMs or arbitrarily sized NARC blocks.
- Validate offset arithmetic (`checked_add`, `checked_mul`) and allocation caps before reading untrusted external data.
- Stream `.pak` 1 MiB chunks; avoid loading all ROM or `.pak` into memory. `image` buffers of 256x192 / 256x128 are tiny.
- Constrain subprocess paths to bundled binaries found via verified application-resource manifest; no shell-string invocation; pass argument vectors.
- Use process/thread isolation for longer working tasks. GPUI state updates only on its main context, with bounded channels for progress.

## Avoid premature dependencies

- Do not introduce a full emulator or graphics runtime in the core. Implement only title-scene features actually required by the three games, with extension points.
- No GUI logic inside CLI/core. The GUI may use Silvestris control components, but original game art generation cannot depend on GPUI rendering state.
- Do not broaden the game version matrix until current US versions are tested. Locale support is metadata locale, not arbitrary new ROM region support.
- Lock dependency SHAs (especially GPUI/Silvestris) before release; never depend on floating `main` or `master`.
