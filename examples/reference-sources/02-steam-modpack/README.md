# Classic RPG Community Modpack — Reference Source 2 (Steam/GOG/Epic Layered Modpack)

Demonstrates a **100% legal, non-destructive modpack** layered on top of a player's own Steam/GOG/Epic installation:

- **`local_locator` base layer** (`base-game`): references `store: "steam"` / `path_hints` without ever copying or redistributing base game files.
- **Writable config isolation**: `writable_copy_paths: ["config/user.ini"]` guarantees mutable user files are copied physically instead of mutating CAS hardlinks.
- **Modular mod + optional translation layers**: `community-fixes` (`mod`) + `hd-ui-translation` (`addon`, toggleable).
- **Dynamic INI generation**: `config_templates` renders `config/modloader.ini` using host display dimensions and enabled addon state.
- **Save isolation**: `persistence.data_paths: ["workspace/saves"]`.

> **Note:** `test-local-base/` is a minimal **synthetic CI/dry-run placeholder stub** containing no copyrighted files. In real usage, Fusion locates the player's own Steam/GOG/Epic installation folder on disk.

## Pack, Test & Publish Locally

```powershell
fusion keygen --out ../steam-modpack.pem
fusion pack --recipe ./fusion.recipe.json --out ./dist --signing-key ../steam-modpack.pem
fusion test --source-dir ./dist --local-base base-game=./test-local-base
fusion publish --source-dir ./dist --out ./site --public-url https://blessdevhq.github.io/fusion-ref-steam-modpack/
```
