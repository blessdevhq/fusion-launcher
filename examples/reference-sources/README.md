# Reference Fusion Sources

Three self-contained, 100% legal reference repositories built on **Fusion Source v1.0** (`packages`, BLAKE3 CAS, Ed25519 signatures, and isolated clean-install verification):

| # | Directory | Category | Key Fusion Capabilities Demonstrated |
|---|---|---|---|
| 1 | [`01-portable-ai-tool`](./01-portable-ai-tool/README.md) | `ai-tool` | Domain-neutral `packages`, `program_descriptor`, dual `build_profiles` (`cpu-portable`, `gpu-presets`), optional addon layer, managed `userdata`/`models` persistence |
| 2 | [`02-steam-modpack`](./02-steam-modpack/README.md) | `modpack` | Non-destructive layering over Steam/GOG/Epic installs via `local_locator`, `writable_copy_paths`, dynamic INI `config_templates`, `workspace/saves` isolation |
| 3 | [`03-fan-pc-port-recomp`](./03-fan-pc-port-recomp/README.md) | `pc-port` | Fan PC port / recompilation shipping open runtime + optional co-op/HD pack while requiring user-owned ROM input via `user_provided` |

## Legal & Security Guarantees

- Zero copyrighted commercial games, ROMs, BIOS files, firmware, keys, or third-party binaries are shipped in this repository.
- Any local stub binaries (`test-local-base/`, `test-user-dump/`, `payload/runtime/`) are synthetic placeholders solely for offline CI and `fusion test` verification.
- Private Ed25519 signing keys (`.pem`) are never committed and are gitignored in every reference Source.

## Local Build, Test & Static Site Verification

Run from the repository root after building `fusion`:

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --bin fusion
$fusion = ".\src-tauri\target\debug\fusion.exe"

# Example: Source 1 (Portable AI Tool)
& $fusion keygen --out $env:TEMP\ref-ai.pem
& $fusion pack --recipe .\examples\reference-sources\01-portable-ai-tool\fusion.recipe.json --out $env:TEMP\dist-ai --signing-key $env:TEMP\ref-ai.pem
& $fusion test --source-dir $env:TEMP\dist-ai
& $fusion publish --source-dir $env:TEMP\dist-ai --out $env:TEMP\site-ai --public-url https://blessdevhq.github.io/fusion-ref-ai-tool/
```

For `02-steam-modpack`, pass `--local-base base-game=.\examples\reference-sources\02-steam-modpack\test-local-base` to `fusion test`.  
For `03-fan-pc-port-recomp`, pass `--user-file user-owned-rom=.\examples\reference-sources\03-fan-pc-port-recomp\test-user-dump\sample-owned.z64 --raw-path user-owned-rom=game.z64` to `fusion test`.
