[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — 128-битный бинарный язык программирования для ИИ-агентов

**Pmd — бинарный язык программирования, созданный для того, чтобы ИИ-агенты писали, проверяли и запускали код.** Программы представляют собой графы фиксированных 16-байтных кадров инструкций. Статический верификатор до запуска проверяет структуру, границы, типы, ограничения вызовов и выданные возможности, а символьная форма ассемблера (`.pds`) делает программы читаемыми и для людей, и для агентов.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Основные возможности

- 112 опкодов, единый фиксированный формат кадров (`.pd`, бинарный формат версии 1.2), проверка до запуска
- Нативный AOT-компилятор с полным покрытием Linux x86_64 и AArch64, генерация векторного SIMD-кода
- Pmd Web: HTTP/1.1-сервер, обработчики которого пишутся на самом Pmd
- Пользовательская среда выполнения AWS Lambda, менеджер пакетов, серверы MCP и LSP, форматтер и покадровый отладчик
- **Расширения для ИИ-агентов** — плагин Claude Code + собственный маркетплейс (`claude plugin marketplace add PMD-Lang/pmd`), плагин/скилл Codex, правила Cursor, расширение VS Code (`.vsix`, с LSP-клиентом и MCP-провайдером), расширение Gemini CLI, правила Cline и переносимый скилл `skills/pmd/`; конфигурация MCP всегда `command: "pmd"` + `args: ["mcp"]`, инструменты несут annotations, отличающие анализ только для чтения от выполнения. Руководство: `docs/AGENT_EXTENSIONS.md`.
- Без внешних крейтов; для сборки нужен только Cargo
- **Расширенное слияние SIMD-операторов** — нативные векторные цепочки со слиянием на x86_64 теперь охватывают до трёх связанных f64-binop с необязательным фильтром cmp/select_zero, завершающихся reduce_sum или сохраняемым вектором, а также голый filter-reduce и map-reduce с одним binop; отдельные vec cmp/select/select_zero генерируют AVX2 (откат на SSE2/скаляр без изменений, width cap по-прежнему заставляет SSE2, fusion=off отключает слияние цепочек с идентичными результатами). Без новых опкодов (116), бинарный формат 1.2 без изменений, MCP по-прежнему 20 инструментов, 246 тестов. Генерация AArch64 NEON и интерпретатор без изменений; packed reduce_sum по-прежнему переассоциируется, как раньше.
- **Линейное распределение регистров** — нативный AOT x86_64 распределяет скалярные значения i64/bool/f64 в r8..r11 линейным сканированием SSA-интервалов жизни; слот кадра остаётся spill home, интервалы заканчиваются на вызовах/слияниях/границах циклов, `PMD_REGALLOC=off` возвращает чистую frame-slot эмиссию. AArch64 и интерпретатор без изменений. Новых опкодов нет (116), бинарный формат 1.2 без изменений, MCP по-прежнему 20 инструментов, 251 тестов.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Формальная проверка корректности** — ядро из 21 опкода i64/bool несёт объект доказательства вывода типов, который независимый проверяющий заново выводит из программы; поддельные, изменённые, перепечатанные или чужие доказательства отклоняются. Теорема `core-soundness/1`: вычисление в эталонной семантике никогда не застревает — оно завершается нормально или определённой ошибкой (переполнение, деление на ноль, глубина вызовов, бюджет вызовов) за `(call_budget + 1) * frames` шагов. Требуются определённость/доминирование; остальные 95 опкодов, генерация нативного AOT-кода и безопасность памяти хоста явно не покрыты (`docs/FORMAL.md`). Через `pmd formal`, инструмент MCP `formal` и `formalEvidence` в сертификатах. Новых опкодов нет (116), бинарный формат 1.2 без изменений, MCP вырастает до 22 инструментов, 273 теста.
- **Колоночное выполнение** — хост-движок типизированных колонок преобразует построчные данные (JSON-массив объектов, форма `sqlite_query`, или arena/owned буферы программы) в колонки f64/i64/bool/словарно-кодированных строк с битовыми картами валидности и zone-map метаданными по блокам; один фильтр сравнения плюс один агрегат `count`/`sum`/`min`/`max`/`avg` выполняется пакетами по 1024 строки с пропуском блоков, через `pmd columnar` и MCP-инструмент `columnar`. Null никогда не совпадает с фильтром и пропускается агрегатами; суммы побитово идентичны построчному сканированию; `PMD_COLUMNAR=off` — этот построчный fallback. Преобразование стоит реального времени: на 1M строк один запрос на свежих данных проигрывает построчному сканированию (отношение первого запроса ~0,19x), таблица окупается после примерно 5 повторных запросов. Без новых опкодов (116), бинарный формат 1.2 без изменений, MCP растёт до 21 инструмента, 265 тестов.
- **Пропуск блоков ZoneMap** — интерпретатор кэширует метаданные min/max по блокам для arena/owned буферов `vec<f64>` (по generation владения) и пропускает блоки, которые заведомо не могут совпасть с шаблоном cmp+select_zero+reduce_sum или cmp+reduce_count; результаты побитово идентичны, `PMD_ZONEMAP=off` отключает, `pmd zonemap` показывает метаданные. Также glibc динамическая сборка Linux рядом с musl статической (musl не умеет dlopen, поэтому SQLite/FFI/TLS в интерпретаторе нужен glibc/.deb) и исправление паники нативного компилятора при пустом main. Без новых опкодов (116), бинарный формат 1.2 без изменений, MCP по-прежнему 20 инструментов, 258 тестов.

**Бенчмарки и поддержка ИИ:** одни и те же нагрузки измерены в 11 языках (Pmd интерпретатор/нативный, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; лучшая из 5 попыток включая запуск, строка запуска — лучшая из 20, выходные данные сверены; полный метод, таблицы и ограничения в `benchmarks/RESULTS.md`, воспроизводится командой `python3 benchmarks/bench.py`). Этот замер выполнен на другом, более загруженном общем хосте (AMD EPYC 9D64), чем запись, поэтому абсолютные числа нельзя напрямую сравнивать между релизами; в `benchmarks/RESULTS.md` также записаны измерения до/после в одной сессии. Различия менее ~20% — ничья. Нативный Pmd быстрее всех на vector (7.5 ms), запуске (0.6 ms) и сканировании массива (1.3 ms), а запись+чтение файла — ничья с Zig (93.6 против 94.0 ms); fib (8.0 ms) проигрывает C/C++/Zig/Rust/Go и выигрывает у Bun/Java/Node/Deno/Python; строки (18.8 ms) проигрывают Go/C/Zig/Bun и выигрывают у Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) выигрывает у Go/Zig/Java/Node/Deno/Python и проигрывает Bun и рукописным парсерам Rust/C/C++ (несравнимо — см. RESULTS.md); arrays (7.1 ms) проигрывают Rust/Go/C/Zig. HTTP по одному keep-alive-соединению: Pmd `/api/hello` 4964 req/s против Go `net/http` 4893 (`/health` 5790 против 4996, `/` 3713 против 4649). Верификатор проверил программу из 100k кадров за 171.4 ms. MCP-сервер предоставляет **22 инструментов** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) со структурированной диагностикой (стабильный код ошибки, позиция кадра/строки, подсказка исправления), а также `llms.txt`, `llms-full.txt`, `AGENTS.md` и исполняемые программы `examples/agent/` для ИИ-агентов.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 548.4 | 8.0 | 3.1 | 5.4 | 2.1 | 2.1 | 57.0 | 2.2 | 115.9 | 49.5 | 18.3 | 77.4 |
| strings x200k | 105.8 | 18.8 | 31.5 | 10.4 | 8.8 | 19.8 | 127.5 | 10.0 | 133.1 | 52.1 | 17.3 | 138.1 |
| json x200k | 294.1 | 201.5 | 77.9 | 1271.4 | 93.9 | 111.1 | 379.9 | 1197.1 | 351.1 | 211.1 | 115.9 | 1542.1 |
| vector 1M f64 x10 | 229.1 | 7.5 | 14.9 | 28.2 | 23.9 | 28.6 | 119.6 | 13.0 | 148.0 | 71.4 | 37.5 | 1726.2 |
| arrays create/set/get x200k | 79.5 | 7.1 | 2.5 | 5.8 | 5.3 | 9.1 | 79.3 | 3.7 | 139.8 | 61.1 | 31.5 | 108.8 |
| arrays scan x100k | 21.9 | 1.3 | 2.1 | 4.5 | 2.4 | 3.9 | 51.1 | 2.2 | 111.0 | 36.2 | 12.7 | 49.3 |
| file write+read 44B x2000 | 111.5 | 93.6 | 101.2 | 141.3 | 106.5 | 100.6 | 231.1 | 94.0 | 217.3 | 149.3 | 97.6 | 197.0 |
| startup | 2.7 | 0.6 | 2.0 | 3.6 | 1.5 | 1.5 | 47.2 | 1.3 | 110.2 | 30.9 | 9.6 | 33.3 |

## История версий

| Версия | Основные изменения |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Linear-scan register allocation (native x86_64 scalar values in r8..r11, frame slot spill home, PMD_REGALLOC=off fallback); MCP 20, 251. |
| 1.0.19 | Расширенное слияние SIMD-операторов: нативные цепочки со слиянием на x86_64 до трёх binop с необязательным фильтром cmp/select_zero, завершающиеся reduce_sum или векторным результатом, голый filter-reduce, map-reduce, отдельные AVX2 cmp/select/select_zero; исправление -0.0 в хвосте слияния; без новых опкодов, бинарный формат 1.2 без изменений, MCP 20 инструментов, 246 тестов. |
| 1.0.18 | Версионированное владение памятью для собственных буферов `vec<f64>` (`own`/`own_snapshot`/`own_mutate`, токены поколений проверяются статически, проверка поколения во время выполнения всегда включена; только основной код, без новых опкодов, бинарный формат 1.2 без изменений, `pmd ownership`); MCP — 20 инструментов. |
| 1.0.17 | Подсказки аппаратного расписания (директива `schedule`, `--schedule`, `PMD_SCHEDULE`; только совет, побитово идентичные результаты, бинарный формат 1.2 без изменений) и автоматическая настройка под оборудование (`pmd autotune`, проверенные кандидаты, кэш по CPU); MCP — 19 инструментов. |
| 1.0.16 | Движок дифференциального тестирования (`pmd difftest`, 10 000 программ с сидом против оракула + нативное подмножество), статическое доказательство границ в сертификатах (анализ констант и интервалов), опциональная телеметрия по инструкциям (`pmd telemetry`); MCP — 18 инструментов. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Исправления Windows (кодирование SIB в PE, SQLite через winsqlite3.dll), статическая раздача `.well-known`, производительность интерпретатора и нативного кода. |
| 1.0.13 | Proof pack: сборка из чистого исходника, сайт на Pmd, API Pmd + SQLite, записанный HTTP-нагрузочный тест; исправления CI macOS/Windows. |
| 1.0.12 | Нативная производительность: кодогенерация x86_64 и инлайн операций со строками/JSON; fib, строки, JSON и малые массивы быстрее в одной сессии измерений. |
| 1.0.11 | Бенчмарк-харнесс для ИИ-агентов (50 задач), честный vector-бенчмарк и документ о позиционировании. |
| 1.0.10 | Кроссплатформенные исправления: платформенная FFI-библиотека в тестах, экранирование Windows-путей в генерируемом `.pds`, метки версий в документации. |
| 1.0.9 | Исправление HTTP на macOS (блокирующие сокеты); FFI на Windows; `bootstrap.cmd` для Lambda на Windows. |
| 1.0.8 | Исправление CI: clippy чист на ARM/macOS/Windows (тестовые помощники x86_64-Linux под cfg). |
| 1.0.7 | Бэкенды Windows/macOS (ядро из 59 опкодов), опкоды SQLite (всего 116), WebSocket echo, TLS-терминация. |
| | Производительность vector/JSON/малых массивов: AVX2-диспетчеризация и слияние циклов, zero-copy строки JSON, обновление массивов на месте. |
|  | Бенчмарки на 11 языках и HTTP-сравнение с Go; исправления производительности файлового ввода-вывода, сканирования массивов и fib. |
| 1.0.4 | Сертификаты доказательств (`certify`/`verify-cert`) и детерминированные record/replay; MCP вырос до 16 инструментов. |
| 1.0.3 | Инструменты анализа для агентов: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Полные сведения о каждом выпуске: [CHANGELOG.md](./CHANGELOG.md).

## Установка

Скачайте Pmd 1.0.28 из [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): архивы для Linux x86_64 и AArch64 или пакет Debian, с проверкой по `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Windows/macOS: `pmd-1.0.28-windows-x86_64.zip`,
`pmd-1.0.28-macos-arm64.tar.gz`, `pmd-1.0.28-macos-x86_64.tar.gz`;
`brew install PMD-Lang/pmd/pmd` (macOS/Linux),
`scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd` +
`scoop install pmd` (Windows). Details: docs/DISTRIBUTION.md.


Текущая стабильная версия — 1.0.28. Полная спецификация — [SPEC.md](SPEC.md) (на английском); эта страница является кратким изложением.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
