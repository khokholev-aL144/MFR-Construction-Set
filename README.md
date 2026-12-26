# MFR Construction Set

[Русский](#русский) · [English](#english)

---

## Русский

**MFR Construction Set (MFRCS)** — редактор плагинов для The Elder Scrolls III: Morrowind, написанный с нуля на замену TES Construction Set. Работает с файлами ESP и ESM для оригинального движка и OpenMW.

Редактор создавался в первую очередь для русскоязычной версии Morrowind, но **одинаково хорошо работает с русской и английской версиями игры**. Поддерживаются оригинальные мастер-файлы `Morrowind.esm`, `Tribunal.esm` и `Bloodmoon.esm`.

### Скачать

Готовый `MFRCS.exe` лежит во вкладке [Releases](../../releases). Установка не нужна: положи EXE в папку игры (рядом с `Morrowind.exe`) и запусти. Нужна 64-битная Windows.

### Возможности

- **Надёжное сохранение.** Нетронутые записи пишутся байт в байт, без пересборки. Ванильные мастер-файлы только читаются. Перед каждым сохранением делается резервная копия.
- **Знакомый интерфейс.** Окно объектов, окно рендера, обзор ячеек и формы записей устроены как в TES CS, но без его известных ошибок. Интерфейс на русском и английском.
- **3D-редактор мира.** Свой загрузчик NIF и чтение BSA, режим полёта, вставка по поверхности, групповой поворот, правка ландшафта, регионов и сеток путей, туман, привязка к сетке и углу.
- **Окно объектов.** Фильтры, регулярные выражения, режим плиток с рендерами моделей, наборы моделей, палитра объектов с сохраняемыми наборами.
- **Поиск и замена.** Поиск экземпляров, текста и мешей (в том числе по строке из BetaComment.txt), замена объектов в ячейках, списках, контейнерах и инвентарях, отчёт «Где используется».
- **Диалоги и скрипты.** Редактор диалогов с гиперссылками, свой компилятор MWScript.
- **Инструменты для плагинов.** Сравнение, очистка и слияние плагинов, обновление реф-индексов (FRMR), перенос записей между плагинами, поиск лишних записей, просмотр и восстановление удалённых объектов мастера.
- **Генератор интерьера (beta).** Собирает комнату, дом или подземелье из модульных деталей одного из 19 стилей игры (двемерские руины, пещеры, родовые гробницы, крепости, дома Хлаалу и Редорана, имперские города и форты), с обстановкой, существами и несколькими уровнями.
- **Ресурсы.** Поиск лишних и дублирующихся ресурсов, отсутствующих текстур, правка путей текстур в NIF, перезагрузка ресурсов без перезапуска. Сохранение плагина в ZIP вместе с его ресурсами.
- **Смена ID.** Новый ID ставится везде, где использовался старый: в ячейках, инвентарях, списках, диалогах и скриптах.

Подробное руководство встроено в редактор («Справка → Руководство пользователя»), его можно [читать на GitHub](USER_GUIDE_ru.md).

### Версии

Текущая версия — **4.0.0** (26.12.2026). Полная история изменений с версии 0.1.0 — в [CHANGELOG.md](CHANGELOG.md) и в редакторе: «Справка → О программе → История версий». Каждый выпуск с описанием изменений публикуется в [Releases](../../releases).

### Сборка из исходников

Редактор написан на Rust (egui/eframe, OpenGL) и собирается под target `x86_64-pc-windows-gnu`.

**Windows:** установи [Rust](https://www.rust-lang.org/tools/install) и MinGW-w64 (GCC и binutils, например из [MSYS2](https://www.msys2.org/)), добавь их в PATH, затем:

```
rustup target add x86_64-pc-windows-gnu
cargo build --target x86_64-pc-windows-gnu --release --bin MFRCS --locked
```

**Linux (кросс-компиляция):** установи `gcc-mingw-w64-x86-64` и выполни те же команды. Тесты Windows-сборки можно запускать под Wine.

Готовый файл: `target/x86_64-pc-windows-gnu/release/MFRCS.exe`.

Для новой версии добавь заметки в `hist/CHANGELOG_X.Y.Z.md` и `hist_en/CHANGELOG_X.Y.Z.md`. GitHub Actions обновит обе истории при отправке в `main`. Перед локальной сборкой выполни `python tools/gen_hist.py`.

### Как предложить изменения

1. Сделай fork репозитория и ветку под свою правку.
2. Соблюдай правила проекта:
   - нетронутые записи сохраняются байт в байт, без пересборки через JSON;
   - ванильные мастер-файлы только читаются;
   - учитываются оба движка: оригинальный Morrowind и OpenMW;
   - каждая новая строка интерфейса проходит через `tl` и переведена на русский и английский;
   - новые функции покрываются тестами.
3. Открой Pull Request. CI сам соберёт EXE, прогонит clippy и тесты. Решение о слиянии принимает автор проекта.

### Лицензия

[MIT](LICENSE) © aL.

В `vendor/` лежат сторонние библиотеки со своими лицензиями: [tes3](vendor/mfrjson/tes3/LICENSE) © Greatness7 (MIT), изменённые [egui-winit](vendor/egui-winit/) и [egui](vendor/egui/) (MIT/Apache-2.0).

В `assets/fonts/` лежат запасные шрифты Hack, Ubuntu Light, Noto Emoji и emoji-icon-font, их лицензии там же.

Morrowind и The Elder Scrolls — торговые марки ZeniMax Media Inc. Проект не связан с Bethesda Softworks и ZeniMax. Игровые файлы в репозиторий не входят.

---

## English

**MFR Construction Set (MFRCS)** is a plugin editor for The Elder Scrolls III: Morrowind, written from scratch as a replacement for the TES Construction Set. It edits ESP and ESM files for both the original engine and OpenMW.

We designed the editor primarily for the Russian version of Morrowind, but **it works equally well with the Russian and English versions of the game**. It supports the original master files `Morrowind.esm`, `Tribunal.esm` and `Bloodmoon.esm`.

### Download

Get `MFRCS.exe` from [Releases](../../releases). No installation needed: put the EXE in the game folder (next to `Morrowind.exe`) and run it. Requires 64-bit Windows.

### Features

- **Safe saving.** Untouched records are written back byte for byte. Vanilla masters are read-only. A backup is made before every save.
- **Familiar layout.** Object Window, Render Window, Cell View and record forms work like in TES CS, without its known bugs. Russian and English UI.
- **3D world editor.** Own NIF loader and BSA reader, fly mode, drop to surface, group rotation, landscape, region and path grid editing, fog, grid and angle snapping.
- **Object Window.** Filters, regular expressions, tile view with model renders, model sets, an object palette with saved sets.
- **Search and replace.** Find references, text and meshes (including a BetaComment.txt line), replace objects in cells, leveled lists, containers and inventories, Use Info report.
- **Dialogue and scripts.** Dialogue editor with hyperlinks, own MWScript compiler.
- **Plugin tools.** Compare, clean and merge plugins, update reference indices (FRMR), move records between plugins, find unused records, view and restore deleted master objects.
- **Interior Generator (beta).** Builds a room, a house or a dungeon from the modular pieces of one of 19 game styles (Dwemer ruins, caves, ancestral tombs, strongholds, Hlaalu and Redoran houses, Imperial towns and forts), with furnishing, creatures and several levels.
- **Resources.** Find unused and duplicate resources and missing textures, edit texture paths in NIF files, reload resources without restarting. Save a plugin as a ZIP together with its resources.
- **Changing an ID.** The new ID is set everywhere the old one was used: cells, inventories, leveled lists, dialogue and scripts.

The full user guide is built into the editor (Help → User Guide); [read it on GitHub](USER_GUIDE_en.md).

### Versions

Current version: **4.0.0** (2026-12-26). The full history since 0.1.0 is in [CHANGELOG_en.md](CHANGELOG_en.md) and in the editor under Help → About → Version history. Every release with its notes is published in [Releases](../../releases).

### Building from source

Written in Rust (egui/eframe, OpenGL), built for the `x86_64-pc-windows-gnu` target.

**Windows:** install [Rust](https://www.rust-lang.org/tools/install) and MinGW-w64 (GCC and binutils, for example from [MSYS2](https://www.msys2.org/)), put them on PATH, then:

```
rustup target add x86_64-pc-windows-gnu
cargo build --target x86_64-pc-windows-gnu --release --bin MFRCS --locked
```

**Linux (cross-compiling):** install `gcc-mingw-w64-x86-64` and run the same commands. Tests of the Windows build can run under Wine.

Output: `target/x86_64-pc-windows-gnu/release/MFRCS.exe`.

For each version, add notes to `hist/CHANGELOG_X.Y.Z.md` and `hist_en/CHANGELOG_X.Y.Z.md`. GitHub Actions updates both changelogs on pushes to `main`. Run `python tools/gen_hist.py` before building locally.

### Contributing

1. Fork the repository and create a branch for your change.
2. Follow the project rules:
   - untouched records are saved byte for byte, never rebuilt through JSON;
   - vanilla masters are only read;
   - both engines are considered: original Morrowind and OpenMW;
   - every new UI string goes through `tl` and has Russian and English text;
   - new features come with tests.
3. Open a Pull Request. CI builds the EXE and runs clippy and the tests. The project author decides what gets merged.

### License

[MIT](LICENSE) © aL.

`vendor/` contains third-party code under its own licenses: [tes3](vendor/mfrjson/tes3/LICENSE) © Greatness7 (MIT) and modified [egui-winit](vendor/egui-winit/) and [egui](vendor/egui/) (MIT/Apache-2.0).

`assets/fonts/` contains the fallback fonts Hack, Ubuntu Light, Noto Emoji and emoji-icon-font with their licenses.

Morrowind and The Elder Scrolls are trademarks of ZeniMax Media Inc. This project is not affiliated with Bethesda Softworks or ZeniMax. No game files are included.
