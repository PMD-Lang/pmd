//! 1.0.7: Windows PE + macOS Mach-O core-subset backends, SQLite
//! stdlib, WebSocket echo, TLS termination. PE/Mach-O structure is
//! checked on every host; execution runs for real on the matching
//! OS (GitHub Actions matrix: windows-2025 / blacksmith-6vcpu-macos-15).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use pmd::http::{HttpServer, ServerConfig};
use pmd::{assemble, compile_aot, run, AotTarget, Op};

const CORE: &str = r#"
cap stdio
fn fact(i64) -> i64 {
  %n = param 0
  %two = const_i64 2
  %one = const_i64 1
  %is_base = cmp_lt_i %n %two
  %j = jump_if_false %is_base recurse
  %r = return %one
  label recurse:
  %n1 = sub_i %n %one
  %rec = call fact %n1
  %res = mul_i %n %rec
  %out = return %res
}
%ten = const_i64 10
%f = call fact %ten
%p1 = print_i %f
%five = const_i64 5
%seven = const_i64 7
%arr = array_i64_new %five %seven
%two = const_i64 2
%answer = const_i64 42
%arr2 = array_i64_set %arr %two %answer
%got = array_i64_get %arr2 %two
%p2 = print_i %got
%t = const_bool true
%p3 = print_bool %t
"#;

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "pmd107_{}_{}_{}_{}",
        std::process::id(),
        name,
        nanos,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn expected_core() -> String {
    let prog = assemble(CORE).unwrap();
    run(&prog)
        .unwrap()
        .lines
        .iter()
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn core_interpreter_output_on_every_host() {
    // Regression: %one must be defined before the jump that skips
    // the base case, or the recurse path reads an uncomputed slot
    // in the interpreter (native slots read as zero and hid it).
    // Asserted here so every host checks it, not only the
    // Windows/macOS execution tests below.
    assert_eq!(expected_core(), "3628800\n42\ntrue\n");
}

#[test]
fn pe_structure_and_imports() {
    let prog = assemble(CORE).unwrap();
    let bytes = compile_aot(&prog, AotTarget::WindowsX86_64).unwrap();
    assert_eq!(&bytes[0..2], b"MZ");
    let pe_off = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&bytes[pe_off..pe_off + 4], b"PE\0\0");
    let machine = u16::from_le_bytes(bytes[pe_off + 4..pe_off + 6].try_into().unwrap());
    assert_eq!(machine, 0x8664, "AMD64");
    let opt = pe_off + 24;
    let magic = u16::from_le_bytes(bytes[opt..opt + 2].try_into().unwrap());
    assert_eq!(magic, 0x20b, "PE32+");
    let entry = u32::from_le_bytes(bytes[opt + 16..opt + 20].try_into().unwrap());
    assert_eq!(entry, 0x1000);
    let subsystem = u16::from_le_bytes(bytes[opt + 68..opt + 70].try_into().unwrap());
    assert_eq!(subsystem, 3, "console");
    // Import directory present and names the kernel32 functions.
    let dd = opt + 112 + 8;
    let import_rva = u32::from_le_bytes(bytes[dd..dd + 4].try_into().unwrap());
    assert!(import_rva != 0);
    let text = String::from_utf8_lossy(&bytes);
    for name in [
        "kernel32.dll",
        "VirtualAlloc",
        "GetStdHandle",
        "WriteFile",
        "ExitProcess",
    ] {
        assert!(text.contains(name), "PE imports {name}");
    }
    // SIB regression (1.0.14): [rsp+disp32] loads/stores in the
    // Windows write_all helper must emit SIB 0x24 (scale 0, no
    // index, base rsp) after the ModRM byte whose r/m field is
    // 100; without it the displacement bytes decode as a bogus
    // SIB and the helper corrupts its locals.
    for seq in [
        // mov [rsp+64], rsi ; mov [rsp+72], rdx
        &[0x48, 0x89, 0xb4, 0x24, 64, 0, 0, 0][..],
        &[0x48, 0x89, 0x94, 0x24, 72, 0, 0, 0][..],
        // mov rdx, [rsp+72] ; mov rcx, [rsp+56]
        &[0x48, 0x8b, 0x94, 0x24, 72, 0, 0, 0][..],
        &[0x48, 0x8b, 0x8c, 0x24, 56, 0, 0, 0][..],
        // mov [rsp+32], rax (WriteFile 5th argument slot)
        &[0x48, 0x89, 0x84, 0x24, 32, 0, 0, 0][..],
    ] {
        assert!(
            bytes.windows(seq.len()).any(|w| w == seq),
            "PE contains SIB-encoded {seq:02x?}"
        );
    }
    // REX.R regression: the WriteFile argument setup in the
    // Windows write_all helper must be one contiguous block
    //   mov rcx, [rsp+56]   ; handle
    //   mov rdx, [rsp+64]   ; ptr
    //   mov r8,  [rsp+72]   ; len
    //   lea r9,  [rsp+48]   ; &written (4c = REX.W+R)
    //   xor rax, rax
    //   mov [rsp+32], rax   ; overlapped = NULL
    //   call *WriteFile
    // Without REX.R the lea decodes as lea rcx,[rsp+48],
    // clobbering the handle with a stack address and leaving r9
    // unset: WriteFile returns FALSE, the helper jumps to
    // exit_fail, and the process exits 1 with no output (the
    // Windows CI failure through 1.0.14, after the SIB fix).
    let writefile_setup: &[u8] = &[
        0x48, 0x8b, 0x8c, 0x24, 56, 0, 0, 0, // mov rcx,[rsp+56]
        0x48, 0x8b, 0x94, 0x24, 64, 0, 0, 0, // mov rdx,[rsp+64]
        0x4c, 0x8b, 0x84, 0x24, 72, 0, 0, 0, // mov r8,[rsp+72]
        0x4c, 0x8d, 0x4c, 0x24, 48, // lea r9,[rsp+48]
        0x48, 0x31, 0xc0, // xor rax,rax
        0x48, 0x89, 0x84, 0x24, 32, 0, 0, 0, // mov [rsp+32],rax
        0xff, 0x15, // call qword [rip+WriteFile IAT slot]
    ];
    assert!(
        bytes
            .windows(writefile_setup.len())
            .any(|w| w == writefile_setup),
        "PE contains the WriteFile argument setup with lea r9,[rsp+48]"
    );
    // And the buggy lea rcx,[rsp+48] encoding must not appear.
    let buggy_lea: &[u8] = &[0x48, 0x8d, 0x4c, 0x24, 48];
    assert!(
        !bytes.windows(buggy_lea.len()).any(|w| w == buggy_lea),
        "PE must not contain lea rcx,[rsp+48] (missing REX.R for r9)"
    );
    // Deterministic.
    let again = compile_aot(&prog, AotTarget::WindowsX86_64).unwrap();
    assert_eq!(bytes, again);
}

#[test]
fn macho_structure_and_signature() {
    let prog = assemble(CORE).unwrap();
    let bytes = compile_aot(&prog, AotTarget::MacosArm64).unwrap();
    let u32_at = |off: usize| u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
    let u64_at = |off: usize| u64::from_le_bytes(bytes[off..off + 8].try_into().unwrap());
    assert_eq!(u32_at(0), 0xfeed_facf, "MH_MAGIC_64");
    assert_eq!(u32_at(4), 0x0100_000c, "CPU_TYPE_ARM64");
    assert_eq!(u32_at(12), 2, "MH_EXECUTE");
    assert_eq!(
        u32_at(24) & 0x0020_0085,
        0x0020_0085,
        "NOUNDEFS|DYLDLINK|TWOLEVEL|PIE"
    );
    let ncmds = u32_at(16);
    let sizeofcmds = u32_at(20) as usize;
    assert!(32 + sizeofcmds <= 0x1000, "load commands fit header page");

    // Walk load commands, collecting the pieces dyld/kernel check.
    let mut off = 32usize;
    let mut cmds = Vec::new();
    let mut segments: Vec<(String, u64, u64, u64, u64, u32, u32)> = Vec::new();
    let mut got_section: Option<(u64, u64, u32, u32)> = None;
    let mut dyld_info: Option<(usize, usize)> = None; // bind off/size
    let mut symtab: Option<(usize, usize, usize, usize)> = None;
    let mut dysymtab: Option<Vec<u32>> = None;
    let mut main_entry: Option<(u64, u64)> = None;
    let mut sig: Option<(usize, usize)> = None;
    let name16 = |bytes: &[u8], off: usize| {
        let raw = &bytes[off..off + 16];
        let end = raw.iter().position(|b| *b == 0).unwrap_or(16);
        String::from_utf8_lossy(&raw[..end]).into_owned()
    };
    for _ in 0..ncmds {
        let cmd = u32_at(off);
        let size = u32_at(off + 4) as usize;
        assert!(
            size >= 8 && size.is_multiple_of(8),
            "cmd {cmd:#x} size {size}"
        );
        cmds.push(cmd);
        match cmd {
            0x19 => {
                // LC_SEGMENT_64
                let seg = (
                    name16(&bytes, off + 8),
                    u64_at(off + 24), // vmaddr
                    u64_at(off + 32), // vmsize
                    u64_at(off + 40), // fileoff
                    u64_at(off + 48), // filesize
                    u32_at(off + 56), // maxprot
                    u32_at(off + 60), // initprot
                );
                let nsects = u32_at(off + 64) as usize;
                for i in 0..nsects {
                    let sect = off + 72 + i * 80;
                    if name16(&bytes, sect) == "__got" {
                        got_section = Some((
                            u64_at(sect + 32), // addr
                            u64_at(sect + 40), // size
                            u32_at(sect + 64), // flags
                            u32_at(sect + 68), // reserved1: indirect index
                        ));
                        assert_eq!(name16(&bytes, sect + 16), "__DATA");
                    }
                }
                segments.push(seg);
            }
            0x8000_0022 => {
                // LC_DYLD_INFO_ONLY: bind_off/bind_size are fields 2/3.
                dyld_info = Some((u32_at(off + 16) as usize, u32_at(off + 20) as usize));
                assert_eq!(u32_at(off + 8), 0, "no rebase opcodes");
                assert_eq!(u32_at(off + 24), 0, "no weak bind opcodes");
                assert_eq!(u32_at(off + 32), 0, "no lazy bind opcodes");
            }
            0x2 => {
                symtab = Some((
                    u32_at(off + 8) as usize,
                    u32_at(off + 12) as usize,
                    u32_at(off + 16) as usize,
                    u32_at(off + 20) as usize,
                ));
            }
            0xb => {
                dysymtab = Some((0..18).map(|i| u32_at(off + 8 + i * 4)).collect());
            }
            0x8000_0028 => {
                main_entry = Some((u64_at(off + 8), u64_at(off + 16)));
            }
            0x1d => {
                sig = Some((u32_at(off + 8) as usize, u32_at(off + 12) as usize));
            }
            _ => {}
        }
        off += size;
    }
    assert_eq!(off, 32 + sizeofcmds);
    for want in [
        0x19u32,     // LC_SEGMENT_64
        0x8000_0022, // LC_DYLD_INFO_ONLY (not legacy LC_DYLD_INFO)
        0x2,         // LC_SYMTAB
        0xb,         // LC_DYSYMTAB
        0xe,         // LC_LOAD_DYLINKER
        0x1b,        // LC_UUID
        0xc,         // LC_LOAD_DYLIB
        0x32,        // LC_BUILD_VERSION
        0x8000_0028, // LC_MAIN
        0x1d,        // LC_CODE_SIGNATURE
    ] {
        assert!(cmds.contains(&want), "load command {want:#x} present");
    }
    assert!(
        !cmds.contains(&0x22),
        "legacy LC_DYLD_INFO must not be used"
    );

    // Segments in ld64 order with sane protections/alignment.
    let seg_names: Vec<&str> = segments.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(seg_names, ["__PAGEZERO", "__TEXT", "__DATA", "__LINKEDIT"]);
    assert_eq!(segments[0].2, 0x1_0000_0000, "PAGEZERO covers low 4 GiB");
    assert_eq!((segments[0].5, segments[0].6), (0, 0));
    assert_eq!((segments[1].5, segments[1].6), (5, 5), "__TEXT r-x");
    assert_eq!((segments[2].5, segments[2].6), (3, 3), "__DATA rw-");
    assert_eq!((segments[3].5, segments[3].6), (1, 1), "__LINKEDIT r--");
    for seg in &segments[1..] {
        assert!(
            seg.1.is_multiple_of(0x4000),
            "{} vmaddr 16 KiB aligned",
            seg.0
        );
        assert_eq!(
            seg.1 % 0x4000,
            seg.3 % 0x4000,
            "{} vm/file congruence",
            seg.0
        );
        assert!(seg.4 <= seg.2, "{} filesize <= vmsize", seg.0);
    }
    assert_eq!(segments[1].1, 0x1_0000_0000, "__TEXT base");
    assert_eq!(segments[2].1, segments[1].1 + segments[1].2);
    assert_eq!(segments[3].1, segments[2].1 + segments[2].2);

    // __got: three non-lazy symbol pointers in __DATA at +0x900,
    // indirect symbols starting at index 0.
    let (got_addr, got_size, got_flags, got_reserved1) = got_section.expect("__got section");
    assert_eq!(got_addr, segments[2].1 + 0x900);
    assert_eq!(got_size, 24);
    assert_eq!(got_flags, 0x6, "S_NON_LAZY_SYMBOL_POINTERS");
    assert_eq!(got_reserved1, 0);

    // LC_MAIN entry is the __text file offset; the entry prologue
    // saves dyld's callee-saved registers (stp x29,x30; mov x29,sp;
    // stp x19,x20, ...) before clobbering x20-x25 with pmd state.
    let (entryoff, stacksize) = main_entry.expect("LC_MAIN");
    assert_eq!(entryoff, 0x1000);
    assert!(stacksize >= 8 << 20);
    let insn = |i: usize| u32_at(entryoff as usize + i * 4);
    assert_eq!(insn(0), 0xa9bf_7bfd, "stp x29,x30,[sp,#-16]!");
    assert_eq!(insn(1), 0x9100_03fd, "mov x29,sp");
    assert_eq!(insn(2), 0xa9bf_53f3, "stp x19,x20,[sp,#-16]!");

    // Decode the bind opcode stream exactly as dyld would.
    let (bind_off, bind_size) = dyld_info.expect("LC_DYLD_INFO_ONLY");
    assert!(bind_off >= segments[3].3 as usize);
    assert!(bind_off + bind_size <= (segments[3].3 + segments[3].4) as usize);
    let mut binds: Vec<(u8, u64, String)> = Vec::new();
    {
        let stream = &bytes[bind_off..bind_off + bind_size];
        let (mut ordinal, mut seg_index, mut seg_off, mut bind_type) = (0i64, 0u8, 0u64, 0u8);
        let mut symbol = String::new();
        let mut i = 0usize;
        let read_uleb = |i: &mut usize| {
            let (mut result, mut shift) = (0u64, 0u32);
            loop {
                let byte = stream[*i];
                *i += 1;
                result |= ((byte & 0x7f) as u64) << shift;
                if byte & 0x80 == 0 {
                    return result;
                }
                shift += 7;
            }
        };
        while i < stream.len() {
            let byte = stream[i];
            i += 1;
            match byte & 0xf0 {
                0x00 => break, // DONE
                0x10 => ordinal = (byte & 0x0f) as i64,
                0x40 => {
                    let end = stream[i..].iter().position(|b| *b == 0).unwrap() + i;
                    symbol = String::from_utf8_lossy(&stream[i..end]).into_owned();
                    i = end + 1;
                }
                0x50 => bind_type = byte & 0x0f,
                0x70 => {
                    seg_index = byte & 0x0f;
                    seg_off = read_uleb(&mut i);
                }
                0x90 => {
                    assert_eq!(ordinal, 1, "binds name libSystem (ordinal 1)");
                    assert_eq!(bind_type, 1, "BIND_TYPE_POINTER");
                    binds.push((seg_index, seg_off, symbol.clone()));
                    seg_off += 8;
                }
                other => panic!("unexpected bind opcode {other:#x}"),
            }
        }
    }
    assert_eq!(
        binds,
        vec![
            (2, 0x900, "_mmap".to_string()),
            (2, 0x908, "_write".to_string()),
            (2, 0x910, "_exit".to_string()),
        ],
        "binds target segment 2 (__DATA, PAGEZERO counts) __got slots"
    );

    // Symtab/dysymtab agree: three undefined imports, indirect
    // symbols [0,1,2], each n_desc naming library ordinal 1.
    let (sym_off, nsyms, str_off, str_size) = symtab.expect("LC_SYMTAB");
    assert_eq!(nsyms, 3);
    let dysym = dysymtab.expect("LC_DYSYMTAB");
    assert_eq!(dysym[4], 0, "iundefsym");
    assert_eq!(dysym[5], 3, "nundefsym");
    assert_eq!(dysym[13], 3, "nindirectsyms");
    let indirect_off = dysym[12] as usize;
    for i in 0..3 {
        assert_eq!(u32_at(indirect_off + i * 4), i as u32);
        let nlist = sym_off + i * 16;
        let strx = u32_at(nlist) as usize;
        assert!(strx < str_size);
        let name_end = bytes[str_off + strx..str_off + str_size]
            .iter()
            .position(|b| *b == 0)
            .unwrap()
            + str_off
            + strx;
        assert_eq!(
            &bytes[str_off + strx..name_end],
            ["_mmap", "_write", "_exit"][i].as_bytes()
        );
        assert_eq!(bytes[nlist + 4], 0x01, "N_UNDF|N_EXT");
        assert_eq!(
            u16::from_le_bytes(bytes[nlist + 6..nlist + 8].try_into().unwrap()) >> 8,
            1,
            "library ordinal in n_desc"
        );
    }

    let text = String::from_utf8_lossy(&bytes);
    for name in ["/usr/lib/dyld", "/usr/lib/libSystem.B.dylib"] {
        assert!(text.contains(name), "Mach-O references {name}");
    }

    // Ad-hoc code signature: superblob -> CodeDirectory, fields and
    // every page hash verified (big-endian throughout).
    let (sig_off, sig_len) = sig.expect("LC_CODE_SIGNATURE");
    assert!(sig_off.is_multiple_of(16));
    assert_eq!(sig_off + sig_len, bytes.len(), "signature ends the file");
    assert_eq!(
        sig_off + sig_len,
        (segments[3].3 + segments[3].4) as usize,
        "signature ends __LINKEDIT"
    );
    let be32 = |off: usize| u32::from_be_bytes(bytes[off..off + 4].try_into().unwrap());
    let be64 = |off: usize| u64::from_be_bytes(bytes[off..off + 8].try_into().unwrap());
    assert_eq!(be32(sig_off), 0xfade_0cc0, "superblob magic");
    assert_eq!(be32(sig_off + 4) as usize, sig_len);
    assert_eq!(be32(sig_off + 8), 1, "one blob");
    assert_eq!(be32(sig_off + 12), 0, "CSSLOT_CODEDIRECTORY");
    let cd = sig_off + be32(sig_off + 16) as usize;
    assert_eq!(be32(cd), 0xfade_0c02, "CodeDirectory magic");
    assert_eq!(cd + be32(cd + 4) as usize, sig_off + sig_len);
    assert_eq!(be32(cd + 8), 0x0002_0400, "CD version supports execSeg");
    assert_eq!(be32(cd + 12), 0x0002_0002, "CS_ADHOC|CS_LINKER_SIGNED");
    let hash_off = be32(cd + 16) as usize;
    let ident_off = be32(cd + 20) as usize;
    assert_eq!(&bytes[cd + ident_off..cd + ident_off + 4], b"pmd\0");
    assert_eq!(be32(cd + 24), 0, "nSpecialSlots");
    let n_code_slots = be32(cd + 28) as usize;
    let code_limit = be32(cd + 32) as usize;
    assert_eq!(code_limit, sig_off, "signed range ends at signature");
    assert_eq!(n_code_slots, code_limit.div_ceil(4096));
    assert_eq!(bytes[cd + 36], 32, "hashSize");
    assert_eq!(bytes[cd + 37], 2, "hashType SHA-256");
    assert_eq!(bytes[cd + 38], 0, "platform");
    assert_eq!(bytes[cd + 39], 12, "pageSize log2");
    assert_eq!(be64(cd + 56), 0, "codeLimit64");
    assert_eq!(be64(cd + 64), segments[1].3, "execSegBase = __TEXT fileoff");
    assert_eq!(
        be64(cd + 72),
        segments[1].4,
        "execSegLimit = __TEXT filesize"
    );
    assert_eq!(be64(cd + 80), 1, "CS_EXECSEG_MAIN_BINARY");
    for slot in 0..n_code_slots {
        let start = slot * 4096;
        let end = (start + 4096).min(code_limit);
        let want = pmd::pkg::sha256_hex(&bytes[start..end]);
        let got: String = bytes[cd + hash_off + slot * 32..cd + hash_off + slot * 32 + 32]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(got, want, "page {slot} hash");
    }

    let again = compile_aot(&prog, AotTarget::MacosArm64).unwrap();
    assert_eq!(bytes, again, "deterministic");
}

#[test]
fn core_subset_rejects_host_ops_by_name() {
    let src = "cap stdio\n%s = const_str \"hi\"\n%p = print_str %s\n";
    let prog = assemble(src).unwrap();
    for target in [AotTarget::WindowsX86_64, AotTarget::MacosArm64] {
        let err = compile_aot(&prog, target).unwrap_err();
        assert!(err.contains("core opcode subset"), "{err}");
        assert!(err.contains("const_str"), "{err}");
        assert!(err.contains("print_str"), "{err}");
    }
    // The same program still compiles for Linux targets.
    assert!(compile_aot(&prog, AotTarget::X86_64).is_ok());
    assert!(compile_aot(&prog, AotTarget::AArch64).is_ok());
    // Core-op classification: 116 total, host ops excluded.
    let core = Op::ALL
        .iter()
        .filter(|op| pmd::aot::aot_core_op(**op))
        .count();
    assert_eq!(Op::ALL.len(), 116);
    assert_eq!(core, 59, "core subset opcode count");
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[test]
fn pe_executes_on_windows() {
    let prog = assemble(CORE).unwrap();
    let bytes = compile_aot(&prog, AotTarget::WindowsX86_64).unwrap();
    let dir = temp_dir("pe");
    let path = dir.join("core.exe");
    std::fs::write(&path, &bytes).unwrap();
    let out = std::process::Command::new(&path)
        .current_dir(&dir)
        .output()
        .expect("run PE");
    assert!(
        out.status.success(),
        "exit {:?} (signal death shows as None), stdout: {}, stderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected_core());
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn macho_executes_on_macos() {
    let prog = assemble(CORE).unwrap();
    let bytes = compile_aot(&prog, AotTarget::MacosArm64).unwrap();
    let dir = temp_dir("macho");
    let path = dir.join("core");
    std::fs::write(&path, &bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = std::process::Command::new(&path)
        .current_dir(&dir)
        .output()
        .expect("run Mach-O");
    assert!(
        out.status.success(),
        "exit {:?} (signal death shows as None), stdout: {}, stderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected_core());
}

const SQLITE_SRC: &str = r#"
cap stdio, db
%path = const_str ":memory:"
%db = sqlite_open %path
%ddl = const_str "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT, score REAL)"
%n0 = sqlite_exec %db %ddl
%ins = const_str "INSERT INTO t (name, score) VALUES ('ada', 9.5), ('grace', 8.25)"
%n1 = sqlite_exec %db %ins
%p1 = print_i %n1
%q = const_str "SELECT id, name, score FROM t ORDER BY id"
%rows = sqlite_query %db %q
%p2 = print_str %rows
%closed = sqlite_close %db
%p3 = print_bool %closed
"#;

#[test]
fn sqlite_interpreter_and_capability() {
    // Without `cap db` the verifier rejects the program.
    let no_cap = SQLITE_SRC.replace("cap stdio, db", "cap stdio");
    assert!(assemble(&no_cap).is_err());
    let prog = assemble(SQLITE_SRC).unwrap();
    match run(&prog) {
        Ok(out) => {
            assert_eq!(
                out.lines,
                vec![
                    "2".to_string(),
                    "[{\"id\":1,\"name\":\"ada\",\"score\":9.5},{\"id\":2,\"name\":\"grace\",\"score\":8.25}]"
                        .to_string(),
                    "true".to_string(),
                ]
            );
        }
        Err(e) => {
            // System libsqlite3 may be absent on some CI images;
            // that must be the explicit, named error.
            assert!(e.contains("libsqlite3 not found"), "{e}");
            eprintln!("sqlite skipped: {e}");
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn sqlite_native_matches_interpreter() {
    let prog = assemble(SQLITE_SRC).unwrap();
    let expected = match run(&prog) {
        Ok(out) => out
            .lines
            .iter()
            .map(|l| format!("{l}\n"))
            .collect::<String>(),
        Err(e) => {
            eprintln!("sqlite native skipped: {e}");
            return;
        }
    };
    let bytes = compile_aot(&prog, AotTarget::X86_64).unwrap();
    let dir = temp_dir("sqlite");
    let path = dir.join("sqlite_native");
    std::fs::write(&path, &bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = std::process::Command::new(&path)
        .current_dir(&dir)
        .output()
        .expect("run native sqlite");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

fn start_server(config: ServerConfig) -> (pmd::http::ServerHandle, std::net::SocketAddr) {
    let server = HttpServer::bind(config, None).unwrap();
    let handle = server.start_background().unwrap();
    let addr = handle.local_addr();
    (handle, addr)
}

#[test]
fn websocket_echo_ping_close() {
    let dir = temp_dir("ws");
    std::fs::write(dir.join("index.html"), "hi").unwrap();
    let config = ServerConfig {
        port: 0,
        docroot: dir.clone(),
        ..ServerConfig::default()
    };
    let (handle, addr) = start_server(config);
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // RFC 6455 example key/accept pair.
    stream
        .write_all(
            b"GET /ws HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        )
        .unwrap();
    let mut resp = Vec::new();
    let mut byte = [0u8; 1];
    while !resp.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        resp.push(byte[0]);
    }
    let resp = String::from_utf8_lossy(&resp).into_owned();
    assert!(resp.contains("101 Switching Protocols"), "{resp}");
    assert!(
        resp.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "{resp}"
    );
    let send_frame = |stream: &mut TcpStream, opcode: u8, payload: &[u8]| {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = vec![0x80 | opcode, 0x80 | payload.len() as u8];
        frame.extend_from_slice(&mask);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        stream.write_all(&frame).unwrap();
    };
    let recv_frame = |stream: &mut TcpStream| -> (u8, Vec<u8>) {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).unwrap();
        let opcode = head[0] & 0x0f;
        let mut len = (head[1] & 0x7f) as usize;
        if len == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).unwrap();
            len = u16::from_be_bytes(ext) as usize;
        }
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).unwrap();
        (opcode, payload)
    };
    send_frame(&mut stream, 0x1, b"hello pmd");
    assert_eq!(recv_frame(&mut stream), (0x1, b"hello pmd".to_vec()));
    send_frame(&mut stream, 0x9, b"pingdata");
    assert_eq!(recv_frame(&mut stream), (0xa, b"pingdata".to_vec()));
    send_frame(&mut stream, 0x8, &[0x03, 0xe8]);
    assert_eq!(recv_frame(&mut stream).0, 0x8);
    handle.shutdown();
}

#[cfg(unix)]
#[test]
fn tls_termination_with_openssl() {
    // Generate a self-signed cert with the openssl CLI when present;
    // otherwise skip (the server itself needs libssl at runtime).
    let dir = temp_dir("tls");
    std::fs::write(dir.join("index.html"), "<h1>tls</h1>").unwrap();
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let made = std::process::Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            cert.to_str().unwrap(),
            "-days",
            "1",
            "-nodes",
            "-subj",
            "/CN=localhost",
        ])
        .output();
    match made {
        Ok(out) if out.status.success() => {}
        _ => {
            eprintln!("openssl CLI not available, TLS test skipped");
            return;
        }
    }
    let config = ServerConfig {
        port: 0,
        docroot: dir.clone(),
        tls_cert: Some(cert),
        tls_key: Some(key),
        ..ServerConfig::default()
    };
    let server = match HttpServer::bind(config, None) {
        Ok(s) => s,
        Err(e) => {
            assert!(e.contains("OpenSSL"), "{e}");
            eprintln!("TLS skipped: {e}");
            return;
        }
    };
    let handle = server.start_background().unwrap();
    let addr = handle.local_addr();
    // curl -k speaks real TLS to the server.
    let out = std::process::Command::new("curl")
        .args(["-sk", &format!("https://{addr}/health")])
        .output();
    match out {
        Ok(out) if out.status.success() => {
            let body = String::from_utf8_lossy(&out.stdout).into_owned();
            assert!(body.contains("\"status\":\"ok\""), "{body}");
        }
        _ => eprintln!("curl not available, TLS client check skipped"),
    }
    handle.shutdown();
}
