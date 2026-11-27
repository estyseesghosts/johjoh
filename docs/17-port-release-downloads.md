# Runtime downloads (fresh, every install)

Johjoh does **not** bundle Kohjoh/Sinjoh `.3dsx` files. Every install resolves
the current stable release on GitHub and downloads its exact asset again, even
when a verified copy is already cached. This is a product invariant, not an
option: there is no `--port-release`, no bundled fallback, no `--app-3dsx`
override and no offline install path. A network or release failure is a clear
error with an unchanged destination.

## Exact selection

| Game | Repository | Asset |
| --- | --- | --- |
| HeartGold | `estyseesghosts/kohjoh` | `kohjoh-gold.3dsx` |
| SoulSilver | `estyseesghosts/kohjoh` | `kohjoh-silver.3dsx` |
| Platinum | `estyseesghosts/sinjoh` | `sinjoh-platinum.3dsx` |

Selection is by exact name. `-dbg.3dsx` builds and upstream `.cia` assets are
never substitutes. Draft and prerelease releases are rejected. `johjoh-release`
parses the Releases API and `johjoh-core::release` calls the client with
`refresh: true, offline: false`, so the cache check is skipped and bytes are
fetched from the network for every planned app.

## Verification

Every download streams to a sibling `.part` file and is checked against:

- the asset size from the release metadata and `Content-Length`;
- GitHub's `digest` when present, otherwise the release's `SHA256SUMS` entry,
  otherwise a locally computed digest recorded as such in provenance;
- the `3DSX` magic number.

Only a fully verified download atomically replaces the cached copy. A
cancelled or failed transfer deletes the temporary file and leaves any
previous cache entry untouched. Cancellation aborts the network read through
the progress callback and leaves the destination unchanged.

## Provenance

`johjoh-build.json` records, for every app, `app_source` with
`kind: "latest-release"`, repository, tag, URL and digest source, plus the
SHA-256 and version. There is no `bundled` or `local` provenance any more.

## Diagnostics and cache

```sh
johjoh release latest                         # network read only
johjoh release fetch --game platinum          # cache management / diagnostic
johjoh release fetch --game platinum --offline
```

These commands maintain the per-user cache (`JOHJOH_CACHE` overrides its
location) and are useful for troubleshooting or offline inspection. They are
**diagnostics only**: `build` ignores cached bytes entirely. `JOHJOH_GITHUB_API`
overrides the API base for tests and mirrors. Release failures exit with code
12. The asset-tools archive is fetched only by `release fetch --with-tools`;
Johjoh's own packer does not use it.
