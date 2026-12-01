# Classic64 Recompiled PC Port — Reference Source 3 (Fan PC Port / Recompilation)

Demonstrates a **100% legal fan PC port / static recompilation Source**:

- Ships only the open PC runtime (`recomp-runtime`, with `auto_main_executable: true`) and an optional co-op / HD asset addon (`hd-coop-pack`).
- Declares `user-owned-rom` using `"user_provided": { "archive": "raw", "instructions": "..." }`, so **`fusion pack` never includes or redistributes any ROM payload** in `dist/artifacts/`.
- Generates `recomp.toml` dynamically from display resolution/refresh rate and `{{ADDON_ENABLED:hd-coop-pack}}`.
- Keeps save data isolated under `workspace/saves`.

> **Note:** `test-user-dump/sample-owned.z64` is a minimal **synthetic CI test stub** (NOT referenced by `fusion.recipe.json`) used strictly when verifying `fusion test --user-file ...` locally. Real players select their own legally dumped ROM in Fusion Launcher.

## Pack, Test & Publish Locally

```powershell
fusion keygen --out ../pc-port.pem
fusion pack --recipe ./fusion.recipe.json --out ./dist --signing-key ../pc-port.pem
fusion test --source-dir ./dist --user-file user-owned-rom=./test-user-dump/sample-owned.z64 --raw-path user-owned-rom=game.z64
fusion publish --source-dir ./dist --out ./site --public-url https://blessdevhq.github.io/fusion-ref-pc-port/
```
