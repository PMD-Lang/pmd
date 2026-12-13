# Установка Pmd 1.0.25 в Ubuntu

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · **ru** · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.25 распространяется как единый бинарный файл `pmd`. Это руководство описывает четыре способа установки в Ubuntu (и других дистрибутивах на базе Debian): пакет `.deb`, релизный tarball, прилагаемый скрипт `install.sh` и сборку из исходников через Cargo.

> **Примечание:** Pmd **пока нет в официальных репозиториях apt Ubuntu/Debian**, поэтому `apt install pmd` не сработает. Скачайте пакеты ниже из релиза на GitHub: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>.

> **glibc и musl:** обычные тарболы — musl статические сборки без dlopen, поэтому FFI и TLS завершатся ошибкой "Dynamic loading not supported". SQLite статически слинкован с 1.0.25 и работает во всех сборках. Для FFI/TLS используйте `pmd-1.0.25-linux-x86_64-glibc.tar.gz`, `pmd-1.0.25-linux-aarch64-glibc.tar.gz` или `.deb` (glibc, `Depends: libc6 (>= 2.34)`). Нативный AOT-вывод не затронут.

## Требования

- Ubuntu 20.04 или новее (или другой дистрибутив на базе Debian) на x86_64 или AArch64 (arm64).
- Доступ `sudo` для способа с `.deb`; способы с tarball и `install.sh` могут установить в домашний каталог без него.
- Только для сборки из исходников: тулчейн Rust с Cargo (<https://rustup.rs>). У Pmd нет внешних crate-зависимостей.

## Способ 1 — пакет .deb (x86_64, рекомендуется)

Скачайте `pmd_1.0.25_amd64.deb` из релиза v1.0.25 и установите через apt, чтобы зависимости разрешились автоматически:

```bash
sudo apt install ./pmd_1.0.25_amd64.deb
```

(Эквивалентно: `sudo dpkg -i pmd_1.0.25_amd64.deb`.) Бинарный файл установится как `/usr/bin/pmd`. Пакет `.deb` пока публикуется только для amd64; на arm64 используйте tarball или `install.sh` ниже.

## Способ 2 — релизный tarball (x86_64 или AArch64)

Скачайте tarball под вашу архитектуру — `pmd-1.0.25-linux-x86_64.tar.gz` или `pmd-1.0.25-linux-aarch64.tar.gz` — затем распакуйте и установите бинарный файл:

```bash
tar -xzf pmd-1.0.25-linux-x86_64.tar.gz   # или ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Нет sudo? Установите в домашний каталог и убедитесь, что `~/.local/bin` есть в `PATH`:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Способ 3 — скрипт install.sh

В релиз входит скрипт `install.sh`. По умолчанию он устанавливает в `$HOME/.local` (бинарный файл — `$HOME/.local/bin/pmd`); префикс можно изменить аргументом, например `./install.sh /usr/local`.

Скачать и установить зафиксированный релиз (1.0.25) из GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Или установить из уже скачанного tarball:

```bash
PMD_TARBALL=./pmd-1.0.25-linux-x86_64.tar.gz ./install.sh
```

Задайте `PMD_VERSION`, чтобы зафиксировать другую версию. Скрипт сам определяет x86_64 или AArch64 и предупреждает, если каталога установки нет в `PATH`.

## Способ 4 — сборка из исходников через Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Для сборки нужен только Cargo — у Pmd нет внешних crate-зависимостей. В исходниках после `cargo build --release` можно также запустить `./install.sh`: он сам подхватит `target/release/pmd`.

## Проверка установки

```bash
pmd --version
# pmd 1.0.25
```

При желании проверьте встроенный веб-сервер (отдаёт текущий каталог, а также `/health` и `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Удаление

- **.deb:** `sudo apt remove pmd`
- **Tarball / сборка из исходников:** `sudo rm /usr/local/bin/pmd` (или `rm ~/.local/bin/pmd` при установке в домашний каталог).
- **install.sh:** `rm ~/.local/bin/pmd` (скорректируйте префикс, если задавали свой).

## Решение проблем

- `pmd: command not found` — каталога установки (обычно `~/.local/bin`) нет в `PATH`. Добавьте `export PATH="$HOME/.local/bin:$PATH"` в `~/.bashrc` и откройте новый терминал.
- Не та архитектура — проверьте `uname -m`: на `x86_64` используйте пакеты `x86_64`/`amd64`, на `aarch64`/`arm64` — tarball `aarch64`.

## Ссылки

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
