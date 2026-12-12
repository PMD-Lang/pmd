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
[![Version: 1.0.3](https://img.shields.io/badge/Version-1.0.3-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Основные возможности

- 112 опкодов, единый фиксированный формат кадров (`.pd` v1.2), проверка до запуска
- Нативный AOT-компилятор с полным покрытием Linux x86_64 и AArch64, генерация векторного SIMD-кода
- Pmd Web: HTTP/1.1-сервер, обработчики которого пишутся на самом Pmd
- Пользовательская среда выполнения AWS Lambda, менеджер пакетов, серверы MCP и LSP, форматтер и покадровый отладчик
- Без внешних крейтов; для сборки нужен только Cargo

**Бенчмарки и поддержка ИИ:** измеренное сравнение native и интерпретатора (лучший из 5 запусков, включая старт; полная методика и ограничения — в `benchmarks/RESULTS.md`, воспроизведение — `python3 benchmarks/bench.py`): fib(27) **22,4x**, строки **10,7x**, JSON **2,1x**, векторы **1,8x**, а в файловом I/O native **проигрывает** (**0,4x**); Pmd Web обслуживал `/api/hello` на **2 948 req/s**, а верификатор проверил программу из 100k кадров за **246 мс**. MCP-сервер теперь предоставляет **12 инструментов** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`) со структурированной диагностикой (стабильный код ошибки, позиция кадра/строки, подсказка по исправлению), а также `llms.txt`, `llms-full.txt`, `AGENTS.md` и запускаемые примеры `examples/agent/` для ИИ-агентов.

**Pmd 1.0.3 — инструменты анализа для агентов:** `pmd repair` превращает сломанную программу в структурированную диагностику и машиночитаемые патчи, применяя безопасные исправления (отсутствующая capability, однозначная опечатка в opcode/capability) в цикле до успешной верификации; `pmd audit` отчитывается о заявленных и реально используемых capability и каждой точке эффекта, с вердиктом политики allow/deny для CI; `pmd diff` сравнивает две программы по каноническому отпечатку SHA-256 (комментарии и переименования SSA невидимы), показывая изменения opcode/capability/сигнатур и флаги риска поведения; `pmd budget` оценивает выполняемые кадры (константные циклы свёрнуты), глубину/число вызовов и память arena относительно бюджетов вызывающего. Все четыре — также MCP-инструменты (всего 12), поддерживают `--json` и коды выхода для CI и никогда не выполняют анализируемую программу.

## Установка

Скачайте Pmd 1.0.3 из [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): архивы для Linux x86_64 и AArch64 или пакет Debian, с проверкой по `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Текущая стабильная версия — 1.0.3. Полная спецификация — [SPEC.md](SPEC.md) (на английском); эта страница является кратким изложением.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
