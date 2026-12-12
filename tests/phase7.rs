//! Phase 7: HTTP completion (keep-alive, custom handler headers,
//! chunked request/response, gzip) and language completion (closures
//! with captures, module globals/constants, `result_i64` + try, and
//! capability-gated C-ABI FFI). Language programs are checked in the
//! interpreter and as AOT native binaries (x86_64 executed directly,
//! AArch64 under qemu-aarch64 when available; FFI AArch64 binaries
//! additionally need an AArch64 dynamic linker, so execution there is
//! best-effort and compilation is always checked).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::Duration;

use pmd::http::{gzip_compress, HttpServer, ServerConfig, ServerHandle};
use pmd::{aot_supported_op, assemble, compile_aot, decompile, run, AotTarget, Op, Program};

#[cfg(target_os = "macos")]
const LIBC: &str = "libSystem.B.dylib";
#[cfg(target_os = "windows")]
const LIBC: &str = "msvcrt.dll";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const LIBC: &str = "libc.so.6";

const LANG_SRC: &str = r#"
cap stdio, ffi
global counter i64 10
const greeting str "hi"
fn add_cap(i64) -> i64 captures(i64, str) {
  %x = param 0
  %base = capture 0
  %tag = capture 1
  %n = str_len %tag
  %r = add_i %x %base
  %r2 = add_i %r %n
  %out = return %r2
}
fn apply(closure, i64) -> i64 {
  %cl = param 0
  %x = param 1
  %r = call_closure %cl %x
  %out = return %r
}
fn make_adder(i64) -> closure {
  %base = param 0
  %tag = const_str "!"
  %cl = closure_new add_cap %base %tag
  %out = return %cl
}
fn bump(i64) -> i64 {
  %d = param 0
  %cur = global_get counter
  %next = add_i %cur %d
  %set = global_set counter %next
  %out = return %next
}
fn checked(i64) -> result_i64 {
  %x = param 0
  %zero = const_i64 0
  %neg = cmp_lt_i %x %zero
  %j = jump_if_false %neg ok_path
  %msg = const_str "negative"
  %err = result_err %msg
  %r1 = return %err
  label ok_path:
  %two = const_i64 2
  %v = mul_i %x %two
  %ok = result_ok %v
  %r2 = return %ok
}
fn chain(i64) -> result_i64 {
  %x = param 0
  %r = call checked %x
  %v = result_try %r
  %one = const_i64 1
  %v2 = add_i %v %one
  %ok = result_ok %v2
  %out = return %ok
}
%g = global_get greeting
%p0 = print_str %g
%base = const_i64 40
%cl = closure_new add_cap %base %g
%two = const_i64 2
%r = call apply %cl %two
%p1 = print_i %r
%adder = call make_adder %base
%r2 = call_closure %adder %two
%p1b = print_i %r2
%b1 = call bump %two
%p2 = print_i %b1
%b2 = call bump %two
%p3 = print_i %b2
%five = const_i64 5
%cr = call chain %five
%cv = result_unwrap %cr
%p4 = print_i %cv
%neg = const_i64 -3
%er = call chain %neg
%isok = result_is_ok %er
%p5 = print_bool %isok
%em = result_err_msg %er
%p6 = print_str %em
%def = const_i64 99
%uv = result_unwrap_or %er %def
%p7 = print_i %uv
%abs = ffi_call_i64 "__LIBC__" "abs" "w:i" %neg
%p8 = print_i %abs
%hello = const_str "hello pmd"
%len = ffi_call_i64 "__LIBC__" "strlen" "i:s" %hello
%p9 = print_i %len
%err_no = const_i64 2
%err_text = ffi_call_str "__LIBC__" "strerror" "s:i" %err_no
%p10 = print_str %err_text
"#;

const LANG_EXPECTED: &str =
    "hi\n44\n43\n12\n14\n11\nfalse\nnegative\n99\n3\n9\nNo such file or directory\n";

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "pmd_phase7_{}_{}_{}_{}",
        std::process::id(),
        name,
        nanos,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_executable(path: &PathBuf, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("write binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod +x");
    }
}

fn run_executable(cmd: &mut Command) -> Output {
    for attempt in 0..50 {
        match cmd.output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("run native binary: {e}"),
        }
    }
    unreachable!()
}

fn qemu_aarch64() -> Option<String> {
    if let Ok(v) = std::env::var("PMD_QEMU_AARCH64") {
        if !v.is_empty() {
            return Some(v);
        }
    }
    for cand in ["qemu-aarch64-static", "qemu-aarch64"] {
        if Command::new(cand)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(cand.to_string());
        }
    }
    None
}

/// Compile for both targets; execute x86_64 natively and AArch64
/// under qemu when available. `ffi` programs need a dynamic linker
/// for the target, so an AArch64 execution failure there is reported
/// but not fatal (compilation and ELF shape are still checked).
fn assert_native_matches(name: &str, prog: &Program, expected: &str, ffi: bool) {
    let dir = temp_dir(name);
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        let bytes =
            compile_aot(prog, target).unwrap_or_else(|e| panic!("{name}/{target:?}: compile: {e}"));
        assert_eq!(&bytes[0..4], b"\x7fELF", "{name}/{target:?}");
        if ffi {
            // Dynamic ELF: PT_INTERP must be present.
            assert!(
                bytes.windows(9).any(|w| w == b"libc.so.6"),
                "{name}/{target:?}: FFI binary must need libc.so.6"
            );
        }
        let path = dir.join(format!("prog_{}", target.name()));
        write_executable(&path, &bytes);
        let out = match target {
            AotTarget::X86_64 => {
                if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
                    continue;
                }
                run_executable(Command::new(&path).current_dir(&dir))
            }
            AotTarget::WindowsX86_64 | AotTarget::MacosArm64 => continue,
            AotTarget::AArch64 => match qemu_aarch64() {
                Some(qemu) => run_executable(Command::new(qemu).arg(&path).current_dir(&dir)),
                None => {
                    eprintln!("{name}: qemu-aarch64 not available, AArch64 execution skipped");
                    continue;
                }
            },
        };
        if ffi && target == AotTarget::AArch64 && !out.status.success() {
            eprintln!(
                "{name}: AArch64 FFI execution unavailable here (needs AArch64 ld.so/libc): {}",
                String::from_utf8_lossy(&out.stderr)
            );
            continue;
        }
        assert!(
            out.status.success(),
            "{name}/{target:?}: exit {:?}, stderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            expected,
            "{name}/{target:?}: native stdout vs expected"
        );
    }
}

#[test]
fn language_phase7_interpreter_and_native() {
    let prog = assemble(&LANG_SRC.replace("__LIBC__", LIBC)).expect("assemble");
    let out = run(&prog).expect("interpreter");
    let text: String = out.lines.iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(text, LANG_EXPECTED);
    assert_native_matches("lang", &prog, LANG_EXPECTED, true);
}

#[test]
fn new_opcodes_all_aot_supported_and_covered() {
    assert_eq!(Op::ALL.len(), 116);
    for op in Op::ALL {
        assert!(aot_supported_op(*op), "{} must be AOT-supported", op.name());
    }
    let prog = assemble(&LANG_SRC.replace("__LIBC__", LIBC)).unwrap();
    let used: Vec<Op> = prog.frames.iter().map(|f| f.op).collect();
    for op in [
        Op::ClosureNew,
        Op::Capture,
        Op::CallClosure,
        Op::GlobalGet,
        Op::GlobalSet,
        Op::ResultOk,
        Op::ResultErr,
        Op::ResultIsOk,
        Op::ResultUnwrap,
        Op::ResultUnwrapOr,
        Op::ResultErrMsg,
        Op::ResultTry,
        Op::FfiCallI64,
        Op::FfiCallStr,
    ] {
        assert!(
            used.contains(&op),
            "phase7 program must exercise {}",
            op.name()
        );
    }
}

#[test]
fn binary_format_roundtrip_with_captures_and_globals() {
    let prog = assemble(&LANG_SRC.replace("__LIBC__", LIBC)).unwrap();
    let bytes = prog.encode();
    let decoded = Program::decode(&bytes).expect("decode 1.2");
    assert_eq!(decoded.globals.len(), 2);
    assert_eq!(decoded.functions[0].captures.len(), 2);
    let out = run(&decoded).expect("run decoded");
    let text: String = out.lines.iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(text, LANG_EXPECTED);
    // Decompile re-assembles and runs identically.
    let listing = decompile(&prog);
    assert!(listing.contains("captures(i64, str)"), "{listing}");
    assert!(listing.contains("global counter i64 10"), "{listing}");
    assert!(listing.contains("const greeting str \"hi\""), "{listing}");
    let re = assemble(&listing).expect("re-assemble decompiled");
    let out = run(&re).expect("run re-assembled");
    let text: String = out.lines.iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(text, LANG_EXPECTED);
}

#[test]
fn verifier_rejects_phase7_misuse() {
    // FFI without the capability.
    let err = assemble(&format!(
        "cap stdio\n%x = const_i64 -1\n%r = ffi_call_i64 \"{LIBC}\" \"abs\" \"w:i\" %x\n%p = print_i %r\n"
    ))
    .unwrap_err();
    assert!(err.contains("ffi"), "{err}");
    // Plain call to a capturing function.
    let err = assemble(
        "cap stdio\nfn f(i64) -> i64 captures(i64) {\n  %x = param 0\n  %c = capture 0\n  %r = add_i %x %c\n  %o = return %r\n}\n%one = const_i64 1\n%r = call f %one\n%p = print_i %r\n",
    )
    .unwrap_err();
    assert!(err.contains("closure"), "{err}");
    // global_set on a const.
    let err = assemble(
        "cap stdio\nconst limit i64 3\n%v = const_i64 4\n%s = global_set limit %v\n%p = print_i %s\n",
    )
    .unwrap_err();
    assert!(err.contains("const"), "{err}");
    // result_try in a function that does not return result_i64.
    let err = assemble(
        "cap stdio\nfn f(i64) -> i64 {\n  %x = param 0\n  %r = result_ok %x\n  %v = result_try %r\n  %o = return %v\n}\n%one = const_i64 1\n%r = call f %one\n%p = print_i %r\n",
    )
    .unwrap_err();
    assert!(err.contains("result_try"), "{err}");
    // Closure target with the wrong signature.
    let err = assemble(
        "cap stdio\nfn f(str) -> str {\n  %x = param 0\n  %o = return %x\n}\n%cl = closure_new f\n%one = const_i64 1\n%r = call_closure %cl %one\n%p = print_i %r\n",
    )
    .unwrap_err();
    assert!(err.contains("closure"), "{err}");
    // Capture lane mismatch.
    let err = assemble(
        "cap stdio\nfn f(i64) -> i64 captures(str) {\n  %x = param 0\n  %c = capture 0\n  %n = str_len %c\n  %r = add_i %x %n\n  %o = return %r\n}\n%one = const_i64 1\n%cl = closure_new f %one\n%r = call_closure %cl %one\n%p = print_i %r\n",
    )
    .unwrap_err();
    assert!(err.contains("capture"), "{err}");
}

#[test]
fn result_unwrap_err_is_runtime_error_everywhere() {
    let src = "cap stdio\n%msg = const_str \"boom\"\n%r = result_err %msg\n%v = result_unwrap %r\n%p = print_i %v\n";
    let prog = assemble(src).unwrap();
    let err = run(&prog).unwrap_err();
    assert!(err.contains("result_unwrap on Err: boom"), "{err}");
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let dir = temp_dir("unwrap");
        let bytes = compile_aot(&prog, AotTarget::X86_64).unwrap();
        let path = dir.join("prog");
        write_executable(&path, &bytes);
        let out = run_executable(&mut Command::new(&path));
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("result_unwrap on Err: boom"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn ffi_errors_are_deterministic() {
    let src = "cap stdio, ffi\n%x = const_i64 1\n%r = ffi_call_i64 \"libpmd-does-not-exist.so\" \"abs\" \"w:i\" %x\n%p = print_i %r\n";
    let prog = assemble(src).unwrap();
    let err = run(&prog).unwrap_err();
    assert!(err.contains("ffi load"), "{err}");
    // The system library name is per-platform (libSystem.B.dylib on
    // macOS, msvcrt.dll on Windows, libc.so.6 on Linux); hardcoding
    // the Linux name made this fail to load on macOS/Windows before
    // the missing-symbol check was ever reached.
    let src = "cap stdio, ffi\n%x = const_i64 1\n%r = ffi_call_i64 \"__LIBC__\" \"pmd_no_such_symbol\" \"w:i\" %x\n%p = print_i %r\n";
    let prog = assemble(&src.replace("__LIBC__", LIBC)).unwrap();
    let err = run(&prog).unwrap_err();
    assert!(err.contains("not found"), "{err}");
}

// ---------- HTTP ----------

struct Fixture {
    handle: Option<ServerHandle>,
    addr: SocketAddr,
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const HANDLER_SRC: &str = r#"
cap net, stdio
fn handle(str, str, str, str, str) -> str {
  %method = param 0
  %path = param 1
  %query = param 2
  %body = param 3
  %headers = param 4
  %echo = const_str "/echo"
  %chunk = const_str "/chunked"
  %is_echo = str_eq %path %echo
  %j1 = jump_if_false %is_echo not_echo
  %pre = const_str "200\ntext/plain\n@header X-Echo: yes\n@header Cache-Control: max-age=60\n"
  %resp = str_concat %pre %body
  %r1 = return %resp
  label not_echo:
  %is_chunk = str_eq %path %chunk
  %j2 = jump_if_false %is_chunk pass
  %resp2 = const_str "200\ntext/plain\n@header X-Pmd-Transfer: chunked\nchunked-body-0123456789"
  %r2 = return %resp2
  label pass:
  %zero = const_str "0\ntext/plain\n"
  %r3 = return %zero
}
%hint = const_str "web"
%p = print_str %hint
"#;

fn start_server(configure: impl FnOnce(&mut ServerConfig)) -> Fixture {
    let root = temp_dir("site");
    let public = root.join("public");
    std::fs::create_dir_all(&public).unwrap();
    std::fs::write(public.join("index.html"), "<h1>home</h1>").unwrap();
    std::fs::write(
        public.join("big.txt"),
        "pmd gzip test line 0123456789\n".repeat(200),
    )
    .unwrap();
    let prog = assemble(HANDLER_SRC).unwrap();
    let mut config = ServerConfig {
        port: 0,
        docroot: public,
        ..ServerConfig::default()
    };
    configure(&mut config);
    let server = HttpServer::bind(config, Some(prog)).unwrap();
    let handle = server.start_background().unwrap();
    let addr = handle.local_addr();
    Fixture {
        handle: Some(handle),
        addr,
        root,
    }
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
}

/// Read exactly one response from a keep-alive stream, honoring
/// Content-Length and chunked framing. Returns leftover bytes that
/// belong to the next response.
fn read_response(stream: &mut TcpStream, pending: &mut Vec<u8>) -> Resp {
    let mut buf = std::mem::take(pending);
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = stream.read(&mut chunk).expect("read headers");
        assert!(n > 0, "connection closed before response headers");
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .expect("status line");
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect();
    let mut rest = buf[header_end..].to_vec();
    let chunked = headers
        .iter()
        .any(|(n, v)| n == "transfer-encoding" && v == "chunked");
    let body = if chunked {
        let mut body = Vec::new();
        loop {
            // chunk-size line
            let line_end = loop {
                if let Some(pos) = rest.windows(2).position(|w| w == b"\r\n") {
                    break pos;
                }
                let n = stream.read(&mut chunk).expect("read chunk size");
                assert!(n > 0, "closed mid-chunked-response");
                rest.extend_from_slice(&chunk[..n]);
            };
            let size = usize::from_str_radix(String::from_utf8_lossy(&rest[..line_end]).trim(), 16)
                .expect("chunk size");
            rest.drain(..line_end + 2);
            if size == 0 {
                // trailer terminator
                while rest.len() < 2 {
                    let n = stream.read(&mut chunk).expect("read trailer");
                    rest.extend_from_slice(&chunk[..n]);
                }
                assert_eq!(&rest[..2], b"\r\n");
                rest.drain(..2);
                break;
            }
            while rest.len() < size + 2 {
                let n = stream.read(&mut chunk).expect("read chunk");
                assert!(n > 0, "closed mid-chunk");
                rest.extend_from_slice(&chunk[..n]);
            }
            body.extend_from_slice(&rest[..size]);
            rest.drain(..size + 2);
        }
        body
    } else {
        let len: usize = headers
            .iter()
            .find(|(n, _)| n == "content-length")
            .and_then(|(_, v)| v.parse().ok())
            .unwrap_or(0);
        while rest.len() < len {
            let n = stream.read(&mut chunk).expect("read body");
            assert!(n > 0, "closed mid-body");
            rest.extend_from_slice(&chunk[..n]);
        }
        let body = rest[..len].to_vec();
        rest.drain(..len);
        body
    };
    *pending = rest;
    Resp {
        status,
        headers,
        body,
    }
}

fn connect(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

#[test]
fn http_keep_alive_two_requests_one_connection() {
    let fx = start_server(|_| {});
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let first = read_response(&mut stream, &mut pending);
    assert_eq!(first.status, 200);
    assert_eq!(first.header("connection"), Some("keep-alive"));
    assert!(first.text().contains("home"));
    stream
        .write_all(b"GET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let second = read_response(&mut stream, &mut pending);
    assert_eq!(second.status, 200);
    assert_eq!(second.header("connection"), Some("close"));
    assert!(second.text().contains("\"status\":\"ok\""));
    // Server closes after Connection: close.
    let mut tail = [0u8; 16];
    assert_eq!(stream.read(&mut tail).unwrap(), 0);
}

#[test]
fn http_keep_alive_limit_and_http10() {
    let fx = start_server(|c| c.max_requests_per_connection = 2);
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    for i in 0..2 {
        stream
            .write_all(b"GET /health HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let resp = read_response(&mut stream, &mut pending);
        assert_eq!(resp.status, 200);
        if i == 0 {
            assert_eq!(resp.header("connection"), Some("keep-alive"));
        } else {
            assert_eq!(resp.header("connection"), Some("close"));
        }
    }
    // HTTP/1.0 defaults to close.
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: x\r\n\r\n")
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.header("connection"), Some("close"));
}

#[test]
fn http_custom_headers_and_chunked_both_ways() {
    let fx = start_server(|_| {});
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    // Chunked request body with an extension and a trailer.
    stream
        .write_all(
            b"POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5;ext=1\r\nhello\r\n6\r\n world\r\n0\r\nX-Trailer: 1\r\n\r\n",
        )
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("x-echo"), Some("yes"));
    assert_eq!(resp.header("cache-control"), Some("max-age=60"));
    assert_eq!(resp.text(), "hello world");
    // Chunked response on the same connection.
    stream
        .write_all(b"GET /chunked HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("transfer-encoding"), Some("chunked"));
    assert_eq!(resp.header("content-length"), None);
    assert_eq!(resp.text(), "chunked-body-0123456789");
}

#[test]
fn http_chunked_with_content_length_rejected() {
    let fx = start_server(|_| {});
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    stream
        .write_all(
            b"POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n0\r\n\r\n",
        )
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.status, 400);
}

#[test]
fn http_gzip_response_and_head() {
    let fx = start_server(|_| {});
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    stream
        .write_all(b"GET /big.txt HTTP/1.1\r\nHost: x\r\nAccept-Encoding: gzip\r\n\r\n")
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-encoding"), Some("gzip"));
    assert_eq!(resp.header("vary"), Some("Accept-Encoding"));
    let plain = "pmd gzip test line 0123456789\n".repeat(200);
    assert!(resp.body.len() < plain.len() / 4, "gzip must shrink");
    assert_eq!(resp.body, gzip_compress(plain.as_bytes()));
    // Real decoder check when python3 is available.
    if let Ok(out) = Command::new("python3")
        .args([
            "-c",
            "import gzip,sys; sys.stdout.buffer.write(gzip.decompress(sys.stdin.buffer.read()))",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child.stdin.take().unwrap().write_all(&resp.body).unwrap();
            child.wait_with_output()
        })
    {
        assert!(out.status.success(), "python gzip decode");
        assert_eq!(out.stdout, plain.as_bytes());
    }
    // No Accept-Encoding: identity body.
    stream
        .write_all(b"GET /big.txt HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.header("content-encoding"), None);
    assert_eq!(resp.text(), plain);
    // HEAD keeps working (headers only, connection close).
    let mut stream = connect(fx.addr);
    stream
        .write_all(b"HEAD / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let head = String::from_utf8_lossy(&raw).to_string();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.contains("Content-Length: 13"), "{head}");
    assert!(!head.contains("<h1>home</h1>"), "{head}");
}

#[test]
fn http_404_405_unchanged() {
    let fx = start_server(|_| {});
    let mut stream = connect(fx.addr);
    let mut pending = Vec::new();
    stream
        .write_all(b"GET /nope HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    assert_eq!(read_response(&mut stream, &mut pending).status, 404);
    stream
        .write_all(b"TRACE / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let resp = read_response(&mut stream, &mut pending);
    assert_eq!(resp.status, 405);
    assert!(resp.header("allow").is_some());
}
