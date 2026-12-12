# Pmd — Русский

![Pmd](assets/pmd-mark.svg)

Pmd — бинарный язык программирования с фиксированными кадрами для ИИ-агентов, спроектированный и реализованный с нуля. Программы — графы 16-байтных кадров инструкций; статический верификатор проверяет порядок SSA, границы, типовые дорожки, сигнатуры функций, лимиты вызовов и выданные возможности до выполнения.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Установка

Из релизного tarball, пакета .deb или сборкой из исходников через Cargo (без внешних крейтов).

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## Быстрый старт

```sh
./target/release/pmd new myapp
./target/release/pmd run examples/functions.pds
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/
./target/release/pmd mcp                # MCP server over stdio
cargo test
```

## Возможности

- 112 опкодов, верификатор, ассемблер (.pds), интерпретатор, декомпилятор
- AOT-компилятор в нативный код для Linux x86_64 и AArch64 (все 112 опкодов, SIMD-векторы)
- Pmd Web: HTTP/1.1-сервер, обработчик которого написан на самом Pmd (keep-alive, chunked, gzip)
- Менеджер пакетов: зависимости по пути, из каталога-реестра и git, lockfile с контрольными суммами
- MCP-сервер (tools/resources/prompts), LSP (автодополнение/hover/definition), покадровый отладчик
- Кастомный рантайм AWS Lambda

## Статус

Версия 0.9.0 (фаза 9). Полная спецификация — SPEC.md (английский); эта страница — краткое изложение.

## Известные ограничения

Нет встроенного TLS (используйте обратный прокси), нет HTTP/2/WebSocket, сигнатура замыканий фиксирована fn(i64) -> i64, версии пакетов фиксируются точно, реестры — каталоги (хостинга пока нет).

Полная документация: SPEC.md и README.md в корне репозитория.

Примечание: это машинный перевод краткого изложения, без проверки носителем языка.
