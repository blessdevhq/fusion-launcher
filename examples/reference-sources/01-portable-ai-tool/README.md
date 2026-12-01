# Local Whisper Studio — Reference Source 1 (Portable Non-Game / AI Tool)

Demonstrates a domain-neutral Fusion Source v1.0 repository (`packages`, `metadata`, `config_templates`, `persistence.data_paths`) for a portable non-game / AI utility:

- **Optional addon layer** (`prompt-presets`) toggleable before installation/launch.
- **Declarative INI configuration template** (`config/studio.ini`) rendered from active addon selections.
- **Persistent directories** (`workspace/userdata`, `workspace/models`) isolated outside replaceable CAS workspace snapshots.
- **Synthetic test payloads** under `payload/` solely for offline packaging and verification.

## Pack, Test & Publish Locally

```powershell
fusion keygen --out ../ai-tool.pem
fusion pack --recipe ./fusion.recipe.json --out ./dist --signing-key ../ai-tool.pem
fusion test --source-dir ./dist
fusion publish --source-dir ./dist --out ./site --public-url https://blessdevhq.github.io/fusion-ref-ai-tool/
```
