# Parity baseline (hashes only)

This file records what johjoh's output was checked against and the result.
It contains hashes only. No ROM, PAK, CIA, SMDH, banner or extracted art is
kept in this repository; the oracle files live outside it.

Checked on 2026-11-21 with johjoh 0.1.0, makerom v0.18.4 and bannertool 1.2.0.

## Input ROMs

| Game | ROM SHA-1 |
| --- | --- |
| HeartGold (USA) | `4fcded0e2713dc03929845de631d0932ea2b5a37` |
| SoulSilver (USA) | `f8dc38ea20c17541a43b58c5e6d18c1732c7e582` |
| Platinum (USA) Rev 1 | `0862ec35b24de5c7e2dcb88c9eea0873110d755c` |

`johjoh-profiles` holds the authoritative allowlist; if this table and the
profile ever disagree, the profile wins. Platinum Rev 0 is on the allowlist
but has not been checked against the Python oracle.

## PAK and manifest: byte-identical to the Python builders

The oracles were made with each port's own Python packer from the same ROMs:
kohjoh's `tools/rompack/prepare.py` for HeartGold and SoulSilver, and
sinjoh's `builder/pack.py` for Platinum.

| Output | SHA-256 | johjoh |
| --- | --- | --- |
| `heartgold.pak` | `91ba75cf07f2952c7b4def8b45ba7334ea5d50082dc719e100b98518f9846118` | identical |
| `heartgold.manifest.json` | `3c6d5d4cfd2e67e358cbf7c96a37a8387febb23012a6eb8bf1e66b88b273537f` | identical |
| `soulsilver.pak` | `a46a74c3d21d64f3a808640f835daf68da25c0cc1ee5c7cde3fae313a59fa1a0` | identical |
| `soulsilver.manifest.json` | `ade332b47c57c21fdf3c3430e727e563f21aa69f902d771bd91f36ac171fa016` | identical |
| `platinum.pak` | `4c68874b18f4af4ca47ebda5e8fe04696d76999121786413733c653bbf884db0` | identical |
| `platinum.manifest.json` | `3780eabb89c80eeba87f266d3dcb7e23c16ca1a69cc9501200cdcb98bb2990e7` | identical |

Checked two ways: `cargo run --release -p johjoh-pak --example parity`
against the oracle files, and an end-to-end `johjoh build --sd-root` from all
three ROMs. (The historical `--kind full --art programmer` variant no longer
exists; PAK parity is unaffected.)

## Forwarder CIA sections (historical programmer-art comparison)

These were compared with the CIAs the ports actually released: kohjoh
v0.0.5 (`kohjoh-gold.cia`, `kohjoh-silver.cia`) and sinjoh v0.0.2
(`sinjoh-platinum.cia`). The two sides can never be byte-identical as whole
files, because makerom writes different ticket and signature bytes on every
run (about 600 bytes in the header area). The comparison is therefore of
each ExeFS section plus the CIA meta icon.

| CIA | Section | SHA-256 | Release |
| --- | --- | --- | --- |
| kohjoh-gold | icon (SMDH) | `dca6e341b1e129ff9e86a4136e7bdbf1100bb1cfb5c2e07cf48d059a6203c526` | identical |
| kohjoh-gold | banner | `8fa77d9561aa2719700145cc42e7a87e539744de962b14dd91fe608494d5ebe5` | identical |
| kohjoh-gold | .code | `88681b5f44792b5590bd04d4acebd250a8d1fe6bd2d7f627f818db03908520f5` | identical |
| kohjoh-silver | icon (SMDH) | `ab9187c4a1c3b2b9a19aa5e1e527699c01ec1e7b8ba6e60b7fe07a03e0e50ce1` | identical |
| kohjoh-silver | banner | `a0fcf8356112b4a1fdb33f8343da51a56fcd17fb72ebef306ead7ba14d784116` | identical |
| kohjoh-silver | .code | `2fc7cced6cdcd0b11c8da365462eb469f490bc3b73040bbf62d910e70ab5f83e` | identical |
| sinjoh-platinum | icon (SMDH) | `777c30bb29e21e71698f7847a9ad658f7abac818cee7c33605918d12fcf1e882` | identical |
| sinjoh-platinum | banner | `50131ebaf212b01cb76466d3e494dbe3fa4d0fbc80c7b33a9092f99d2136c83d` | identical |
| sinjoh-platinum | .code | `3e0e0c007be574d1fd04727a55f0f2d138e32f4211bb1ca9a6a34b79d2ddd4e1` | **differs**: release has `412b9ef2d45badc5f6d29a24064dafe2c567cfa742e67c420f56952237e48099` |

The title ID, product code, CIA version, logo, ExeFS layout and missing
RomFS also match the releases for all three. The SMDH section is johjoh's
own native writer, and it matches bannertool's output exactly.

### Known difference: the Platinum forwarder ELF

sinjoh's release CI built `sinjoh-forwarder.elf` inside
`devkitpro/devkitarm:latest` and did not publish the ELF. The bundled ELF is
a local build of the same source: `tools/forwarder` is unchanged between
v0.0.2 and now. Because the devkitARM version is different, the `.code` bytes
differ. Byte parity with the release would need either sinjoh's CI to publish
its forwarder ELF or a pinned devkitARM image.

## Not yet verified

- Installing and launching these CIAs on hardware.
- Original-art CIAs on hardware. The title-scene renderer works (`docs/18`), but its output has not been compared against reference captures or viewed on a HOME Menu.
- Platinum Rev 0 PAK parity.
