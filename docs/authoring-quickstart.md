# First Fusion Source · Первый Fusion Source

[English](#english) · [Русский](#русский) · [CLI reference](fusion-cli.md)

## English

1. For a local preview, build `fusion` on Windows from the project root: `cargo build --locked -p fusion-launcher --bin fusion`. The CLI is `target/debug/fusion.exe`. Use a current Launcher build with Studio; don't assume an older public installer has Studio.
2. Run `fusion init` and replace the recipe's example identities, paths and `base_url` with your own. For a local game, use `--template steam-layer` or copy the [local game + mod template](../examples/templates/local-game-mod/README.md). `init` scaffolds files; it does not fetch or build a game. Keep your base installation and reference files private, and package only content you have permission to distribute.
3. Use `fusion keygen` once. Store the Ed25519 private PEM at the path you passed, **outside both project and output**, with restricted permissions and an encrypted offline backup. Keep the public key and Source ID in your release records. Reuse the same key for future releases; changing it is not a seamless update for existing users. Never send the PEM to players or post it in GitHub issues, archives, Pages, or repository history.
4. Pack, test with an isolated library, and stage the Pages site. Check `allPassed` in `test` and `signatureVerified` in `publish`. Install the staging Source in a clean Launcher library and actually run it; installation verification alone does not run the package.
5. Publish **only** the files in `site/` (including `.nojekyll`) to your Pages deployment. `fusion publish` stages files locally; it does not upload them. Configure Pages for the branch/folder or Actions artifact you actually deploy. If using GitHub Releases for a payload, publish only the redistributable asset there, pin its exact tag/file/hash with `fusion pin-github`, and keep the signed index and manifests on HTTPS Pages. The generated CI scaffold needs a CLI on the runner and suitable clean-install inputs; don't put private installations in CI to satisfy it.
6. Open the deployed `source-index.json` URL in Settings → Sources, verify the preview/identity, and install with a clean player profile. Share the `deepLinkUrl` from `fusion publish` only after testing cold and warm Windows startup with that URL. Give players the HTTPS index as a fallback. Do not share package preset links until that action has been tested in the release you distribute.

## Shared Windows example

Run from the Fusion repository root. For an existing project use the [template README](../examples/templates/local-game-mod/README.md) for additional inputs. Replace `OWNER/REPO`, and set the final `base_url` in `fusion.recipe.json` **before** packing. Add `game.exe` from a private reference install and put only your own mod assets in `mod-files/`.

```powershell
$fusion = (Resolve-Path .\target\debug\fusion.exe).Path
$project = Join-Path $HOME 'my-mod-source'
$keyDir = Join-Path $HOME 'FusionKeys'
New-Item -ItemType Directory -Force $keyDir | Out-Null
$key = Join-Path $keyDir 'my-mod-source.pem'
& $fusion init --dir $project --id my-mod --template steam-layer
if ($LASTEXITCODE -ne 0) { throw 'init failed' }
# Edit recipe; populate steam-reference/ and mod-files/ locally before continuing.
# First release only: if the key already exists, reuse it instead of generating a new key.
& $fusion keygen --out $key
if ($LASTEXITCODE -ne 0) { throw 'keygen failed' }
& $fusion pack --recipe "$project/fusion.recipe.json" --out "$project/dist" --signing-key $key
if ($LASTEXITCODE -ne 0) { throw 'pack failed' }
& $fusion test --source-dir "$project/dist" --local-base "base-game=$project/steam-reference"
if ($LASTEXITCODE -ne 0) { throw 'test failed' }
& $fusion publish --source-dir "$project/dist" --out "$project/site" --public-url 'https://OWNER.github.io/REPO/'
if ($LASTEXITCODE -ne 0) { throw 'publish staging failed' }
```

Do not commit `steam-reference/`, signing keys or other private inputs. Store them beside, not in, the publication repo. The generated `.gitignore` is not a license or payload audit.

**Studio:** open Studio in the desktop app. Use the advanced Init, Keygen, Pack, Test and Publish panels for an explicit recipe, or the guided wizard for a new project. Review the output and displayed key path before building. The wizard suggests `<volume>:\FusionKeys\<id>.pem` on Windows; use a private directory outside the project and back this key up. Stage locally first; direct GitHub Pages deployment requires the right account/repository and permission to change that repo. Before telling players to install, test the exact hosted index and final Launcher build.

## Русский

1. Соберите CLI из корня Fusion: `cargo build --locked -p fusion-launcher --bin fusion`. Файл — `target/debug/fusion.exe`. Для Studio используйте desktop-сборку с режимом автора: ранее выпущенный установщик может его не содержать.
2. Запустите `init` из примера выше или скопируйте [шаблон локальной игры + мод](../examples/templates/local-game-mod/README.md). Замените примерные идентификаторы, пути и `base_url` на свои. `init` создаёт проект, а не скачивает игру. База и другие приватные исходники остаются локальными; публикуйте только файлы с разрешением на распространение.
3. Один раз выполните `keygen`. PEM Ed25519 лежит по пути `--out`; храните его **вне проекта и выходного каталога** с ограниченными правами и зашифрованной офлайн-копией. Зафиксируйте публичный ключ и ID Source. Для обновлений используйте прежний ключ: новый не пройдёт проверку доверия существующих подписчиков автоматически. Не отправляйте PEM игрокам и не загружайте его в GitHub или Pages.
4. Выполните `pack` → `test` → `publish` по примеру. Перед продолжением проверьте `allPassed` и `signatureVerified`. `test` проверяет чистую установку, а не запуск: откройте Source в отдельной библиотеке Launcher и проверьте реальный запуск.
5. `publish` **подготавливает** локальный `site/`, но сам не загружает файлы. Опубликуйте только содержимое `site/` (включая `.nojekyll`) в GitHub Pages. GitHub Releases подходят для разрешённых к распространению архивов: закрепите тег, файл и хеш через `pin-github`, а подписанный индекс и манифесты оставьте на HTTPS. Сгенерированному workflow нужны CLI и входы чистого теста; не загружайте частную игру в CI.
6. Откройте HTTPS-индекс через Настройки → Sources, проверьте предпросмотр и установку в чистом профиле. Делитесь `deepLinkUrl` (`fusion://source/add?url=...`) **после** прогона холодного старта и уже открытого окна на распространяемой версии. Дайте также прямой HTTPS-адрес индекса: это запасной путь. Не обещайте работу ссылок `preset`, если не проверили их.

**Studio:** откройте «Студия» в desktop-приложении. Для нового проекта используйте мастер, для явного рецепта — панели Init, Keygen, Pack, Test и Publish. Проверьте отдельно каталог проекта, выход и путь ключа: на Windows мастер обычно предлагает `<том>:\FusionKeys\<id>.pem`. Храните PEM в приватном каталоге и сделайте резервную копию. Сначала соберите локальный сайт; публикация прямо из Studio требует доступа к целевому репозиторию. Готовность подтверждает приёмка с реально опубликованным индексом и чистой установкой игрока.
