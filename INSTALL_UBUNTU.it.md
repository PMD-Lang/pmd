# Installare Pmd 1.0.22 su Ubuntu

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · **it** · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.22 è distribuito come un unico binario `pmd`. Questa guida illustra quattro modi per installarlo su Ubuntu (e altre distribuzioni basate su Debian): il pacchetto `.deb`, un tarball della release, lo script `install.sh` incluso e la compilazione dai sorgenti con Cargo.

> **Nota:** Pmd **non è ancora nei repository apt ufficiali di Ubuntu/Debian**, quindi `apt install pmd` non funzionerà. Scarica i pacchetti qui sotto dalla release su GitHub: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.22>.

> **glibc e musl (1.0.21):** i tarball normali sono build musl statiche senza dlopen, quindi SQLite, FFI e TLS dell'interprete falliscono con "Dynamic loading not supported". Per quelle funzioni usa `pmd-1.0.22-linux-x86_64-glibc.tar.gz` o il `.deb` (build glibc, `Depends: libc6 (>= 2.34), libsqlite3-0`). AArch64 per ora solo musl, stessa limitazione. L'output AOT nativo non è interessato.

## Requisiti

- Ubuntu 20.04 o successivo (o un'altra distribuzione basata su Debian) su x86_64 o AArch64 (arm64).
- Accesso `sudo` per il metodo `.deb`; i metodi tarball e `install.sh` possono installare nella home senza sudo.
- Solo per la compilazione dai sorgenti: una toolchain Rust con Cargo (<https://rustup.rs>). Pmd non ha dipendenze da crate esterni.

## Opzione 1 — Pacchetto .deb (x86_64, consigliato)

Scarica `pmd_1.0.22_amd64.deb` dalla release v1.0.22 e installalo con apt, così le dipendenze vengono risolte automaticamente:

```bash
sudo apt install ./pmd_1.0.22_amd64.deb
```

(Equivalente: `sudo dpkg -i pmd_1.0.22_amd64.deb`.) Il binario viene installato come `/usr/bin/pmd`. Il `.deb` è attualmente pubblicato solo per amd64; su arm64 usa il tarball o `install.sh` qui sotto.

## Opzione 2 — Tarball della release (x86_64 o AArch64)

Scarica il tarball per la tua architettura — `pmd-1.0.22-linux-x86_64.tar.gz` o `pmd-1.0.22-linux-aarch64.tar.gz` —, estrailo e installa il binario:

```bash
tar -xzf pmd-1.0.22-linux-x86_64.tar.gz   # oppure ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Niente sudo? Installa nella home e assicurati che `~/.local/bin` sia nel tuo `PATH`:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Opzione 3 — Script install.sh

La release include uno script `install.sh`. Per impostazione predefinita installa in `$HOME/.local` (binario in `$HOME/.local/bin/pmd`); passa un prefisso per cambiarlo, ad es. `./install.sh /usr/local`.

Scarica e installa la release fissata (1.0.22) da GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Oppure installa da un tarball già scaricato:

```bash
PMD_TARBALL=./pmd-1.0.22-linux-x86_64.tar.gz ./install.sh
```

Imposta `PMD_VERSION` per fissare un'altra versione. Lo script rileva automaticamente x86_64 e AArch64 e avvisa se la directory di installazione non è nel tuo `PATH`.

## Opzione 4 — Compilare dai sorgenti con Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Per compilare basta Cargo: Pmd non ha dipendenze da crate esterni. In un checkout dei sorgenti puoi anche eseguire `./install.sh` dopo `cargo build --release`; userà automaticamente `target/release/pmd`.

## Verificare l'installazione

```bash
pmd --version
# pmd 1.0.22
```

Facoltativamente, prova rapidamente il server web integrato (serve la directory corrente oltre a `/health` e `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Disinstallazione

- **.deb:** `sudo apt remove pmd`
- **Tarball / compilazione:** `sudo rm /usr/local/bin/pmd` (oppure `rm ~/.local/bin/pmd` per un'installazione nella home).
- **install.sh:** `rm ~/.local/bin/pmd` (adatta il prefisso se ne hai passato uno personalizzato).

## Risoluzione dei problemi

- `pmd: command not found` — la directory di installazione (di solito `~/.local/bin`) non è nel tuo `PATH`. Aggiungi `export PATH="$HOME/.local/bin:$PATH"` a `~/.bashrc` e apri un nuovo terminale.
- Architettura sbagliata — verifica con `uname -m`: usa i pacchetti `x86_64`/`amd64` su `x86_64`, il tarball `aarch64` su `aarch64`/`arm64`.

## Collegamenti

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
