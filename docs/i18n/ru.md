# Pmd — Русский (summary)

Pmd — бинарный язык программирования с фиксированными кадрами для ИИ-агентов, спроектированный и реализованный с нуля. Программы — графы 16-байтных кадров инструкций; статический верификатор проверяет порядок SSA, границы, типовые дорожки, сигнатуры функций, лимиты вызовов и выданные возможности до выполнения.

## Установка

Из релизного tarball, пакета .deb или сборкой из исходников через Cargo (без внешних крейтов).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Возможности

- 112 опкодов, верификатор, ассемблер (.pds), интерпретатор, декомпилятор
- AOT-компилятор в нативный код для Linux x86_64 и AArch64 (все 112 опкодов, SIMD-векторы)
- Pmd Web: HTTP/1.1-сервер, обработчик которого написан на самом Pmd (keep-alive, chunked, gzip)
- Менеджер пакетов: зависимости по пути, из каталога-реестра и git, lockfile с контрольными суммами
- MCP-сервер (tools/resources/prompts), LSP (автодополнение/hover/definition), покадровый отладчик
- **Расширения для ИИ-агентов** — плагин Claude Code + собственный маркетплейс (`claude plugin marketplace add PMD-Lang/pmd`), плагин/скилл Codex, правила Cursor, расширение VS Code (`.vsix`, с LSP-клиентом и MCP-провайдером), расширение Gemini CLI, правила Cline и переносимый скилл `skills/pmd/`; конфигурация MCP всегда `command: "pmd"` + `args: ["mcp"]`, инструменты несут annotations, отличающие анализ только для чтения от выполнения. Руководство: `docs/AGENT_EXTENSIONS.md`.
- Кастомный рантайм AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Бенчмарки и поддержка ИИ:** одни и те же нагрузки измерены в 11 языках (Pmd интерпретатор/нативный, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; лучшая из 5 попыток включая запуск, строка запуска — лучшая из 20, выходные данные сверены; полный метод, таблицы и ограничения в `benchmarks/RESULTS.md`, воспроизводится командой `python3 benchmarks/bench.py`). Этот замер выполнен на другом, более загруженном общем хосте (AMD EPYC 9D64), чем запись, поэтому абсолютные числа нельзя напрямую сравнивать между релизами; в `benchmarks/RESULTS.md` также записаны измерения до/после в одной сессии. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — инструменты анализа для агентов:** `pmd repair` превращает сломанную программу в структурированную диагностику и машиночитаемые патчи, применяя безопасные исправления (отсутствующая capability, однозначная опечатка в opcode/capability) в цикле до успешной верификации; `pmd audit` отчитывается о заявленных и реально используемых capability и каждой точке эффекта, с вердиктом политики allow/deny для CI; `pmd diff` сравнивает две программы по каноническому отпечатку SHA-256 (комментарии и переименования SSA невидимы), показывая изменения opcode/capability/сигнатур и флаги риска поведения; `pmd budget` оценивает выполняемые кадры (константные циклы свёрнуты), глубину/число вызовов и память arena относительно бюджетов вызывающего. Все четыре — также MCP-инструменты (всего 12), поддерживают `--json` и коды выхода для CI и никогда не выполняют анализируемую программу.

**Pmd 1.0.4 — сертификаты доказательства и детерминированное воспроизведение:** `pmd certify` выдаёт JSON-сертификат доказательства (`pmd-proof-certificate/1`) для программы, прошедшей проверку: семантический отпечаток, объявленные и используемые capability, точки эффектов, лимиты вызовов и сводку бюджета, запечатанные дайджестом SHA-256; `pmd verify-cert` независимо перепроверяет программу и пересчитывает каждое поле (код выхода 1, если сертификат недействителен), поэтому сертификат не может подтвердить другую программу, более широкие capability или более высокие лимиты. Это не криптографическая подпись: любой может сертифицировать программу, которая действительно проходит проверку ровно с этими capability. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — расширенные бенчмарки и исправления производительности:** набор вырос до 11 языков со сравнением HTTP против Go `net/http`, и включены два раунда измеренных оптимизаций. Раунд 1: нативный файловый I/O читает ровно размер `fstat` с буфером пути на стеке (раньше: резерв 64 KiB с удвоением, ~192 KiB роста кучи на каждое маленькое чтение), запись+чтение 44B x2000 нативно 81.1 ms (1.0.2, медленнее интерпретатора) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` интерпретатора заимствуют слот вместо клонирования всего массива при каждом чтении, сканирование x100k в интерпретаторе 2508.5 → 17.2 ms (~146x); пропуск проверки валидности для доказанных операндов в AOT (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — производительность vector, JSON и малых массивов:** runtime-диспетчеризация AVX2 (CPUID/OSXSAVE/XCR0) с откатом на SSE2 и слияние цепочки binop/binop/cmp/select_zero/reduce_sum (один цикл, без промежуточных векторов; NEON на AArch64) дали vector native 220.5 → 7.8 ms в одной сессии и лучшие 7.5 ms в таблице 11 языков. JSON получил zero-copy срезы строк, chunked stringify, быстрый путь целых чисел и хранимую глубину O(1) в нативном runtime, а также Arc-значения и перемещение мёртвого источника в интерпретаторе (JSON интерпретатор 575.8 → ~290 ms в одной сессии). Массивы изменяются на месте, когда источник доказуемо мёртв, а малые неэкранирующие массивы используют 128-байтный стековый scratch (arrays native 12.2 → 7.1 ms в одной сессии). Отдельные AVX2 cmp/select_zero пока не выпускаются. Версия бинарного формата `.pd` 1.2, 112 опкодов и 16 MCP-инструментов не изменились.

**Pmd 1.0.7 — бэкенды Windows/macOS, SQLite, WebSocket и TLS:** `pmd build --target windows-x86_64` создаёт консольный PE32+ исполняемый файл (импорты kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess), а `--target macos-arm64` — Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, ad-hoc подпись кода). Оба в 1.0.7 покрывают только встроенное ядро из 59 опкодов; опкоды хост-операций (строки, JSON, файловый ввод-вывод, FFI, SQLite, `print_str`/`print_f`) отклоняются по имени, поэтому это ещё не полный паритет Windows/macOS — Linux x86_64/AArch64 остаются целями со всеми 116 опкодами. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — нативная производительность:** кодогенерация x86_64 считает бюджет шагов вниз, кэширует результат предыдущего кадра в rax, сворачивает const_i64 в immediate, заполняет малые scratch-массивы через SSE и инлайнит const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (пути ошибок по-прежнему через встроенный рантайм). Одна сессия, best-of-9 со стартом: fib(27) 5,14→3,57 мс, strings x200k 10,41→6,32 мс, JSON x200k 130,03→74,24 мс, малые массивы x200k 7,34→1,75 мс (общая VM, шум). Бинарный формат 1.2, 116 опкодов, 16 MCP-инструментов без изменений.

## Статус

Версия 1.0.28 (фаза 9). Полная спецификация — SPEC.md (английский); эта страница — краткое изложение.

## Известные ограничения

Нет встроенного TLS (используйте обратный прокси), нет HTTP/2/WebSocket, сигнатура замыканий фиксирована fn(i64) -> i64, версии пакетов фиксируются точно, реестры — каталоги (хостинга пока нет).

Полная документация: SPEC.md и README.md в корне репозитория.

Примечание: это машинный перевод краткого изложения, без проверки носителем языка.

## Позиционирование

Pmd нацелен на сегмент AI-native secure execution runtime: человек задаёт требования и ограничения, агент создаёт программу, верификатор проверяет её до выполнения, а capabilities ограничивают эффекты. Честное сравнение с WebAssembly/eBPF/LLVM IR/PCC и пределы верификатора см. в `docs/POSITIONING.md`. Харнессы агента и честного бенчмарка: `benchmarks/agent_harness.py` и `benchmarks/fair_vector.py`; результаты симулированного агента проверяют только конвейер, а не модель.

## Proof pack

`docs/PROOF_PACK.md` фиксирует воспроизводимую сквозную проверку: сборка из чистого исходника, сайт на Pmd, API Pmd + SQLite (`examples/proof_pack/`) и реальный HTTP-нагрузочный тест (`benchmarks/proof_pack.py`, 2000 запросов, параллелизм 16, ноль ошибок 2026-12-12 на общей VM).

## Исправления Windows, `.well-known` и производительность

Писатель PE для Windows теперь выдаёт байт SIB для локальных переменных `[rsp+disp]` в помощнике `write_all` (без него смещение декодировалось как ложный SIB), тест факториала ядра определяет `%one` до перехода и проверяет вывод интерпретатора на каждом хосте, а интерпретатор загружает SQLite на Windows через `LoadLibraryA` (`winsqlite3.dll`, затем `sqlite3.dll`; отсутствие библиотеки — по-прежнему именованная ошибка `libsqlite3 not found`). `pmd serve` раздаёт первый сегмент пути, в точности равный `.well-known` (например `/.well-known/mcp.json`); все остальные точечные сегменты остаются 403. Интерпретатор больше не выделяет имя сегмента/запись стека вызовов или буфер слотов на каждый вызов, индексирует кэш dead-source по сегменту и смотрит (peek) операнды строк/JSON/векторов вместо клонирования; нативный код x86_64 пропускает материализацию `const_i64`, все использования которых сворачиваются в непосредственные значения, и кэширует указатель списка аргументов в rax через `arg`/`arg_push`/`call`. Бинарный формат 1.2, 116 опкодов, 16 инструментов MCP без изменений. Нативное выполнение на Windows по-прежнему требует подтверждения заданием CI windows-2025.

## Исправления по техническому обзору

Repair по умолчанию никогда не добавляет capability: одобряйте через `--allow-capability-escalation` или `--allow a,b` (`--deny` всегда побеждает), каждое решение о capability попадает в аудит. Патчи repair учитывают типы и проверяются повторной сборкой перед возвратом (`add_i` для i64+str больше не предлагает `add_f`); неопределённые переменные исправляются автоматически только при единственном проверенном кандидате. Verifier теперь отклоняет статически доказуемые выходы за границы массива (константный индекс + известная длина, отрицательный индекс, пустой массив); динамические индексы сохраняют проверку во время выполнения. Proof certificate содержит область/TCB и отклоняет устаревшие версии, изменённые байты, изменённые capability, неизвестные поля и несоответствующие программы. Ошибки загрузки SQLite называют каждого кандидата, ошибку загрузчика ОС и отсутствующий символ `sqlite3_*` (`PMD_SQLITE_LIBRARY` закрепляет библиотеку). Дифференциальные/фаззинг-тесты с зерном сравнивают интерпретатор, oracle и нативный код. Честные ограничения (многословность синтаксиса, большие программы, недоказанная экономия токенов, нативный HTTP, понимание намерений repair) описаны в `docs/LIMITATIONS.md`; никакая цифра экономии токенов не заявляется. Бинарный формат 1.2, 116 опкодов, 16 MCP-инструментов без изменений.

## Дифференциальное тестирование, доказательство границ, телеметрия

Движок дифференциального тестирования (`pmd difftest`, 10 000 программ с сидом против оракула + нативное подмножество), статическое доказательство границ в сертификатах (анализ констант и интервалов), опциональная телеметрия по инструкциям (`pmd telemetry`); MCP — 18 инструментов.

## Версионированное владение памятью

Версионированное владение памятью для собственных буферов `vec<f64>` в основном коде: `own NAME vec_f64 COUNT gen KIND [PARAM]` объявляет буфер, `%s = own_snapshot NAME` берёт неизменяемый снимок с токеном поколения, а `%n = own_mutate %token %vec` потребляет живой токен, устанавливает новый вектор и возвращает следующее поколение. Верификатор отслеживает живой токен каждого буфера и отклоняет устаревшие токены, конфликты алиасов, двойную мутацию, снимки после мутации, мутацию в счётных циклах, условную мутацию с последующей мутацией и владение внутри функций; старые снимки остаются читаемыми как обычные векторы. Проверка поколения во время выполнения никогда не отключается. Новых опкодов нет (по-прежнему 116), бинарный формат 1.2 без изменений (собственные буферы используют дескриптор арены kind=1, который старые верификаторы отклоняют fail-closed, плюс байт flags в кадре `load_arena`). `pmd ownership <file> [--json]` и MCP-инструмент `ownership` сообщают доказательства; MCP — 20 инструментов.

## Расширенное слияние SIMD-операторов

Нативные векторные цепочки со слиянием на x86_64 теперь охватывают до трёх связанных f64-binop с необязательным фильтром cmp/select_zero, завершающихся reduce_sum или сохраняемым вектором, а также голый filter-reduce и map-reduce с одним binop. Отдельные vec cmp/select/select_zero генерируют AVX2, при этом откат на SSE2/скаляр не изменился, width cap по-прежнему заставляет SSE2, а fusion=off отключает слияние цепочек с идентичными результатами. Новых опкодов нет (116), бинарный формат 1.2 без изменений, MCP по-прежнему насчитывает 20 инструментов, тестов — 246. Генерация AArch64 NEON и интерпретатор без изменений, а packed reduce_sum по-прежнему переассоциируется, как раньше.

## Линейное распределение регистров

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
