# Installer Pmd 1.0.24 sur Ubuntu

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · **fr** · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.24 est distribué sous forme d'un unique binaire `pmd`. Ce guide présente quatre façons de l'installer sur Ubuntu (et les autres distributions basées sur Debian) : le paquet `.deb`, une archive tarball de la version, le script `install.sh` fourni et la compilation depuis les sources avec Cargo.

> **Note :** Pmd n'est **pas encore disponible dans les dépôts apt officiels d'Ubuntu/Debian**, donc `apt install pmd` ne fonctionnera pas. Téléchargez les paquets ci-dessous depuis la version GitHub : <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.24>.

> **glibc et musl (1.0.21) :** les tarballs ordinaires sont des builds musl statiques sans dlopen ; SQLite, FFI et TLS de l'interpréteur y échouent avec "Dynamic loading not supported". Utilisez `pmd-1.0.24-linux-x86_64-glibc.tar.gz` ou le `.deb` (build glibc, `Depends: libc6 (>= 2.34), libsqlite3-0`) pour ces fonctions. AArch64 reste musl uniquement, même limitation. La sortie AOT native n'est pas affectée.

## Prérequis

- Ubuntu 20.04 ou plus récent (ou une autre distribution basée sur Debian) sur x86_64 ou AArch64 (arm64).
- Accès `sudo` pour la méthode `.deb` ; les méthodes tarball et `install.sh` peuvent installer dans votre répertoire personnel sans sudo.
- Uniquement pour compiler depuis les sources : une chaîne d'outils Rust avec Cargo (<https://rustup.rs>). Pmd n'a aucune dépendance de crate externe.

## Option 1 — Paquet .deb (x86_64, recommandé)

Téléchargez `pmd_1.0.24_amd64.deb` depuis la version v1.0.24, puis installez-le avec apt pour résoudre les dépendances automatiquement :

```bash
sudo apt install ./pmd_1.0.24_amd64.deb
```

(Équivalent : `sudo dpkg -i pmd_1.0.24_amd64.deb`.) Le binaire est installé sous `/usr/bin/pmd`. Le `.deb` n'est actuellement publié que pour amd64 ; sur arm64, utilisez la tarball ou `install.sh` ci-dessous.

## Option 2 — Tarball de la version (x86_64 ou AArch64)

Téléchargez la tarball correspondant à votre architecture — `pmd-1.0.24-linux-x86_64.tar.gz` ou `pmd-1.0.24-linux-aarch64.tar.gz` — puis extrayez-la et installez le binaire :

```bash
tar -xzf pmd-1.0.24-linux-x86_64.tar.gz   # ou ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Pas de sudo ? Installez dans votre répertoire personnel et assurez-vous que `~/.local/bin` est dans votre `PATH` :

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Option 3 — Script install.sh

La version inclut un script `install.sh`. Par défaut, il installe dans `$HOME/.local` (binaire sous `$HOME/.local/bin/pmd`) ; passez un préfixe pour changer cela, par ex. `./install.sh /usr/local`.

Télécharger et installer la version épinglée (1.0.24) depuis GitHub Releases :

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Ou installer depuis une tarball déjà téléchargée :

```bash
PMD_TARBALL=./pmd-1.0.24-linux-x86_64.tar.gz ./install.sh
```

Définissez `PMD_VERSION` pour épingler une autre version. Le script détecte automatiquement x86_64 et AArch64 et avertit si le répertoire d'installation n'est pas dans votre `PATH`.

## Option 4 — Compiler depuis les sources avec Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

La compilation ne nécessite que Cargo — Pmd n'a aucune dépendance de crate externe. Dans un checkout des sources, vous pouvez aussi lancer `./install.sh` après `cargo build --release` ; il utilisera automatiquement `target/release/pmd`.

## Vérifier l'installation

```bash
pmd --version
# pmd 1.0.24
```

En option, testez rapidement le serveur web intégré (il sert le répertoire courant ainsi que `/health` et `/metrics`) :

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Désinstallation

- **.deb :** `sudo apt remove pmd`
- **Tarball / compilation :** `sudo rm /usr/local/bin/pmd` (ou `rm ~/.local/bin/pmd` pour une installation dans le répertoire personnel).
- **install.sh :** `rm ~/.local/bin/pmd` (ajustez le préfixe si vous en avez passé un personnalisé).

## Dépannage

- `pmd: command not found` — le répertoire d'installation (généralement `~/.local/bin`) n'est pas dans votre `PATH`. Ajoutez `export PATH="$HOME/.local/bin:$PATH"` à `~/.bashrc` et ouvrez un nouveau terminal.
- Mauvaise architecture — vérifiez avec `uname -m` : utilisez les paquets `x86_64`/`amd64` sur `x86_64`, la tarball `aarch64` sur `aarch64`/`arm64`.

## Liens

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
