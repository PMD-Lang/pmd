# Instalar o Pmd 1.0.25 no Ubuntu

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · **pt** · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

O Pmd 1.0.25 é distribuído como um único binário `pmd`. Este guia cobre quatro formas de instalá-lo no Ubuntu (e noutras distribuições baseadas em Debian): o pacote `.deb`, um tarball da versão, o script `install.sh` incluído e a compilação a partir do código-fonte com o Cargo.

> **Nota:** O Pmd **ainda não está nos repositórios apt oficiais do Ubuntu/Debian**, por isso `apt install pmd` não vai funcionar. Transfira os pacotes abaixo a partir da versão no GitHub: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>.

> **glibc e musl:** os tarballs normais são builds musl estáticas sem dlopen, por isso FFI e TLS falham com "Dynamic loading not supported". O SQLite está ligado estaticamente desde 1.0.25 e funciona em todas as builds. Use `pmd-1.0.25-linux-x86_64-glibc.tar.gz`, `pmd-1.0.25-linux-aarch64-glibc.tar.gz` ou o `.deb` (glibc, `Depends: libc6 (>= 2.34)`) para FFI/TLS. A saída AOT nativa não é afetada.

## Requisitos

- Ubuntu 20.04 ou posterior (ou outra distribuição baseada em Debian) em x86_64 ou AArch64 (arm64).
- Acesso `sudo` para o método `.deb`; os métodos tarball e `install.sh` podem instalar na sua pasta pessoal sem sudo.
- Apenas para compilar a partir do código-fonte: uma toolchain Rust com Cargo (<https://rustup.rs>). O Pmd não tem dependências de crates externos.

## Opção 1 — Pacote .deb (x86_64, recomendado)

Transfira `pmd_1.0.26_amd64.deb` da versão v1.0.26 e instale-o com o apt para resolver as dependências automaticamente:

```bash
sudo apt install ./pmd_1.0.26_amd64.deb
```

(Equivalente: `sudo dpkg -i pmd_1.0.26_amd64.deb`.) O binário é instalado como `/usr/bin/pmd`. O `.deb` é atualmente publicado apenas para amd64; em arm64 use o tarball ou o `install.sh` abaixo.

## Opção 2 — Tarball da versão (x86_64 ou AArch64)

Transfira o tarball da sua arquitetura — `pmd-1.0.26-linux-x86_64.tar.gz` ou `pmd-1.0.26-linux-aarch64.tar.gz` —, extraia-o e instale o binário:

```bash
tar -xzf pmd-1.0.26-linux-x86_64.tar.gz   # ou ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Sem sudo? Instale na pasta pessoal e certifique-se de que `~/.local/bin` está no seu `PATH`:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Opção 3 — Script install.sh

A versão inclui um script `install.sh`. Por predefinição instala em `$HOME/.local` (binário em `$HOME/.local/bin/pmd`); passe um prefixo para alterar, p. ex. `./install.sh /usr/local`.

Transferir e instalar a versão fixada (1.0.26) a partir do GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Ou instalar a partir de um tarball já transferido:

```bash
PMD_TARBALL=./pmd-1.0.26-linux-x86_64.tar.gz ./install.sh
```

Defina `PMD_VERSION` para fixar outra versão. O script deteta x86_64 e AArch64 automaticamente e avisa se a pasta de instalação não estiver no seu `PATH`.

## Opção 4 — Compilar a partir do código-fonte com o Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Compilar só precisa do Cargo — o Pmd não tem dependências de crates externos. Num checkout do código-fonte, também pode executar `./install.sh` depois de `cargo build --release`; ele usa `target/release/pmd` automaticamente.

## Verificar a instalação

```bash
pmd --version
# pmd 1.0.25
```

Opcionalmente, teste rapidamente o servidor web incorporado (serve a pasta atual, bem como `/health` e `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Desinstalação

- **.deb:** `sudo apt remove pmd`
- **Tarball / compilação:** `sudo rm /usr/local/bin/pmd` (ou `rm ~/.local/bin/pmd` para instalação na pasta pessoal).
- **install.sh:** `rm ~/.local/bin/pmd` (ajuste o prefixo se tiver passado um personalizado).

## Resolução de problemas

- `pmd: command not found` — a pasta de instalação (geralmente `~/.local/bin`) não está no seu `PATH`. Adicione `export PATH="$HOME/.local/bin:$PATH"` ao `~/.bashrc` e abra um novo terminal.
- Arquitetura errada — verifique com `uname -m`: use os pacotes `x86_64`/`amd64` em `x86_64` e o tarball `aarch64` em `aarch64`/`arm64`.

## Ligações

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
