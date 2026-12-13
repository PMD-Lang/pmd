# Pmd 1.0.25 unter Ubuntu installieren

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · **de** · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.25 wird als einzelne `pmd`-Binärdatei ausgeliefert. Diese Anleitung beschreibt vier Wege, sie unter Ubuntu (und anderen Debian-basierten Distributionen) zu installieren: das `.deb`-Paket, ein Release-Tarball, das mitgelieferte `install.sh`-Skript und den Bau aus dem Quellcode mit Cargo.

> **Hinweis:** Pmd ist **noch nicht in den offiziellen apt-Repositories von Ubuntu/Debian** verfügbar, `apt install pmd` funktioniert also nicht. Laden Sie die Pakete unten aus dem GitHub-Release herunter: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>.

> **glibc vs. musl:** Die normalen Tarballs sind musl-Static-Builds ohne dlopen; FFI und TLS schlagen dort mit "Dynamic loading not supported" fehl. SQLite ist seit 1.0.25 statisch gelinkt und läuft in jedem Build. Für FFI/TLS `pmd-1.0.25-linux-x86_64-glibc.tar.gz`, `pmd-1.0.25-linux-aarch64-glibc.tar.gz` oder das `.deb` (glibc, `Depends: libc6 (>= 2.34)`) verwenden. Native AOT-Ausgabe ist nicht betroffen.

## Voraussetzungen

- Ubuntu 20.04 oder neuer (oder eine andere Debian-basierte Distribution) auf x86_64 oder AArch64 (arm64).
- `sudo`-Zugriff für die `.deb`-Methode; Tarball und `install.sh` können ohne sudo ins Home-Verzeichnis installieren.
- Nur für den Quellcode-Build: eine Rust-Toolchain mit Cargo (<https://rustup.rs>). Pmd hat keine externen Crate-Abhängigkeiten.

## Option 1 — .deb-Paket (x86_64, empfohlen)

Laden Sie `pmd_1.0.26_amd64.deb` aus dem Release v1.0.26 herunter und installieren Sie es mit apt, damit Abhängigkeiten automatisch aufgelöst werden:

```bash
sudo apt install ./pmd_1.0.26_amd64.deb
```

(Gleichwertig: `sudo dpkg -i pmd_1.0.26_amd64.deb`.) Die Binärdatei landet als `/usr/bin/pmd`. Das `.deb` wird derzeit nur für amd64 veröffentlicht; auf arm64 nutzen Sie das Tarball oder `install.sh` unten.

## Option 2 — Release-Tarball (x86_64 oder AArch64)

Laden Sie das Tarball für Ihre Architektur herunter — `pmd-1.0.26-linux-x86_64.tar.gz` oder `pmd-1.0.26-linux-aarch64.tar.gz` —, entpacken Sie es und installieren Sie die Binärdatei:

```bash
tar -xzf pmd-1.0.26-linux-x86_64.tar.gz   # oder ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Kein sudo? Installieren Sie ins Home-Verzeichnis und stellen Sie sicher, dass `~/.local/bin` im `PATH` liegt:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Option 3 — install.sh-Skript

Das Release enthält ein `install.sh`-Skript. Standardmäßig installiert es nach `$HOME/.local` (Binärdatei unter `$HOME/.local/bin/pmd`); ein Prefix als Argument ändert das, z. B. `./install.sh /usr/local`.

Das festgelegte Release (1.0.26) von GitHub Releases herunterladen und installieren:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Oder aus einem bereits heruntergeladenen Tarball installieren:

```bash
PMD_TARBALL=./pmd-1.0.26-linux-x86_64.tar.gz ./install.sh
```

Mit `PMD_VERSION` legen Sie eine andere Release-Version fest. Das Skript erkennt x86_64 und AArch64 automatisch und warnt, wenn das Installationsverzeichnis nicht im `PATH` liegt.

## Option 4 — Aus dem Quellcode mit Cargo bauen

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Zum Bauen genügt Cargo — Pmd hat keine externen Crate-Abhängigkeiten. In einem Quellcode-Checkout können Sie nach `cargo build --release` auch `./install.sh` ausführen; es nimmt automatisch `target/release/pmd`.

## Installation prüfen

```bash
pmd --version
# pmd 1.0.25
```

Optional können Sie den eingebauten Webserver testen (liefert das aktuelle Verzeichnis sowie `/health` und `/metrics` aus):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Deinstallation

- **.deb:** `sudo apt remove pmd`
- **Tarball / Quellcode-Build:** `sudo rm /usr/local/bin/pmd` (bzw. `rm ~/.local/bin/pmd` bei Installation ins Home-Verzeichnis).
- **install.sh:** `rm ~/.local/bin/pmd` (Prefix anpassen, falls Sie ein eigenes übergeben haben).

## Fehlerbehebung

- `pmd: command not found` — das Installationsverzeichnis (meist `~/.local/bin`) liegt nicht im `PATH`. Fügen Sie `export PATH="$HOME/.local/bin:$PATH"` zu `~/.bashrc` hinzu und öffnen Sie ein neues Terminal.
- Falsche Architektur — mit `uname -m` prüfen: auf `x86_64` die `x86_64`-`/`amd64`-Pakete, auf `aarch64`/`arm64` das `aarch64`-Tarball verwenden.

## Links

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
