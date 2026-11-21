# Port release downloads (issue #3)

Default: johjoh stages the `.3dsx` it ships with (offline, reproducible).

Opt in to the newest stable Kohjoh/Sinjoh release:

- CLI: `johjoh build ... --port-release latest [--refresh-releases] [--offline]`
- GUI: "Download the latest Kohjoh/Sinjoh release" checkbox.
- `johjoh release latest` / `johjoh release fetch [--game G] [--refresh] [--offline] [--with-tools]`
- Manual input: `--app-3dsx GAME=PATH` (wins over everything).

Exact asset per game (`kohjoh-gold.3dsx`, `kohjoh-silver.3dsx`, `sinjoh-platinum.3dsx`);
`-dbg` and `.cia` assets are never chosen. Downloads are checked against GitHub's
`digest` or the release's `SHA256SUMS`, size and 3DSX magic, written atomically
to the per-user cache (`JOHJOH_CACHE` overrides), and reused afterwards.
`JOHJOH_GITHUB_API` overrides the API base. No token needed; failures use exit
code 12. The asset-tools archive is only fetched with `--with-tools`; johjoh's
own packer does not use it. `johjoh-build.json` records `app_source`.
