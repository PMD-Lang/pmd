<p align="center">
  <img src="assets/pmd-banner-dark.png" alt="Pmd Language" width="100%">
</p>

# Pmd (`.pd`) — 128-битный бинарный язык программирования для ИИ-агентов

**Pmd — бинарный язык программирования, созданный для того, чтобы ИИ-агенты писали, проверяли и запускали код.** Программы представляют собой графы фиксированных 16-байтных кадров инструкций. Статический верификатор до запуска проверяет структуру, границы, типы, ограничения вызовов и выданные возможности, а символьная форма ассемблера (`.pds`) делает программы читаемыми и для людей, и для агентов.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE-MIT)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](https://github.com/PMD-Lang/pmd/releases)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Основные возможности

- 112 опкодов, единый фиксированный формат кадров (`.pd` v1.2), проверка до запуска
- Нативный AOT-компилятор с полным покрытием Linux x86_64 и AArch64, генерация векторного SIMD-кода
- Pmd Web: HTTP/1.1-сервер, обработчики которого пишутся на самом Pmd
- Пользовательская среда выполнения AWS Lambda, менеджер пакетов, серверы MCP и LSP, форматтер и покадровый отладчик
- Без внешних крейтов; для сборки нужен только Cargo

## Установка

Скачайте Pmd 1.0.1 из [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): архивы для Linux x86_64 и AArch64 или пакет Debian, с проверкой по `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Текущая стабильная версия — 1.0.1. Полная спецификация — [SPEC.md](SPEC.md) (на английском); эта страница является кратким изложением.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
