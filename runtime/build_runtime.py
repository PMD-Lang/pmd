#!/usr/bin/env python3
"""Build the embedded Pmd native runtime blobs (Phase 6).

Compiles runtime/pmd_rt.rs with rustc for x86_64 and AArch64 as a
position-independent, no-libc shared object, then extracts a flat
image plus its RELATIVE relocation table into src/rt_x86_64.bin and
src/rt_aarch64.bin. The AOT compiler (src/aot.rs) embeds the image
in output binaries and applies the relocations at the load address
it chooses, so the runtime needs no dynamic linker.

Blob format (all integers little-endian u32):
  magic "PMDRT001" (8 bytes)
  entry_off   offset of pmd_rt within the image
  image_len   image size in bytes
  n_relocs    number of relocation entries
  reserved    0
  then n_relocs pairs (slot_off, addend): at load time the AOT
  compiler writes u64(image_base_vaddr + addend) at image+slot_off
  then the image bytes themselves

Requirements: rustc with the x86_64-unknown-linux-gnu and
aarch64-unknown-linux-gnu targets installed, plus clang + ld.lld
for the AArch64 link. The blobs are committed to the repo, so
building Pmd itself does not need any of this; rerun this script
only after changing pmd_rt.rs.
"""

import hashlib
import os
import struct
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "runtime", "pmd_rt.rs")

# ELF relocation types for R_*_RELATIVE.
RELATIVE_TYPE = {"x86_64": 8, "aarch64": 1027}


def find_rustc():
    for cand in (
        os.path.expanduser("~/.cargo/bin/rustc"),
        "rustc",
    ):
        try:
            subprocess.run([cand, "--version"], check=True, capture_output=True)
            return cand
        except (OSError, subprocess.CalledProcessError):
            continue
    sys.exit("error: rustc not found (looked in ~/.cargo/bin and PATH)")


def build_so(rustc, arch, target, out_path):
    cmd = [
        rustc,
        "--edition", "2021",
        "-C", "opt-level=3",
        "-C", "lto=fat",
        "-C", "codegen-units=1",
        "-C", "panic=abort",
        "-C", "relocation-model=pic",
        "-C", "force-unwind-tables=no",
        "-C", "debuginfo=0",
        "-C", "strip=symbols",
        "--remap-path-prefix", f"{os.path.expanduser('~')}=/pmd-home",
        "--remap-path-prefix", f"{ROOT}=/pmd",
        "--crate-type", "cdylib",
        "--target", target,
    ]
    if arch == "aarch64":
        cmd += [
            "-C", "linker=clang",
            "-C", "link-arg=--target=aarch64-linux-gnu",
            "-C", "link-arg=-fuse-ld=lld",
        ]
    cmd += [
        "-C", "link-arg=-nostdlib",
        "-C", "link-arg=-shared",
        "-C", "link-arg=-Wl,--no-undefined",
        "-C", "link-arg=-Wl,-Bsymbolic-functions",
        "-C", "link-arg=-Wl,--no-eh-frame-hdr",
        "-C", "link-arg=-Wl,-z,noseparate-code",
        "-C", "link-arg=-Wl,-z,max-page-size=4096",
        "-A", "warnings",
        "-o", out_path,
        SRC,
    ]
    print("+", " ".join(cmd))
    subprocess.run(cmd, check=True)


def parse_elf(data):
    assert data[:4] == b"\x7fELF" and data[4] == 2 and data[5] == 1, "not ELF64 LE"
    e_phoff = struct.unpack_from("<Q", data, 32)[0]
    e_shoff = struct.unpack_from("<Q", data, 40)[0]
    e_phentsize, e_phnum = struct.unpack_from("<HH", data, 54)
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 58)

    loads = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        p_type, _flags = struct.unpack_from("<II", data, off)
        p_offset, p_vaddr, _paddr, p_filesz, p_memsz = struct.unpack_from(
            "<QQQQQ", data, off + 8
        )
        if p_type == 1:  # PT_LOAD
            loads.append((p_offset, p_vaddr, p_filesz, p_memsz))

    sections = []
    for i in range(e_shnum):
        off = e_shoff + i * e_shentsize
        name, sh_type = struct.unpack_from("<II", data, off)
        _flags, sh_addr, sh_offset, sh_size = struct.unpack_from("<QQQQ", data, off + 8)
        sh_link, _info = struct.unpack_from("<II", data, off + 40)
        sh_entsize = struct.unpack_from("<Q", data, off + 56)[0]
        sections.append(
            dict(name_off=name, type=sh_type, addr=sh_addr, offset=sh_offset,
                 size=sh_size, link=sh_link, entsize=sh_entsize)
        )
    shstr = sections[e_shstrndx]

    def sec_name(sec):
        start = shstr["offset"] + sec["name_off"]
        end = data.index(b"\x00", start)
        return data[start:end].decode()

    for sec in sections:
        sec["name"] = sec_name(sec)
    return loads, sections


def extract_blob(arch, so_path):
    with open(so_path, "rb") as f:
        data = f.read()
    loads, sections = parse_elf(data)
    by_name = {s["name"]: s for s in sections}

    # Flat image spanning every PT_LOAD file range, zero-padded.
    image_len = max(vaddr + filesz for _off, vaddr, filesz, _mem in loads)
    image = bytearray(image_len)
    for offset, vaddr, filesz, _mem in loads:
        image[vaddr:vaddr + filesz] = data[offset:offset + filesz]

    # Entry point from the dynamic symbol table.
    dynsym = by_name[".dynsym"]
    dynstr = sections[dynsym["link"]]
    entry = None
    for i in range(dynsym["size"] // dynsym["entsize"]):
        off = dynsym["offset"] + i * dynsym["entsize"]
        st_name = struct.unpack_from("<I", data, off)[0]
        st_value = struct.unpack_from("<Q", data, off + 8)[0]
        start = dynstr["offset"] + st_name
        name = data[start:data.index(b"\x00", start)].decode()
        if name == "pmd_rt":
            entry = st_value
    assert entry is not None, "pmd_rt symbol not found"

    # Relocations: RELATIVE only, anything else would need a dynamic
    # linker and must fail the build loudly instead of shipping.
    relocs = []
    for sec in sections:
        if sec["type"] != 4:  # SHT_RELA
            continue
        for i in range(sec["size"] // sec["entsize"]):
            off = sec["offset"] + i * sec["entsize"]
            r_offset, r_info, r_addend = struct.unpack_from("<QQq", data, off)
            r_type = r_info & 0xFFFFFFFF
            assert r_type == RELATIVE_TYPE[arch], (
                f"{arch}: unexpected relocation type {r_type} in {sec['name']}; "
                "the embedded runtime must only use RELATIVE relocations"
            )
            assert 0 <= r_offset and r_offset + 8 <= image_len
            assert 0 <= r_addend < image_len
            relocs.append((r_offset, r_addend))
    relocs.sort()

    out = bytearray()
    out += b"PMDRT001"
    out += struct.pack("<IIII", entry, image_len, len(relocs), 0)
    for slot, addend in relocs:
        out += struct.pack("<II", slot, addend)
    out += image
    return bytes(out), entry, image_len, len(relocs)


def main():
    rustc = find_rustc()
    targets = [
        ("x86_64", "x86_64-unknown-linux-gnu", "src/rt_x86_64.bin"),
        ("aarch64", "aarch64-unknown-linux-gnu", "src/rt_aarch64.bin"),
    ]
    with tempfile.TemporaryDirectory() as tmp:
        for arch, target, rel_out in targets:
            so_path = os.path.join(tmp, f"pmd_rt_{arch}.so")
            build_so(rustc, arch, target, so_path)
            blob, entry, image_len, n_relocs = extract_blob(arch, so_path)
            out_path = os.path.join(ROOT, rel_out)
            with open(out_path, "wb") as f:
                f.write(blob)
            print(
                f"{rel_out}: {len(blob)} bytes "
                f"(image {image_len}, entry +0x{entry:x}, {n_relocs} relocs, "
                f"sha256 {hashlib.sha256(blob).hexdigest()[:16]}...)"
            )


if __name__ == "__main__":
    main()
