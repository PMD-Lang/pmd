# Pmd 1.0.25 installeren op Ubuntu

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · **nl**

Pmd 1.0.25 wordt geleverd als één enkel `pmd`-binair bestand. Deze gids behandelt vier manieren om het op Ubuntu (en andere op Debian gebaseerde distributies) te installeren: het `.deb`-pakket, een release-tarball, het meegeleverde `install.sh`-script en bouwen vanuit de broncode met Cargo.

> **Let op:** Pmd staat **nog niet in de officiële apt-repositories van Ubuntu/Debian**, dus `apt install pmd` werkt niet. Download de pakketten hieronder uit de GitHub-release: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>.

> **glibc en musl:** de gewone tarballs zijn musl-statische builds zonder dlopen, dus FFI en TLS falen daar met "Dynamic loading not supported". SQLite is sinds 1.0.25 statisch gelinkt en werkt in elke build. Gebruik `pmd-1.0.25-linux-x86_64-glibc.tar.gz`, `pmd-1.0.25-linux-aarch64-glibc.tar.gz` of de `.deb` (glibc, `Depends: libc6 (>= 2.34)`) voor FFI/TLS. Native AOT-output is niet getroffen.

## Vereisten

- Ubuntu 20.04 of nieuwer (of een andere op Debian gebaseerde distributie) op x86_64 of AArch64 (arm64).
- `sudo`-toegang voor de `.deb`-methode; de tarball- en `install.sh`-methoden kunnen zonder sudo in je homedirectory installeren.
- Alleen voor bouwen vanuit broncode: een Rust-toolchain met Cargo (<https://rustup.rs>). Pmd heeft geen externe crate-afhankelijkheden.

## Optie 1 — .deb-pakket (x86_64, aanbevolen)

Download `pmd_1.0.25_amd64.deb` uit de v1.0.25-release en installeer het met apt, zodat afhankelijkheden automatisch worden opgelost:

```bash
sudo apt install ./pmd_1.0.25_amd64.deb
```

(Equivalent: `sudo dpkg -i pmd_1.0.25_amd64.deb`.) Het binaire bestand wordt geïnstalleerd als `/usr/bin/pmd`. Het `.deb` wordt momenteel alleen voor amd64 gepubliceerd; gebruik op arm64 de tarball of `install.sh` hieronder.

## Optie 2 — Release-tarball (x86_64 of AArch64)

Download de tarball voor jouw architectuur — `pmd-1.0.25-linux-x86_64.tar.gz` of `pmd-1.0.25-linux-aarch64.tar.gz` — pak hem uit en installeer het binaire bestand:

```bash
tar -xzf pmd-1.0.25-linux-x86_64.tar.gz   # of ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Geen sudo? Installeer in je homedirectory en zorg dat `~/.local/bin` in je `PATH` staat:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Optie 3 — install.sh-script

De release bevat een `install.sh`-script. Standaard installeert het naar `$HOME/.local` (binair bestand op `$HOME/.local/bin/pmd`); geef een prefix mee om dat te wijzigen, bijv. `./install.sh /usr/local`.

Download en installeer de vastgezette release (1.0.25) van GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Of installeer vanuit een al gedownloade tarball:

```bash
PMD_TARBALL=./pmd-1.0.25-linux-x86_64.tar.gz ./install.sh
```

Stel `PMD_VERSION` in om een andere versie vast te zetten. Het script detecteert x86_64 en AArch64 automatisch en waarschuwt als de installatiedirectory niet in je `PATH` staat.

## Optie 4 — Bouwen vanuit broncode met Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Bouwen vereist alleen Cargo — Pmd heeft geen externe crate-afhankelijkheden. In een broncode-checkout kun je na `cargo build --release` ook `./install.sh` draaien; dat gebruikt automatisch `target/release/pmd`.

## Installatie controleren

```bash
pmd --version
# pmd 1.0.25
```

Optioneel kun je de ingebouwde webserver snel testen (serveert de huidige directory plus `/health` en `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Verwijderen

- **.deb:** `sudo apt remove pmd`
- **Tarball / broncode-build:** `sudo rm /usr/local/bin/pmd` (of `rm ~/.local/bin/pmd` bij installatie in de homedirectory).
- **install.sh:** `rm ~/.local/bin/pmd` (pas de prefix aan als je een eigen prefix hebt meegegeven).

## Problemen oplossen

- `pmd: command not found` — de installatiedirectory (meestal `~/.local/bin`) staat niet in je `PATH`. Voeg `export PATH="$HOME/.local/bin:$PATH"` toe aan `~/.bashrc` en open een nieuwe terminal.
- Verkeerde architectuur — controleer met `uname -m`: gebruik de `x86_64`/`amd64`-pakketten op `x86_64` en de `aarch64`-tarball op `aarch64`/`arm64`.

## Links

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
