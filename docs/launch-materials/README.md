# Launch copy · Тексты для запуска

Draft copy for the owner. Publish download links only after the [Windows release checklist](../release-checklist.md) is closed. Use Fusion-owned art only.

## English

**Short description:** Fusion is an open Windows launcher and authoring tool for layered builds. Connect a Fusion Source, supply any required files from your own game installation, and install the published mod or fan build separately from the original game. Authors can prepare Sources in Fusion Studio or with the `fusion` CLI.

**Download page:** Download the tested Windows x64 installer from [official GitHub Releases](https://github.com/blessdevhq/fusion-launcher/releases). Read the release notes and check the installer name and version before running it. The installer does not come with games. Ask the author of your build for a Source URL, supported game version, and required local inputs. If Windows warns about the installer, do not instruct users to bypass the warning; check the release's signing status and provenance first.

**FAQ**

- **What is a Source?** An index and package manifests describing what goes into a build, what is downloaded, and what the player must provide. Each author can host their own Source.
- **Does Fusion ship games? Is every mod legal?** Fusion does not distribute commercial games, ROMs, BIOS, firmware, or keys. Bring files you are entitled to use. Authors must have permission to distribute each file they publish; Fusion does not license third-party content or guarantee that a mod is lawful.
- **What does trust mean?** Signatures and hashes help verify where files came from and whether they changed, not whether the software is safe. Approve executable files only if you trust the publisher and have checked the exact BLAKE3 digest. Fusion is not a sandbox or a malware scanner.
- **How do I become an author?** Start with the [author quickstart](../authoring-quickstart.md). Test with a clean library before sharing a link; disclose the base game versions and files players need.

## Русский

**Короткое описание:** Fusion — открытый лаунчер и инструмент автора слоёных сборок для Windows. Подключите Fusion Source, укажите нужные файлы из своей игры и установите мод или фанатскую сборку отдельно от оригинала. Авторы могут подготовить Source в Fusion Studio или через `fusion` CLI.

**Страница загрузки:** скачайте проверенный установщик для Windows x64 из [официальных релизов на GitHub](https://github.com/blessdevhq/fusion-launcher/releases). Сверьте имя и версию файла с заметками к релизу. В комплекте нет игр. Адрес Source, поддерживаемые версии игры и требования к локальным файлам уточняйте у автора сборки. Если Windows предупреждает о риске, сначала проверьте подпись и происхождение установщика, а не обходите предупреждение.

**FAQ**

- **Что такое Source?** Индекс и манифесты, описывающие состав сборки, загрузки и файлы, которые предоставляет игрок. Автор сам выбирает хостинг.
- **Почему Fusion не раздаёт игры?** Мы не распространяем коммерческие игры, ROM, BIOS, прошивки и ключи. Игрок использует файлы, на которые у него есть права; автор публикует только то, что вправе распространять. Это не юридическая гарантия для любой сторонней сборки.
- **Что означает «доверять файлу»?** Подпись и хеш помогают проверить происхождение и отсутствие изменений, но не безопасность программы. Доверяйте исполняемому файлу только после проверки точного BLAKE3 и издателя. Fusion не песочница и не антивирус.
- **Как стать автором?** Начните с [руководства](../authoring-quickstart.md#русский). Перед публикацией протестируйте чистую установку и перечислите поддерживаемые версии игры и необходимые локальные файлы.
