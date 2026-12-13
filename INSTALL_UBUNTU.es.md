# Instalar Pmd 1.0.25 en Ubuntu

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · **es** · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.25 se distribuye como un único binario `pmd`. Esta guía cubre cuatro formas de instalarlo en Ubuntu (y otras distribuciones basadas en Debian): el paquete `.deb`, un tarball de la versión, el script `install.sh` incluido y la compilación desde el código fuente con Cargo.

> **Nota:** Pmd **todavía no está en los repositorios apt oficiales de Ubuntu/Debian**, por lo que `apt install pmd` no funcionará. Descarga los paquetes siguientes desde la versión de GitHub: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>.

> **glibc y musl:** los tarballs normales son compilaciones musl estáticas sin dlopen, así que FFI y TLS fallan con "Dynamic loading not supported". SQLite está enlazado estáticamente desde 1.0.25 y funciona en todas las compilaciones. Usa `pmd-1.0.25-linux-x86_64-glibc.tar.gz`, `pmd-1.0.25-linux-aarch64-glibc.tar.gz` o el `.deb` (glibc, `Depends: libc6 (>= 2.34)`) para FFI/TLS. La salida AOT nativa no se ve afectada.

## Requisitos

- Ubuntu 20.04 o posterior (u otra distribución basada en Debian) en x86_64 o AArch64 (arm64).
- Acceso `sudo` para el método `.deb`; los métodos tarball e `install.sh` pueden instalar en tu directorio personal sin sudo.
- Solo para compilar desde el código fuente: una toolchain de Rust con Cargo (<https://rustup.rs>). Pmd no tiene dependencias de crates externos.

## Opción 1 — Paquete .deb (x86_64, recomendado)

Descarga `pmd_1.0.26_amd64.deb` desde la versión v1.0.26 e instálalo con apt para que las dependencias se resuelvan automáticamente:

```bash
sudo apt install ./pmd_1.0.26_amd64.deb
```

(Equivalente: `sudo dpkg -i pmd_1.0.26_amd64.deb`.) El binario se instala como `/usr/bin/pmd`. El `.deb` por ahora solo se publica para amd64; en arm64 usa el tarball o `install.sh` siguientes.

## Opción 2 — Tarball de la versión (x86_64 o AArch64)

Descarga el tarball de tu arquitectura — `pmd-1.0.26-linux-x86_64.tar.gz` o `pmd-1.0.26-linux-aarch64.tar.gz` —, extráelo e instala el binario:

```bash
tar -xzf pmd-1.0.26-linux-x86_64.tar.gz   # o ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

¿Sin sudo? Instala en tu directorio personal y asegúrate de que `~/.local/bin` esté en tu `PATH`:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Opción 3 — Script install.sh

La versión incluye un script `install.sh`. Por defecto instala en `$HOME/.local` (binario en `$HOME/.local/bin/pmd`); pasa un prefijo para cambiarlo, p. ej. `./install.sh /usr/local`.

Descargar e instalar la versión fijada (1.0.26) desde GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

O instalar desde un tarball ya descargado:

```bash
PMD_TARBALL=./pmd-1.0.26-linux-x86_64.tar.gz ./install.sh
```

Define `PMD_VERSION` para fijar otra versión. El script detecta x86_64 y AArch64 automáticamente y avisa si el directorio de instalación no está en tu `PATH`.

## Opción 4 — Compilar desde el código fuente con Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Compilar solo requiere Cargo: Pmd no tiene dependencias de crates externos. En un checkout del código fuente también puedes ejecutar `./install.sh` después de `cargo build --release`; usará `target/release/pmd` automáticamente.

## Verificar la instalación

```bash
pmd --version
# pmd 1.0.25
```

Opcionalmente, prueba rápidamente el servidor web integrado (sirve el directorio actual junto con `/health` y `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Desinstalación

- **.deb:** `sudo apt remove pmd`
- **Tarball / compilación:** `sudo rm /usr/local/bin/pmd` (o `rm ~/.local/bin/pmd` para una instalación en el directorio personal).
- **install.sh:** `rm ~/.local/bin/pmd` (ajusta el prefijo si pasaste uno personalizado).

## Solución de problemas

- `pmd: command not found`: el directorio de instalación (normalmente `~/.local/bin`) no está en tu `PATH`. Añade `export PATH="$HOME/.local/bin:$PATH"` a `~/.bashrc` y abre una terminal nueva.
- Arquitectura incorrecta: compruébala con `uname -m`; usa los paquetes `x86_64`/`amd64` en `x86_64` y el tarball `aarch64` en `aarch64`/`arm64`.

## Enlaces

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
