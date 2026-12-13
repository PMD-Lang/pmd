//! Pmd native runtime (Phase 6, FFI added Phase 7): the host-operation half of the AOT
//! compiler, as position-independent native code embedded into every
//! AOT binary that needs it.
//!
//! Original clean-room implementation by Pham Van Thuong. The AOT
//! compiler (`src/aot.rs`) emits native machine code for every frame;
//! frames whose opcode needs host services (strings/bytes, JSON,
//! file/time/random, `print_str`, routing helpers) call the single
//! entry point `pmd_rt` here. This is a runtime library in the usual
//! compiler sense (like libgcc/compiler-rt): it implements primitive
//! operations, it does not interpret Pmd frames.
//!
//! Build: see `runtime/build_runtime.py`, which compiles this file
//! with rustc for x86_64 and AArch64 (no_std, panic=abort, PIC,
//! `-nostdlib -shared -Bsymbolic-functions`), verifies that the only
//! dynamic relocations are RELATIVE ones, and extracts a flat image
//! plus relocation table into `src/rt_x86_64.bin` /
//! `src/rt_aarch64.bin`. The AOT compiler embeds that image in the
//! output ELF and applies the relocations for its load address.
//! There is no dynamic linker, no libc, and no writable static state
//! in this runtime: all state lives in the caller-supplied context.
//!
//! ABI: `pmd_rt(ctx)` where ctx is an array of u64 cells in the
//! output binary's writable data page:
//!   [0] heap_end   [1] heap_cur (bump allocator cursor, in/out)
//!   [2] rng_state  (SplitMix64 state, in/out; starts at 0)
//!   [3] op         (Pmd opcode byte, see SPEC.md section 6)
//!   [4] pc         (frame index, for error messages)
//!   [5] dst        (pointer to the destination 16-byte slot)
//!   [6] a          (pointer to operand slot A, or null)
//!   [7] b          (pointer to operand slot B, or null)
//!   [8] c          (pointer to operand slot C, or null)
//!   [9] imm_ptr    (constant string/bytes pool pointer, or null)
//!   [10] imm_len   (constant pool byte length)
//!   [11] dlopen    (FFI only: GOT-resolved libc dlopen address)
//!   [12] dlsym     (FFI only)
//!   [13] dlerror   (FFI only)
//! A slot is two u64 words: word0 = scalar bits / heap pointer,
//! word1 = byte length for str/bytes (0 for scalars and JSON).
//! On a runtime error this code writes
//! `pmd runtime error: frame {pc}: {message}` to stderr and exits 1,
//! exactly like the hand-written AOT error stubs; it never returns
//! an error code. Capabilities were already checked by the verifier
//! at compile time, so no capability checks happen here.
//!
//! JSON values are immutable heap nodes of 32 bytes:
//!   [tag, x, y, z] with tag 0=null, 1=bool (x=0/1), 2=number
//!   (x=f64 bits), 3=string (x=ptr, y=len), 4=array (x=ptr to an
//!   array of node pointers, y=len), 5=object (x=ptr to an array of
//!   24-byte entries [key_ptr, key_len, value_node], y=len).
//! `json_push` / `json_set` copy the container (copy-on-write), so
//! sharing nodes between slots is safe. Nothing is ever freed; the
//! heap is the AOT bump allocator's 1 GiB anonymous mmap.

#![no_std]
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::fmt::{self, Write as _};

const MAX_STRING_BYTES: usize = 16 * 1024 * 1024;
const MAX_JSON_DEPTH: usize = 128;

// Opcode bytes (SPEC.md section 6). Only the host-operation opcodes
// are dispatched here; the rest are emitted as inline native code
// by the AOT compiler and never reach this entry point.
mod op {
    pub const CONST_STR: u64 = 0x05;
    pub const CONST_BYTES: u64 = 0x06;
    pub const STR_LEN: u64 = 0x70;
    pub const BYTES_LEN: u64 = 0x71;
    pub const STR_CONCAT: u64 = 0x72;
    pub const BYTES_CONCAT: u64 = 0x73;
    pub const STR_EQ: u64 = 0x74;
    pub const STR_CMP: u64 = 0x75;
    pub const BYTES_EQ: u64 = 0x76;
    pub const STR_TO_BYTES: u64 = 0x77;
    pub const BYTES_TO_STR: u64 = 0x78;
    pub const I64_TO_STR: u64 = 0x79;
    pub const F64_TO_STR: u64 = 0x7a;
    pub const STR_TO_I64: u64 = 0x7b;
    pub const STR_TO_F64: u64 = 0x7c;
    pub const PRINT_STR: u64 = 0x7d;
    pub const STR_SLICE: u64 = 0x7e;
    pub const BYTES_SLICE: u64 = 0x7f;
    pub const BYTES_GET: u64 = 0x80;
    pub const STR_CONTAINS: u64 = 0x81;
    pub const JSON_PARSE: u64 = 0xa0;
    pub const JSON_STRINGIFY: u64 = 0xa1;
    pub const JSON_TYPE: u64 = 0xa2;
    pub const JSON_GET: u64 = 0xa3;
    pub const JSON_AT: u64 = 0xa4;
    pub const JSON_LEN: u64 = 0xa5;
    pub const JSON_AS_I64: u64 = 0xa6;
    pub const JSON_AS_F64: u64 = 0xa7;
    pub const JSON_AS_STR: u64 = 0xa8;
    pub const JSON_AS_BOOL: u64 = 0xa9;
    pub const JSON_NULL: u64 = 0xaa;
    pub const JSON_FROM_I64: u64 = 0xab;
    pub const JSON_FROM_F64: u64 = 0xac;
    pub const JSON_FROM_STR: u64 = 0xad;
    pub const JSON_FROM_BOOL: u64 = 0xae;
    pub const JSON_PUSH: u64 = 0xaf;
    pub const JSON_SET: u64 = 0xb0;
    pub const TIME_NOW_MS: u64 = 0xb8;
    pub const RANDOM_SEED: u64 = 0xb9;
    pub const RANDOM_NEXT_I64: u64 = 0xba;
    pub const RANDOM_RANGE: u64 = 0xbb;
    pub const RANDOM_F64: u64 = 0xbc;
    pub const FILE_READ_STR: u64 = 0xbd;
    pub const FILE_WRITE_STR: u64 = 0xbe;
    pub const FILE_APPEND_STR: u64 = 0xbf;
    pub const FILE_EXISTS: u64 = 0xc0;
    pub const STR_STARTS_WITH: u64 = 0xc1;
    pub const STR_ENDS_WITH: u64 = 0xc2;
    pub const STR_INDEX_OF: u64 = 0xc3;
    pub const JSON_VALID: u64 = 0xc4;
    pub const FFI_CALL_I64: u64 = 0xd1;
    pub const FFI_CALL_STR: u64 = 0xd2;
    pub const SQLITE_OPEN: u64 = 0xd3;
    pub const SQLITE_EXEC: u64 = 0xd4;
    pub const SQLITE_QUERY: u64 = 0xd5;
    pub const SQLITE_CLOSE: u64 = 0xd6;
    /// Internal code (not a language opcode): the AOT compiler
    /// routes `print_f` here for exact shortest-round-trip f64
    /// formatting, matching the interpreter digit for digit.
    pub const PRINT_F_INTERNAL: u64 = 0xf0;
}

// ---- raw Linux syscalls (no libc) ----

#[cfg(target_arch = "x86_64")]
mod sys {
    pub const READ: i64 = 0;
    pub const WRITE: i64 = 1;
    pub const CLOSE: i64 = 3;
    pub const FSTAT: i64 = 5;
    pub const EXIT: i64 = 60;
    pub const CLOCK_GETTIME: i64 = 228;
    pub const OPENAT: i64 = 257;
    pub const NEWFSTATAT: i64 = 262;
}

#[cfg(target_arch = "aarch64")]
mod sys {
    pub const READ: i64 = 63;
    pub const WRITE: i64 = 64;
    pub const CLOSE: i64 = 57;
    pub const FSTAT: i64 = 80;
    pub const EXIT: i64 = 93;
    pub const CLOCK_GETTIME: i64 = 113;
    pub const OPENAT: i64 = 56;
    pub const NEWFSTATAT: i64 = 79;
}

#[inline(always)]
unsafe fn syscall6(nr: i64, a1: i64, a2: i64, a3: i64, a4: i64, a5: i64, a6: i64) -> i64 {
    let ret: i64;
    #[cfg(target_arch = "x86_64")]
    core::arch::asm!(
        "syscall",
        inlateout("rax") nr => ret,
        in("rdi") a1,
        in("rsi") a2,
        in("rdx") a3,
        in("r10") a4,
        in("r8") a5,
        in("r9") a6,
        lateout("rcx") _,
        lateout("r11") _,
        options(nostack)
    );
    #[cfg(target_arch = "aarch64")]
    core::arch::asm!(
        "svc 0",
        in("x8") nr,
        inlateout("x0") a1 => ret,
        in("x1") a2,
        in("x2") a3,
        in("x3") a4,
        in("x4") a5,
        in("x5") a6,
        options(nostack)
    );
    ret
}

unsafe fn sys_write_all(fd: i64, ptr: *const u8, len: usize) -> bool {
    let mut done = 0usize;
    while done < len {
        let n = syscall6(
            sys::WRITE,
            fd,
            ptr.add(done) as i64,
            (len - done) as i64,
            0,
            0,
            0,
        );
        if n <= 0 {
            return false;
        }
        done += n as usize;
    }
    true
}

fn sys_exit(code: i64) -> ! {
    unsafe {
        syscall6(sys::EXIT, code, 0, 0, 0, 0, 0);
    }
    loop {
        core::hint::spin_loop();
    }
}

// ---- context / runtime state ----

#[repr(C)]
pub struct Ctx {
    heap_end: u64,
    heap_cur: u64,
    rng_state: u64,
    op: u64,
    pc: u64,
    dst: *mut u64,
    a: *const u64,
    b: *const u64,
    c: *const u64,
    imm_ptr: *const u8,
    imm_len: u64,
    dlopen: u64,
    dlsym: u64,
    dlerror: u64,
}

struct Rt {
    ctx: *mut Ctx,
}

struct FdWriter(i64);

impl fmt::Write for FdWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        unsafe {
            sys_write_all(self.0, s.as_ptr(), s.len());
        }
        Ok(())
    }
}

impl Rt {
    fn pc(&self) -> u64 {
        unsafe { (*self.ctx).pc }
    }

    /// Deterministic runtime error: message on stderr, exit 1.
    /// The message body matches the interpreter's error text.
    fn fail(&self, args: fmt::Arguments) -> ! {
        let mut w = FdWriter(2);
        let _ = write!(w, "pmd runtime error: frame {}: ", self.pc());
        let _ = w.write_fmt(args);
        let _ = w.write_str("\n");
        sys_exit(1)
    }

    fn alloc(&self, size: usize) -> *mut u8 {
        unsafe {
            let ctx = &mut *self.ctx;
            let cur = ctx.heap_cur;
            let next = cur
                .checked_add((size as u64).saturating_add(15) & !15)
                .unwrap_or(u64::MAX);
            if next > ctx.heap_end {
                self.fail(format_args!("out of memory (AOT heap exhausted)"));
            }
            ctx.heap_cur = next;
            cur as *mut u8
        }
    }

    fn alloc_copy(&self, bytes: &[u8]) -> *mut u8 {
        let p = self.alloc(bytes.len());
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        }
        p
    }

    // Slot accessors. Slots are 16 bytes: [word0, word1].
    fn slot(&self, which: u8) -> (u64, u64) {
        unsafe {
            let p = match which {
                0 => (*self.ctx).a,
                1 => (*self.ctx).b,
                _ => (*self.ctx).c,
            };
            (*p, *p.add(1))
        }
    }
    fn bytes_of(&self, which: u8) -> &'static [u8] {
        let (ptr, len) = self.slot(which);
        unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) }
    }
    fn i64_of(&self, which: u8) -> i64 {
        self.slot(which).0 as i64
    }
    fn f64_of(&self, which: u8) -> f64 {
        f64::from_bits(self.slot(which).0)
    }
    fn bool_of(&self, which: u8) -> bool {
        self.slot(which).0 != 0
    }
    fn json_of(&self, which: u8) -> *const u64 {
        self.slot(which).0 as *const u64
    }
    fn set_dst(&self, word0: u64, word1: u64) {
        unsafe {
            let dst = (*self.ctx).dst;
            *dst = word0;
            *dst.add(1) = word1;
        }
    }
    fn set_dst_bytes(&self, ptr: *const u8, len: usize) {
        self.set_dst(ptr as u64, len as u64);
    }
    fn set_dst_i64(&self, v: i64) {
        self.set_dst(v as u64, 0);
    }
    fn set_dst_f64(&self, v: f64) {
        self.set_dst(v.to_bits(), 0);
    }
    fn set_dst_bool(&self, v: bool) {
        self.set_dst(v as u64, 0);
    }
    fn set_dst_json(&self, node: *const u64) {
        self.set_dst(node as u64, 0);
    }
}

/// Growable byte buffer on the bump heap (old copies are abandoned,
/// like every other AOT heap value). `limit` is a hard cap: growing
/// past it is a deterministic runtime error with `limit_msg`.
struct Buf<'a> {
    rt: &'a Rt,
    ptr: *mut u8,
    len: usize,
    cap: usize,
    limit: usize,
    limit_msg: &'static str,
}

impl<'a> Buf<'a> {
    fn new(rt: &'a Rt, limit: usize, limit_msg: &'static str) -> Buf<'a> {
        Buf {
            rt,
            ptr: core::ptr::null_mut(),
            len: 0,
            cap: 0,
            limit,
            limit_msg,
        }
    }
    fn reserve(&mut self, extra: usize) {
        if self.len + extra > self.limit {
            self.rt.fail(format_args!("{}", self.limit_msg));
        }
        if self.len + extra <= self.cap {
            return;
        }
        let mut cap = if self.cap == 0 { 64 } else { self.cap };
        while cap < self.len + extra {
            cap = cap.saturating_mul(2);
        }
        let p = self.rt.alloc(cap);
        if self.len > 0 {
            unsafe {
                core::ptr::copy_nonoverlapping(self.ptr, p, self.len);
            }
        }
        self.ptr = p;
        self.cap = cap;
    }
    fn push(&mut self, bytes: &[u8]) {
        self.reserve(bytes.len());
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), self.ptr.add(self.len), bytes.len());
        }
        self.len += bytes.len();
    }
    fn push_byte(&mut self, b: u8) {
        if self.len == self.cap {
            self.reserve(1);
        }
        unsafe {
            *self.ptr.add(self.len) = b;
        }
        self.len += 1;
    }
    fn push_u64(&mut self, v: u64) {
        if self.len + 8 > self.cap {
            self.reserve(8);
        }
        unsafe {
            core::ptr::write_unaligned(self.ptr.add(self.len) as *mut u64, v);
        }
        self.len += 8;
    }
    fn push_i64(&mut self, v: i64) {
        // Fast decimal formatting (1.0.12): no fmt machinery.
        let mut tmp = [0u8; 20];
        let mut n = v.unsigned_abs();
        let mut i = tmp.len();
        loop {
            i -= 1;
            tmp[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        if v < 0 {
            i -= 1;
            tmp[i] = b'-';
        }
        self.push(&tmp[i..]);
    }
    fn as_slice(&self) -> &'static [u8] {
        if self.ptr.is_null() {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

impl fmt::Write for Buf<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push(s.as_bytes());
        Ok(())
    }
}

// ---- strings / bytes ----

fn check_size(rt: &Rt, len: usize, what: &str) {
    if len > MAX_STRING_BYTES {
        rt.fail(format_args!(
            "{what} exceeds size limit ({MAX_STRING_BYTES} bytes)"
        ));
    }
}

fn checked_slice(rt: &Rt, start: i64, end: i64, len: usize, what: &str) -> (usize, usize) {
    if start < 0 || end < start || end as usize > len {
        rt.fail(format_args!(
            "{what} slice {start}..{end} out of bounds (length {len})"
        ));
    }
    (start as usize, end as usize)
}

/// First index of `needle` in `hay`, or None. Empty needle matches at 0,
/// matching Rust `str::find` / `contains` semantics.
fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > hay.len() {
        return None;
    }
    let last = hay.len() - needle.len();
    let mut i = 0usize;
    while i <= last {
        if hay[i] == needle[0] && &hay[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

struct StackBuf {
    buf: [u8; 1600],
    len: usize,
}

impl fmt::Write for StackBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.len + s.len() > self.buf.len() {
            return Err(fmt::Error);
        }
        self.buf[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}

/// Format with Rust core `Display` (shortest round-trip for f64, the
/// same formatting the interpreter uses) into a fresh heap string.
fn format_to_heap(rt: &Rt, args: fmt::Arguments) {
    let mut sb = StackBuf {
        buf: [0; 1600],
        len: 0,
    };
    if sb.write_fmt(args).is_err() {
        rt.fail(format_args!("internal error: formatted value too long"));
    }
    let p = rt.alloc_copy(&sb.buf[..sb.len]);
    rt.set_dst_bytes(p, sb.len);
}

fn exec_string_op(rt: &Rt, opcode: u64) {
    match opcode {
        op::CONST_STR | op::CONST_BYTES => {
            // Point straight into the constant pool in the code
            // segment; strings/bytes are immutable values.
            unsafe {
                rt.set_dst_bytes((*rt.ctx).imm_ptr, (*rt.ctx).imm_len as usize);
            }
        }
        op::STR_LEN | op::BYTES_LEN => {
            rt.set_dst_i64(rt.slot(0).1 as i64);
        }
        op::STR_CONCAT | op::BYTES_CONCAT => {
            let a = rt.bytes_of(0);
            let b = rt.bytes_of(1);
            let what = if opcode == op::STR_CONCAT {
                "str_concat result"
            } else {
                "bytes_concat result"
            };
            check_size(rt, a.len() + b.len(), what);
            let p = rt.alloc(a.len() + b.len());
            unsafe {
                core::ptr::copy_nonoverlapping(a.as_ptr(), p, a.len());
                core::ptr::copy_nonoverlapping(b.as_ptr(), p.add(a.len()), b.len());
            }
            rt.set_dst_bytes(p, a.len() + b.len());
        }
        op::STR_EQ | op::BYTES_EQ => {
            rt.set_dst_bool(rt.bytes_of(0) == rt.bytes_of(1));
        }
        op::STR_CMP => {
            let a = rt.bytes_of(0);
            let b = rt.bytes_of(1);
            let v = match a.cmp(b) {
                core::cmp::Ordering::Less => -1,
                core::cmp::Ordering::Equal => 0,
                core::cmp::Ordering::Greater => 1,
            };
            rt.set_dst_i64(v);
        }
        op::STR_CONTAINS => {
            rt.set_dst_bool(find_subslice(rt.bytes_of(0), rt.bytes_of(1)).is_some());
        }
        op::STR_STARTS_WITH => {
            rt.set_dst_bool(rt.bytes_of(0).starts_with(rt.bytes_of(1)));
        }
        op::STR_ENDS_WITH => {
            rt.set_dst_bool(rt.bytes_of(0).ends_with(rt.bytes_of(1)));
        }
        op::STR_INDEX_OF => {
            let v = find_subslice(rt.bytes_of(0), rt.bytes_of(1))
                .map(|i| i as i64)
                .unwrap_or(-1);
            rt.set_dst_i64(v);
        }
        op::STR_TO_BYTES => {
            let (ptr, len) = rt.slot(0);
            rt.set_dst(ptr, len);
        }
        op::BYTES_TO_STR => {
            let bytes = rt.bytes_of(0);
            if core::str::from_utf8(bytes).is_err() {
                rt.fail(format_args!("bytes_to_str: bytes are not valid UTF-8"));
            }
            let (ptr, len) = rt.slot(0);
            rt.set_dst(ptr, len);
        }
        op::I64_TO_STR => {
            let v = rt.i64_of(0);
            format_to_heap(rt, format_args!("{v}"));
        }
        op::F64_TO_STR => {
            let v = rt.f64_of(0);
            format_to_heap(rt, format_args!("{v}"));
        }
        op::STR_TO_I64 => {
            let bytes = rt.bytes_of(0);
            let s = unsafe { core::str::from_utf8_unchecked(bytes) };
            match s.trim().parse::<i64>() {
                Ok(v) => rt.set_dst_i64(v),
                Err(_) => rt.fail(format_args!("str_to_i64: cannot parse {s:?} as i64")),
            }
        }
        op::STR_TO_F64 => {
            let bytes = rt.bytes_of(0);
            let s = unsafe { core::str::from_utf8_unchecked(bytes) };
            match s.trim().parse::<f64>() {
                Ok(v) => rt.set_dst_f64(v),
                Err(_) => rt.fail(format_args!("str_to_f64: cannot parse {s:?} as f64")),
            }
        }
        op::PRINT_F_INTERNAL => {
            let v = rt.f64_of(0);
            let mut sb = StackBuf {
                buf: [0; 1600],
                len: 0,
            };
            if write!(sb, "{v}").is_err() {
                rt.fail(format_args!("internal error: formatted value too long"));
            }
            unsafe {
                if !sys_write_all(1, sb.buf.as_ptr(), sb.len)
                    || !sys_write_all(1, b"\n".as_ptr(), 1)
                {
                    sys_exit(1);
                }
            }
            let (ptr, len) = rt.slot(0);
            rt.set_dst(ptr, len);
        }
        op::PRINT_STR => {
            let bytes = rt.bytes_of(0);
            unsafe {
                if !sys_write_all(1, bytes.as_ptr(), bytes.len())
                    || !sys_write_all(1, b"\n".as_ptr(), 1)
                {
                    sys_exit(1);
                }
            }
            let (ptr, len) = rt.slot(0);
            rt.set_dst(ptr, len);
        }
        op::STR_SLICE | op::BYTES_SLICE => {
            let bytes = rt.bytes_of(0);
            let lo = rt.i64_of(1);
            let hi = rt.i64_of(2);
            let what = if opcode == op::STR_SLICE {
                "str"
            } else {
                "bytes"
            };
            let (lo, hi) = checked_slice(rt, lo, hi, bytes.len(), what);
            if opcode == op::STR_SLICE {
                let boundary = |i: usize| i == bytes.len() || (bytes[i] & 0xc0) != 0x80;
                if !boundary(lo) || !boundary(hi) {
                    rt.fail(format_args!(
                        "str slice {lo}..{hi} is not on a char boundary"
                    ));
                }
            }
            rt.set_dst_bytes(unsafe { bytes.as_ptr().add(lo) }, hi - lo);
        }
        op::BYTES_GET => {
            let bytes = rt.bytes_of(0);
            let idx = rt.i64_of(1);
            if idx < 0 || idx as usize >= bytes.len() {
                rt.fail(format_args!(
                    "bytes index {idx} out of bounds (length {})",
                    bytes.len()
                ));
            }
            rt.set_dst_i64(bytes[idx as usize] as i64);
        }
        _ => unreachable_op(rt, opcode),
    }
}

fn unreachable_op(rt: &Rt, opcode: u64) -> ! {
    rt.fail(format_args!(
        "internal error: opcode 0x{opcode:02x} reached the native runtime"
    ))
}

// ---- time / random ----

impl Rt {
    fn next_u64(&self) -> u64 {
        // SplitMix64, identical to the interpreter (not cryptographic).
        unsafe {
            let ctx = &mut *self.ctx;
            ctx.rng_state = ctx.rng_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = ctx.rng_state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
    }
}

fn exec_stdlib_op(rt: &Rt, opcode: u64) {
    match opcode {
        op::TIME_NOW_MS => {
            let mut ts = [0i64; 2];
            let r = unsafe { syscall6(sys::CLOCK_GETTIME, 0, ts.as_mut_ptr() as i64, 0, 0, 0, 0) };
            if r != 0 || ts[0] < 0 {
                rt.fail(format_args!("system clock is before the Unix epoch"));
            }
            rt.set_dst_i64(ts[0] * 1000 + ts[1] / 1_000_000);
        }
        op::RANDOM_SEED => {
            let seed = rt.i64_of(0);
            unsafe {
                (*rt.ctx).rng_state = seed as u64;
            }
            rt.set_dst_i64(seed);
        }
        op::RANDOM_NEXT_I64 => {
            rt.set_dst_i64(rt.next_u64() as i64);
        }
        op::RANDOM_RANGE => {
            let bound = rt.i64_of(0);
            if bound <= 0 {
                rt.fail(format_args!(
                    "random_range bound must be positive, got {bound}"
                ));
            }
            let x = rt.next_u64();
            // Multiply-shift reduction into [0, bound), as interpreter.
            rt.set_dst_i64(((x as u128 * bound as u128) >> 64) as i64);
        }
        op::RANDOM_F64 => {
            let x = rt.next_u64() >> 11;
            rt.set_dst_f64(x as f64 / (1u64 << 53) as f64);
        }
        _ => unreachable_op(rt, opcode),
    }
}

// ---- file I/O ----

const AT_FDCWD: i64 = -100;
const O_RDONLY: i64 = 0;
const O_WRONLY: i64 = 1;
const O_CREAT: i64 = 0o100;
const O_TRUNC: i64 = 0o1000;
const O_APPEND: i64 = 0o2000;

fn errno_text(errno: i64) -> &'static str {
    match errno {
        1 => "Operation not permitted",
        2 => "No such file or directory",
        4 => "Interrupted system call",
        5 => "Input/output error",
        13 => "Permission denied",
        17 => "File exists",
        20 => "Not a directory",
        21 => "Is a directory",
        22 => "Invalid argument",
        24 => "Too many open files",
        28 => "No space left on device",
        30 => "Read-only file system",
        36 => "File name too long",
        40 => "Too many levels of symbolic links",
        _ => "I/O error",
    }
}

fn file_fail(rt: &Rt, opname: &str, path: &str, errno: i64) -> ! {
    rt.fail(format_args!(
        "{opname} {path:?}: {} (os error {errno})",
        errno_text(errno)
    ))
}

/// Run `f` with a NUL-terminated copy of `path`: on the stack for
/// ordinary paths (the common case — a heap bump per file op used to
/// cost a fresh page fault per call in write+read loops), on the
/// heap only for very long paths. A path containing a NUL byte can
/// never name a file (the interpreter's std::fs agrees).
fn with_path_cstr(rt: &Rt, opname: &str, path: &[u8], f: impl FnOnce(*const u8)) {
    if path.contains(&0) {
        let s = unsafe { core::str::from_utf8_unchecked(path) };
        rt.fail(format_args!(
            "{opname} {s:?}: file name contained an unexpected NUL byte"
        ));
    }
    if path.len() < 1024 {
        let mut buf = [0u8; 1024];
        buf[..path.len()].copy_from_slice(path);
        f(buf.as_ptr());
    } else {
        let p = rt.alloc(path.len() + 1);
        unsafe {
            core::ptr::copy_nonoverlapping(path.as_ptr(), p, path.len());
            *p.add(path.len()) = 0;
        }
        f(p);
    }
}

fn exec_file_op(rt: &Rt, opcode: u64) {
    let path = rt.bytes_of(0);
    let path_str = unsafe { core::str::from_utf8_unchecked(path) };
    match opcode {
        op::FILE_EXISTS => {
            if path.contains(&0) {
                rt.set_dst_bool(false);
                return;
            }
            with_path_cstr(rt, "file_exists", path, |cstr| {
                let mut statbuf = [0u8; 144];
                let r = unsafe {
                    syscall6(
                        sys::NEWFSTATAT,
                        AT_FDCWD,
                        cstr as i64,
                        statbuf.as_mut_ptr() as i64,
                        0,
                        0,
                        0,
                    )
                };
                rt.set_dst_bool(r == 0);
            });
        }
        op::FILE_READ_STR => {
            with_path_cstr(rt, "file_read_str", path, |cstr| {
                let fd =
                    unsafe { syscall6(sys::OPENAT, AT_FDCWD, cstr as i64, O_RDONLY, 0, 0, 0) };
                if fd < 0 {
                    file_fail(rt, "file_read_str", path_str, -fd);
                }
                // Size the buffer from fstat (st_size at offset 48 in
                // the kernel stat struct on both x86_64 and AArch64)
                // and read exactly that many bytes: one allocation,
                // one read for ordinary files. The old grow-by-64KiB
                // loop bumped the heap ~192 KiB per small read, and
                // every fresh buffer cost page faults in loops.
                let mut statbuf = [0u8; 144];
                let stat_ok =
                    unsafe { syscall6(sys::FSTAT, fd, statbuf.as_mut_ptr() as i64, 0, 0, 0, 0) }
                        == 0;
                let size = if stat_ok {
                    i64::from_le_bytes(statbuf[48..56].try_into().unwrap())
                } else {
                    -1
                };
                if size > MAX_STRING_BYTES as i64 {
                    unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
                    rt.fail(format_args!(
                        "file_read_str {path_str:?}: file exceeds size limit"
                    ));
                }
                if size >= 0 {
                    let cap = (size as usize).max(1);
                    let buf = rt.alloc(cap);
                    let mut len = 0usize;
                    while len < size as usize {
                        let n = unsafe {
                            syscall6(
                                sys::READ,
                                fd,
                                buf.add(len) as i64,
                                (size as usize - len) as i64,
                                0,
                                0,
                                0,
                            )
                        };
                        if n < 0 {
                            if -n == 4 {
                                continue; // EINTR
                            }
                            let errno = -n;
                            unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
                            file_fail(rt, "file_read_str", path_str, errno);
                        }
                        if n == 0 {
                            break; // file shrank after fstat
                        }
                        len += n as usize;
                    }
                    // Probe for growth after fstat: one extra byte
                    // means the exact-size buffer is not the whole
                    // file; fall through to the growing path with
                    // what was read so far.
                    let mut probe = [0u8; 1];
                    let extra = if len == size as usize {
                        loop {
                            let n = unsafe {
                                syscall6(sys::READ, fd, probe.as_mut_ptr() as i64, 1, 0, 0, 0)
                            };
                            if n < 0 && -n == 4 {
                                continue;
                            }
                            break n;
                        }
                    } else {
                        0
                    };
                    if extra <= 0 {
                        unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
                        let bytes = unsafe { core::slice::from_raw_parts(buf, len) };
                        if core::str::from_utf8(bytes).is_err() {
                            rt.fail(format_args!(
                                "file_read_str {path_str:?}: stream did not contain valid UTF-8"
                            ));
                        }
                        rt.set_dst_bytes(buf, len);
                        return;
                    }
                    // Grew: continue with a growing buffer seeded
                    // with the bytes already read plus the probe.
                    let mut grow = Buf::new(
                        rt,
                        MAX_STRING_BYTES + 1,
                        "file_read_str: file exceeds size limit",
                    );
                    grow.push(unsafe { core::slice::from_raw_parts(buf, len) });
                    grow.push(&probe);
                    read_rest(rt, fd, path_str, &mut grow);
                    finish_read(rt, path_str, &grow);
                    return;
                }
                // No usable size (special file): growing reads with
                // a small first chunk.
                let mut grow = Buf::new(
                    rt,
                    MAX_STRING_BYTES + 1,
                    "file_read_str: file exceeds size limit",
                );
                read_rest(rt, fd, path_str, &mut grow);
                finish_read(rt, path_str, &grow);
            });
        }
        op::FILE_WRITE_STR | op::FILE_APPEND_STR => {
            let opname = if opcode == op::FILE_WRITE_STR {
                "file_write_str"
            } else {
                "file_append_str"
            };
            let content = rt.bytes_of(1);
            with_path_cstr(rt, opname, path, |cstr| {
                let flags = O_WRONLY
                    | O_CREAT
                    | if opcode == op::FILE_WRITE_STR {
                        O_TRUNC
                    } else {
                        O_APPEND
                    };
                let fd = unsafe {
                    syscall6(sys::OPENAT, AT_FDCWD, cstr as i64, flags, 0o666, 0, 0)
                };
                if fd < 0 {
                    file_fail(rt, opname, path_str, -fd);
                }
                let mut done = 0usize;
                while done < content.len() {
                    let n = unsafe {
                        syscall6(
                            sys::WRITE,
                            fd,
                            content.as_ptr().add(done) as i64,
                            (content.len() - done) as i64,
                            0,
                            0,
                            0,
                        )
                    };
                    if n < 0 {
                        if -n == 4 {
                            continue; // EINTR
                        }
                        let errno = -n;
                        unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
                        file_fail(rt, opname, path_str, errno);
                    }
                    if n == 0 {
                        unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
                        file_fail(rt, opname, path_str, 28);
                    }
                    done += n as usize;
                }
                unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
                rt.set_dst_i64(content.len() as i64);
            });
        }
        _ => unreachable_op(rt, opcode),
    }
}

/// Read `fd` to EOF into `grow` (8 KiB chunks, doubling), then close.
fn read_rest(rt: &Rt, fd: i64, path_str: &str, grow: &mut Buf) {
    loop {
        grow.reserve(8192);
        let spare = grow.cap - grow.len;
        let n = unsafe {
            syscall6(
                sys::READ,
                fd,
                grow.ptr.add(grow.len) as i64,
                spare as i64,
                0,
                0,
                0,
            )
        };
        if n < 0 {
            if -n == 4 {
                continue; // EINTR
            }
            let errno = -n;
            unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
            file_fail(rt, "file_read_str", path_str, errno);
        }
        if n == 0 {
            break;
        }
        grow.len += n as usize;
        if grow.len > MAX_STRING_BYTES {
            unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
            rt.fail(format_args!(
                "file_read_str {path_str:?}: file exceeds size limit"
            ));
        }
    }
    unsafe { syscall6(sys::CLOSE, fd, 0, 0, 0, 0, 0) };
}

fn finish_read(rt: &Rt, path_str: &str, grow: &Buf) {
    let bytes = grow.as_slice();
    if core::str::from_utf8(bytes).is_err() {
        rt.fail(format_args!(
            "file_read_str {path_str:?}: stream did not contain valid UTF-8"
        ));
    }
    rt.set_dst_bytes(grow.ptr, grow.len);
}

// ---- JSON ----

mod jtag {
    pub const NULL: u64 = 0;
    pub const BOOL: u64 = 1;
    pub const NUM: u64 = 2;
    pub const STR: u64 = 3;
    pub const ARR: u64 = 4;
    pub const OBJ: u64 = 5;
}

fn json_node(rt: &Rt, tag: u64, x: u64, y: u64) -> *mut u64 {
    let p = rt.alloc(32) as *mut u64;
    unsafe {
        *p = tag;
        *p.add(1) = x;
        *p.add(2) = y;
        // z = subtree depth (1 for leaves), maintained by every
        // container constructor so depth checks are O(1) (1.0.6).
        *p.add(3) = 1;
    }
    p
}

fn json_tag(node: *const u64) -> u64 {
    unsafe { *node }
}

fn json_type_name(tag: u64) -> &'static str {
    match tag {
        jtag::NULL => "null",
        jtag::BOOL => "bool",
        jtag::NUM => "number",
        jtag::STR => "string",
        jtag::ARR => "array",
        _ => "object",
    }
}

fn json_depth(node: *const u64) -> usize {
    // Stored in the node's z word by construction (parse/push/set
    // maintain it and enforce MAX_JSON_DEPTH), so this is O(1).
    unsafe { *node.add(3) as usize }
}

struct ParseErr {
    pos: usize,
    msg: &'static str,
}

struct JsonParser<'a> {
    rt: &'a Rt,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn err(&self, msg: &'static str) -> ParseErr {
        ParseErr { pos: self.pos, msg }
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).cloned()
    }
    fn skip_ws(&mut self) {
        while matches!(
            self.peek(),
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')
        ) {
            self.pos += 1;
        }
    }
    fn expect(&mut self, b: u8, msg: &'static str) -> Result<(), ParseErr> {
        self.skip_ws();
        if self.peek() == Some(b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(msg))
        }
    }
    fn literal(&mut self, lit: &[u8], msg: &'static str) -> Result<(), ParseErr> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(self.err(msg))
        }
    }
    fn value(&mut self, depth: usize) -> Result<*mut u64, ParseErr> {
        if depth > MAX_JSON_DEPTH {
            return Err(self.err("nesting too deep"));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'n') => {
                self.literal(b"null", "expected null")?;
                Ok(json_node(self.rt, jtag::NULL, 0, 0))
            }
            Some(b't') => {
                self.literal(b"true", "expected true")?;
                Ok(json_node(self.rt, jtag::BOOL, 1, 0))
            }
            Some(b'f') => {
                self.literal(b"false", "expected false")?;
                Ok(json_node(self.rt, jtag::BOOL, 0, 0))
            }
            Some(b'"') => {
                let (ptr, len) = self.string()?;
                Ok(json_node(self.rt, jtag::STR, ptr as u64, len as u64))
            }
            Some(b'[') => {
                self.pos += 1;
                let mut items = Buf::new(
                    self.rt,
                    usize::MAX / 2,
                    "json parse error: input exceeds size limit",
                );
                items.reserve(64); // 8 items, one allocation (1.0.12)
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(json_node(self.rt, jtag::ARR, items.ptr as u64, 0));
                }
                let mut max_child = 0usize;
                loop {
                    let v = self.value(depth + 1)?;
                    max_child = max_child.max(json_depth(v));
                    items.push_u64(v as u64);
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            let len = (items.len / 8) as u64;
                            let node = json_node(self.rt, jtag::ARR, items.ptr as u64, len);
                            unsafe { *node.add(3) = (max_child + 1) as u64 };
                            return Ok(node);
                        }
                        _ => return Err(self.err("expected ',' or ']' in array")),
                    }
                }
            }
            Some(b'{') => {
                self.pos += 1;
                // Entries: [key_ptr, key_len, value_node] triples.
                let mut entries = Buf::new(
                    self.rt,
                    usize::MAX / 2,
                    "json parse error: input exceeds size limit",
                );
                entries.reserve(192); // 8 entries, one allocation (1.0.12)
                self.skip_ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(json_node(self.rt, jtag::OBJ, entries.ptr as u64, 0));
                }
                let mut max_child = 0usize;
                loop {
                    self.skip_ws();
                    if self.peek() != Some(b'"') {
                        return Err(self.err("expected string key in object"));
                    }
                    let (kptr, klen) = self.string()?;
                    self.expect(b':', "expected ':'")?;
                    let val = self.value(depth + 1)?;
                    max_child = max_child.max(json_depth(val));
                    // Duplicate keys keep the first position, last value.
                    let key = unsafe { core::slice::from_raw_parts(kptr, klen) };
                    let count = entries.len / 24;
                    let mut replaced = false;
                    for i in 0..count {
                        unsafe {
                            let e = (entries.ptr as *mut u64).add(i * 3);
                            let existing =
                                core::slice::from_raw_parts(*e as *const u8, *e.add(1) as usize);
                            if existing == key {
                                *e.add(2) = val as u64;
                                replaced = true;
                                break;
                            }
                        }
                    }
                    if !replaced {
                        entries.push_u64(kptr as u64);
                        entries.push_u64(klen as u64);
                        entries.push_u64(val as u64);
                    }
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            let len = (entries.len / 24) as u64;
                            let node = json_node(self.rt, jtag::OBJ, entries.ptr as u64, len);
                            unsafe { *node.add(3) = (max_child + 1) as u64 };
                            return Ok(node);
                        }
                        _ => return Err(self.err("expected ',' or '}' in object")),
                    }
                }
            }
            Some(b'-') | Some(b'0'..=b'9') => self.number(),
            _ => Err(self.err("unexpected character")),
        }
    }
    fn hex4(&mut self) -> Result<u32, ParseErr> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("truncated \\u escape"));
        }
        let s = core::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| self.err("bad \\u escape"))?;
        let v = u32::from_str_radix(s, 16).map_err(|_| self.err("bad \\u escape"))?;
        self.pos += 4;
        Ok(v)
    }
    fn string(&mut self) -> Result<(*const u8, usize), ParseErr> {
        // Caller checked the opening quote.
        self.pos += 1;
        let start = self.pos;
        // Fast path (1.0.6): no escapes/control chars -> point
        // straight into the input text (immutable), no copy or
        // allocation. UTF-8 validity is checked once per chunk.
        let mut i = start;
        let mut non_ascii = false;
        while i < self.bytes.len() {
            match self.bytes[i] {
                b'"' => {
                    let chunk = &self.bytes[start..i];
                    if non_ascii && core::str::from_utf8(chunk).is_err() {
                        return Err(self.err("invalid UTF-8"));
                    }
                    self.pos = i + 1;
                    return Ok((chunk.as_ptr(), chunk.len()));
                }
                b'\\' | 0x00..=0x1f => break,
                b => {
                    non_ascii |= b >= 0x80;
                    i += 1;
                }
            }
        }
        // Escape path: copy plain chunks, decode escapes.
        let mut out = Buf::new(
            self.rt,
            MAX_STRING_BYTES,
            "json parse error: input exceeds size limit",
        );
        loop {
            let chunk_start = self.pos;
            while self.pos < self.bytes.len()
                && !matches!(self.bytes[self.pos], b'"' | b'\\' | 0x00..=0x1f)
            {
                self.pos += 1;
            }
            if self.pos > chunk_start {
                let chunk = &self.bytes[chunk_start..self.pos];
                if chunk.iter().any(|&b| b >= 0x80) && core::str::from_utf8(chunk).is_err() {
                    return Err(self.err("invalid UTF-8"));
                }
                out.push(chunk);
            }
            let b = self.peek().ok_or_else(|| self.err("unterminated string"))?;
            match b {
                b'"' => {
                    self.pos += 1;
                    if out.ptr.is_null() {
                        out.reserve(1);
                    }
                    return Ok((out.ptr, out.len));
                }
                b'\\' => {
                    self.pos += 1;
                    let e = self.peek().ok_or_else(|| self.err("unterminated escape"))?;
                    self.pos += 1;
                    match e {
                        b'"' => out.push_byte(b'"'),
                        b'\\' => out.push_byte(b'\\'),
                        b'/' => out.push_byte(b'/'),
                        b'b' => out.push_byte(0x08),
                        b'f' => out.push_byte(0x0c),
                        b'n' => out.push_byte(b'\n'),
                        b'r' => out.push_byte(b'\r'),
                        b't' => out.push_byte(b'\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xd800..0xdc00).contains(&hi) {
                                if self.bytes[self.pos..].starts_with(b"\\u") {
                                    self.pos += 2;
                                    let lo = self.hex4()?;
                                    if !(0xdc00..0xe000).contains(&lo) {
                                        return Err(self.err("invalid low surrogate"));
                                    }
                                    0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00)
                                } else {
                                    return Err(self.err("unpaired high surrogate"));
                                }
                            } else if (0xdc00..0xe000).contains(&hi) {
                                return Err(self.err("unpaired low surrogate"));
                            } else {
                                hi
                            };
                            let ch =
                                char::from_u32(cp).ok_or_else(|| self.err("invalid code point"))?;
                            let mut buf = [0u8; 4];
                            out.push(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Err(self.err("invalid escape")),
                    }
                }
                _ => return Err(self.err("control character in string")),
            }
        }
    }
    fn number(&mut self) -> Result<*mut u64, ParseErr> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.err("invalid number")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("invalid number fraction"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("invalid number exponent"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = unsafe { core::str::from_utf8_unchecked(&self.bytes[start..self.pos]) };
        // Integer fast path (1.0.6): short integers accumulate
        // directly instead of going through f64 parsing.
        let digits = text.strip_prefix('-').unwrap_or(text);
        if digits.len() <= 15 && digits.bytes().all(|b| b.is_ascii_digit()) {
            let mut v: i64 = 0;
            for b in digits.bytes() {
                v = v * 10 + (b - b'0') as i64;
            }
            if text.starts_with('-') {
                v = -v;
            }
            // Preserve the IEEE sign of `-0` (1.0.26), matching
            // the interpreter's JSON parser.
            if v == 0 && text.starts_with('-') {
                return Ok(json_node(self.rt, jtag::NUM, (-0.0f64).to_bits(), 0));
            }
            return Ok(json_node(self.rt, jtag::NUM, (v as f64).to_bits(), 0));
        }
        let v: f64 = text.parse().map_err(|_| self.err("invalid number"))?;
        if !v.is_finite() {
            return Err(self.err("number out of range"));
        }
        Ok(json_node(self.rt, jtag::NUM, v.to_bits(), 0))
    }
}

fn parse_json(rt: &Rt, text: &[u8]) -> Result<*mut u64, ParseErr> {
    if text.len() > MAX_STRING_BYTES {
        return Err(ParseErr {
            pos: 0,
            msg: "input exceeds size limit",
        });
    }
    let mut p = JsonParser {
        rt,
        bytes: text,
        pos: 0,
    };
    let v = p.value(1)?;
    p.skip_ws();
    if p.pos != text.len() {
        return Err(p.err("trailing data after JSON value"));
    }
    Ok(v)
}

fn write_json_string(out: &mut Buf, s: &[u8]) {
    out.push_byte(b'"');
    // Copy plain chunks; only quote/backslash/control escape.
    let mut i = 0;
    while i < s.len() {
        let chunk_start = i;
        while i < s.len() && !matches!(s[i], b'"' | b'\\' | 0x00..=0x1f) {
            i += 1;
        }
        if i > chunk_start {
            out.push(&s[chunk_start..i]);
        }
        if i >= s.len() {
            break;
        }
        match s[i] {
            b'"' => out.push(b"\\\""),
            b'\\' => out.push(b"\\\\"),
            b'\n' => out.push(b"\\n"),
            b'\r' => out.push(b"\\r"),
            b'\t' => out.push(b"\\t"),
            0x08 => out.push(b"\\b"),
            0x0c => out.push(b"\\f"),
            c => {
                let _ = write!(out, "\\u{:04x}", c);
            }
        }
        i += 1;
    }
    out.push_byte(b'"');
}

fn write_json(rt: &Rt, node: *const u64, out: &mut Buf) {
    unsafe {
        match *node {
            jtag::NULL => out.push(b"null"),
            jtag::BOOL => out.push(if *node.add(1) != 0 { b"true" } else { b"false" }),
            jtag::NUM => {
                let x = f64::from_bits(*node.add(1));
                if !x.is_finite() {
                    rt.fail(format_args!("json stringify error: non-finite number"));
                }
                if x == 0.0 && x.is_sign_negative() {
                    out.push(b"-0");
                } else if x.abs() < 1e15 && x == (x as i64) as f64 {
                    out.push_i64(x as i64);
                } else {
                    let _ = write!(out, "{x}");
                }
            }
            jtag::STR => {
                let s =
                    core::slice::from_raw_parts(*node.add(1) as *const u8, *node.add(2) as usize);
                write_json_string(out, s);
            }
            jtag::ARR => {
                let items = *node.add(1) as *const u64;
                let len = *node.add(2) as usize;
                out.push_byte(b'[');
                for i in 0..len {
                    if i > 0 {
                        out.push_byte(b',');
                    }
                    write_json(rt, *items.add(i) as *const u64, out);
                }
                out.push_byte(b']');
            }
            _ => {
                let entries = *node.add(1) as *const u64;
                let len = *node.add(2) as usize;
                out.push_byte(b'{');
                for i in 0..len {
                    if i > 0 {
                        out.push_byte(b',');
                    }
                    let e = entries.add(i * 3);
                    let key = core::slice::from_raw_parts(*e as *const u8, *e.add(1) as usize);
                    write_json_string(out, key);
                    out.push_byte(b':');
                    write_json(rt, *e.add(2) as *const u64, out);
                }
                out.push_byte(b'}');
            }
        }
    }
}

fn exec_json_op(rt: &Rt, opcode: u64) {
    match opcode {
        op::JSON_PARSE => {
            let text = rt.bytes_of(0);
            match parse_json(rt, text) {
                Ok(node) => rt.set_dst_json(node),
                Err(e) => {
                    if e.msg == "input exceeds size limit" {
                        rt.fail(format_args!("json parse error: input exceeds size limit"));
                    }
                    rt.fail(format_args!(
                        "json parse error at byte {}: {}",
                        e.pos, e.msg
                    ))
                }
            }
        }
        op::JSON_VALID => {
            let text = rt.bytes_of(0);
            rt.set_dst_bool(parse_json(rt, text).is_ok());
        }
        op::JSON_STRINGIFY => {
            let node = rt.json_of(0);
            if json_depth(node) > MAX_JSON_DEPTH {
                rt.fail(format_args!("json stringify error: nesting too deep"));
            }
            let mut out = Buf::new(
                rt,
                MAX_STRING_BYTES,
                "json stringify error: output exceeds size limit",
            );
            write_json(rt, node, &mut out);
            if out.ptr.is_null() {
                out.reserve(1);
            }
            rt.set_dst_bytes(out.ptr, out.len);
        }
        op::JSON_TYPE => {
            let name = json_type_name(json_tag(rt.json_of(0)));
            rt.set_dst_bytes(name.as_ptr(), name.len());
        }
        op::JSON_GET => {
            let node = rt.json_of(0);
            let key = rt.bytes_of(1);
            if json_tag(node) != jtag::OBJ {
                rt.fail(format_args!(
                    "json_get needs an object, got {}",
                    json_type_name(json_tag(node))
                ));
            }
            unsafe {
                let entries = *node.add(1) as *const u64;
                let len = *node.add(2) as usize;
                for i in 0..len {
                    let e = entries.add(i * 3);
                    let k = core::slice::from_raw_parts(*e as *const u8, *e.add(1) as usize);
                    if k == key {
                        rt.set_dst_json(*e.add(2) as *const u64);
                        return;
                    }
                }
            }
            rt.set_dst_json(json_node(rt, jtag::NULL, 0, 0));
        }
        op::JSON_AT => {
            let node = rt.json_of(0);
            let idx = rt.i64_of(1);
            if json_tag(node) != jtag::ARR {
                rt.fail(format_args!(
                    "json_at needs an array, got {}",
                    json_type_name(json_tag(node))
                ));
            }
            unsafe {
                let len = *node.add(2) as usize;
                if idx < 0 || idx as usize >= len {
                    rt.fail(format_args!(
                        "json array index {idx} out of bounds (length {len})"
                    ));
                }
                let items = *node.add(1) as *const u64;
                rt.set_dst_json(*items.add(idx as usize) as *const u64);
            }
        }
        op::JSON_LEN => {
            let node = rt.json_of(0);
            match json_tag(node) {
                jtag::ARR | jtag::OBJ | jtag::STR => {
                    rt.set_dst_i64(unsafe { *node.add(2) } as i64);
                }
                tag => rt.fail(format_args!(
                    "json_len needs array/object/string, got {}",
                    json_type_name(tag)
                )),
            }
        }
        op::JSON_AS_I64 => {
            let node = rt.json_of(0);
            if json_tag(node) == jtag::NUM {
                let x = f64::from_bits(unsafe { *node.add(1) });
                if x >= i64::MIN as f64 && x < 9_223_372_036_854_775_808.0 && x == (x as i64) as f64
                {
                    rt.set_dst_i64(x as i64);
                    return;
                }
            }
            rt.fail(format_args!(
                "json_as_i64: value is not an i64 (type {})",
                json_type_name(json_tag(node))
            ));
        }
        op::JSON_AS_F64 => {
            let node = rt.json_of(0);
            if json_tag(node) != jtag::NUM {
                rt.fail(format_args!(
                    "json_as_f64 needs a number, got {}",
                    json_type_name(json_tag(node))
                ));
            }
            rt.set_dst_f64(f64::from_bits(unsafe { *node.add(1) }));
        }
        op::JSON_AS_STR => {
            let node = rt.json_of(0);
            if json_tag(node) != jtag::STR {
                rt.fail(format_args!(
                    "json_as_str needs a string, got {}",
                    json_type_name(json_tag(node))
                ));
            }
            unsafe {
                rt.set_dst(*node.add(1), *node.add(2));
            }
        }
        op::JSON_AS_BOOL => {
            let node = rt.json_of(0);
            if json_tag(node) != jtag::BOOL {
                rt.fail(format_args!(
                    "json_as_bool needs a bool, got {}",
                    json_type_name(json_tag(node))
                ));
            }
            rt.set_dst_bool(unsafe { *node.add(1) } != 0);
        }
        op::JSON_NULL => {
            rt.set_dst_json(json_node(rt, jtag::NULL, 0, 0));
        }
        op::JSON_FROM_I64 => {
            let v = rt.i64_of(0);
            rt.set_dst_json(json_node(rt, jtag::NUM, (v as f64).to_bits(), 0));
        }
        op::JSON_FROM_F64 => {
            let v = rt.f64_of(0);
            if !v.is_finite() {
                rt.fail(format_args!(
                    "json_from_f64: non-finite numbers are not JSON"
                ));
            }
            rt.set_dst_json(json_node(rt, jtag::NUM, v.to_bits(), 0));
        }
        op::JSON_FROM_STR => {
            let (ptr, len) = rt.slot(0);
            rt.set_dst_json(json_node(rt, jtag::STR, ptr, len));
        }
        op::JSON_FROM_BOOL => {
            let v = rt.bool_of(0);
            rt.set_dst_json(json_node(rt, jtag::BOOL, v as u64, 0));
        }
        op::JSON_PUSH => {
            let node = rt.json_of(0);
            let value = rt.json_of(1);
            let (items, len) = match json_tag(node) {
                jtag::NULL => (core::ptr::null::<u64>(), 0usize),
                jtag::ARR => unsafe { (*node.add(1) as *const u64, *node.add(2) as usize) },
                tag => rt.fail(format_args!(
                    "json_push needs an array or null, got {}",
                    json_type_name(tag)
                )),
            };
            let new_items = rt.alloc((len + 1) * 8) as *mut u64;
            unsafe {
                if len > 0 {
                    core::ptr::copy_nonoverlapping(items, new_items, len);
                }
                *new_items.add(len) = value as u64;
            }
            let out = json_node(rt, jtag::ARR, new_items as u64, (len + 1) as u64);
            unsafe {
                *out.add(3) = json_depth(node).max(json_depth(value) + 1) as u64;
            }
            if json_depth(out) > MAX_JSON_DEPTH {
                rt.fail(format_args!("json nesting too deep"));
            }
            rt.set_dst_json(out);
        }
        op::JSON_SET => {
            let node = rt.json_of(0);
            let key = rt.bytes_of(1);
            let value = rt.json_of(2);
            let (entries, len) = match json_tag(node) {
                jtag::NULL => (core::ptr::null::<u64>(), 0usize),
                jtag::OBJ => unsafe { (*node.add(1) as *const u64, *node.add(2) as usize) },
                tag => rt.fail(format_args!(
                    "json_set needs an object or null, got {}",
                    json_type_name(tag)
                )),
            };
            // Find an existing key (first position wins).
            let mut found: Option<usize> = None;
            for i in 0..len {
                unsafe {
                    let e = entries.add(i * 3);
                    let k = core::slice::from_raw_parts(*e as *const u8, *e.add(1) as usize);
                    if k == key {
                        found = Some(i);
                        break;
                    }
                }
            }
            let new_len = if found.is_some() { len } else { len + 1 };
            let new_entries = rt.alloc(new_len * 24) as *mut u64;
            unsafe {
                if len > 0 {
                    core::ptr::copy_nonoverlapping(entries, new_entries, len * 3);
                }
                match found {
                    Some(i) => {
                        *new_entries.add(i * 3 + 2) = value as u64;
                    }
                    None => {
                        let e = new_entries.add(len * 3);
                        *e = key.as_ptr() as u64;
                        *e.add(1) = key.len() as u64;
                        *e.add(2) = value as u64;
                    }
                }
            }
            let out = json_node(rt, jtag::OBJ, new_entries as u64, new_len as u64);
            unsafe {
                *out.add(3) = json_depth(node).max(json_depth(value) + 1) as u64;
            }
            if json_depth(out) > MAX_JSON_DEPTH {
                rt.fail(format_args!("json nesting too deep"));
            }
            rt.set_dst_json(out);
        }
        _ => unreachable_op(rt, opcode),
    }
}


// ---- FFI (Phase 7) ----
//
// The AOT compiler emits FFI programs as dynamic ELFs whose GOT slots
// the dynamic linker fills with libc's dlopen/dlsym/dlerror; their
// addresses arrive in ctx[11..14]. The spec in imm_ptr/imm_len is
// `library\0symbol\0ret:args` (see SPEC.md). Argument slot A points
// at an argument list of 16-byte entries; `i` kinds pass word0 by
// value, `s` kinds pass a NUL-terminated copy of the string bytes.

fn exec_ffi_op(rt: &Rt, opcode: u64) {
    let (spec_ptr, spec_len) = unsafe { ((*rt.ctx).imm_ptr, (*rt.ctx).imm_len as usize) };
    let spec = unsafe { core::slice::from_raw_parts(spec_ptr, spec_len) };
    let mut parts = spec.split(|b| *b == 0);
    let (library, symbol, sig) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(l), Some(s), Some(g), None) => (l, s, g),
        _ => rt.fail(format_args!("invalid ffi spec")),
    };
    if sig.len() < 2 || sig[1] != b':' {
        rt.fail(format_args!("invalid ffi signature"));
    }
    let ret_kind = sig[0];
    let arg_kinds = &sig[2..];
    let (dlopen_addr, dlsym_addr, dlerror_addr) =
        unsafe { ((*rt.ctx).dlopen, (*rt.ctx).dlsym, (*rt.ctx).dlerror) };
    if dlopen_addr == 0 || dlsym_addr == 0 {
        rt.fail(format_args!(
            "ffi is unavailable in this binary (no dynamic linker)"
        ));
    }
    type Dlopen = unsafe extern "C" fn(*const u8, i64) -> *mut u8;
    type Dlsym = unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8;
    type Dlerror = unsafe extern "C" fn() -> *const u8;
    type FfiFn = unsafe extern "C" fn(i64, i64, i64, i64) -> i64;
    let dlopen: Dlopen = unsafe { core::mem::transmute(dlopen_addr as usize) };
    let dlsym: Dlsym = unsafe { core::mem::transmute(dlsym_addr as usize) };

    let cstr = |bytes: &[u8]| -> *const u8 {
        let p = rt.alloc(bytes.len() + 1);
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            *p.add(bytes.len()) = 0;
        }
        p
    };
    // SAFETY: dlopen/dlsym addresses came from the dynamic linker's
    // GOT relocations against libc; name pointers are NUL-terminated
    // copies on the bump heap. The resolved function is called with
    // the argument kinds the verifier checked.
    let handle = unsafe { dlopen(cstr(library), 2) }; // RTLD_NOW
    if handle.is_null() {
        let mut msg: &[u8] = b"unknown dlopen error";
        if dlerror_addr != 0 {
            let dlerror: Dlerror = unsafe { core::mem::transmute(dlerror_addr as usize) };
            let err = unsafe { dlerror() };
            if !err.is_null() {
                let mut len = 0usize;
                unsafe {
                    while len < 4096 && *err.add(len) != 0 {
                        len += 1;
                    }
                    msg = core::slice::from_raw_parts(err, len);
                }
            }
        }
        rt.fail(format_args!(
            "ffi dlopen {:?} failed: {}",
            core::str::from_utf8(library).unwrap_or("<library>"),
            core::str::from_utf8(msg).unwrap_or("<dlerror>")
        ));
    }
    let addr = unsafe { dlsym(handle, cstr(symbol)) };
    if addr.is_null() {
        rt.fail(format_args!(
            "ffi symbol {:?} not found in {:?}",
            core::str::from_utf8(symbol).unwrap_or("<symbol>"),
            core::str::from_utf8(library).unwrap_or("<library>")
        ));
    }
    let func: FfiFn = unsafe { core::mem::transmute(addr as usize) };

    // Slot A holds (arg-list pointer, count); entries follow it.
    let args_slot = unsafe { (*rt.ctx).a };
    let args_ptr = if args_slot.is_null() {
        core::ptr::null()
    } else {
        unsafe { *args_slot as *const u64 }
    };
    let mut words = [0i64; 4];
    for (i, kind) in arg_kinds.iter().enumerate() {
        if args_ptr.is_null() {
            rt.fail(format_args!("ffi argument list missing"));
        }
        let (word0, word1) = unsafe { (*args_ptr.add(i * 2), *args_ptr.add(i * 2 + 1)) };
        words[i] = match kind {
            b'i' => word0 as i64,
            b's' => {
                let bytes =
                    unsafe { core::slice::from_raw_parts(word0 as *const u8, word1 as usize) };
                if bytes.contains(&0) {
                    rt.fail(format_args!(
                        "ffi string argument contains an interior NUL"
                    ));
                }
                cstr(bytes) as i64
            }
            _ => rt.fail(format_args!("invalid ffi argument kind")),
        };
    }
    let raw = unsafe { func(words[0], words[1], words[2], words[3]) };
    match (opcode, ret_kind) {
        (op::FFI_CALL_I64, b'i') => rt.set_dst_i64(raw),
        (op::FFI_CALL_I64, b'w') => rt.set_dst_i64(raw as i32 as i64),
        (op::FFI_CALL_I64, b'u') => rt.set_dst_i64(raw as u32 as i64),
        (op::FFI_CALL_STR, b's') => {
            if raw == 0 {
                rt.fail(format_args!(
                    "ffi {} returned a null char*",
                    core::str::from_utf8(symbol).unwrap_or("<symbol>")
                ));
            }
            let ptr = raw as *const u8;
            let mut len = 0usize;
            unsafe {
                while len <= MAX_STRING_BYTES && *ptr.add(len) != 0 {
                    len += 1;
                }
            }
            if len > MAX_STRING_BYTES {
                rt.fail(format_args!("ffi returned a string over the size limit"));
            }
            let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
            if core::str::from_utf8(bytes).is_err() {
                rt.fail(format_args!("ffi returned non-UTF-8 text"));
            }
            let copy = rt.alloc_copy(bytes);
            rt.set_dst_bytes(copy, len);
        }
        _ => rt.fail(format_args!("ffi return kind does not match the opcode")),
    }
}


// ---- SQLite (1.0.7) ----
//
// Same dlopen route as FFI: the binary is dynamic (GOT dlopen /
// dlsym / dlerror in ctx[11..14]) and the system libsqlite3 is
// loaded on first use. Open databases live in a heap table whose
// pointer is kept in data-page cell 15 (offset 120, after the
// AVX2 flag cell at 112 and before globals at 128): entry 0 is
// [next_handle, count], then up to 64 [handle, db] pairs. Handles
// handed to the program are opaque i64 indexes, never pointers.

struct SqliteApi {
    open: unsafe extern "C" fn(*const u8, *mut *mut u8) -> i32,
    exec: unsafe extern "C" fn(*mut u8, *const u8, *mut u8, *mut u8, *mut *mut u8) -> i32,
    prepare: unsafe extern "C" fn(*mut u8, *const u8, i32, *mut *mut u8, *mut *const u8) -> i32,
    step: unsafe extern "C" fn(*mut u8) -> i32,
    column_count: unsafe extern "C" fn(*mut u8) -> i32,
    column_name: unsafe extern "C" fn(*mut u8, i32) -> *const u8,
    column_type: unsafe extern "C" fn(*mut u8, i32) -> i32,
    column_int64: unsafe extern "C" fn(*mut u8, i32) -> i64,
    column_double: unsafe extern "C" fn(*mut u8, i32) -> f64,
    column_text: unsafe extern "C" fn(*mut u8, i32) -> *const u8,
    column_blob: unsafe extern "C" fn(*mut u8, i32) -> *const u8,
    column_bytes: unsafe extern "C" fn(*mut u8, i32) -> i32,
    finalize: unsafe extern "C" fn(*mut u8) -> i32,
    close: unsafe extern "C" fn(*mut u8) -> i32,
    errmsg: unsafe extern "C" fn(*mut u8) -> *const u8,
    free: unsafe extern "C" fn(*mut u8),
    changes: unsafe extern "C" fn(*mut u8) -> i32,
}

fn sqlite_api(rt: &Rt) -> SqliteApi {
    let (dlopen_addr, dlsym_addr, dlerror_addr) =
        unsafe { ((*rt.ctx).dlopen, (*rt.ctx).dlsym, (*rt.ctx).dlerror) };
    if dlopen_addr == 0 || dlsym_addr == 0 {
        rt.fail(format_args!(
            "sqlite is unavailable in this binary (no dynamic linker)"
        ));
    }
    type Dlopen = unsafe extern "C" fn(*const u8, i64) -> *mut u8;
    type Dlsym = unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8;
    type Dlerror = unsafe extern "C" fn() -> *const u8;
    let dlopen: Dlopen = unsafe { core::mem::transmute(dlopen_addr as usize) };
    let dlsym: Dlsym = unsafe { core::mem::transmute(dlsym_addr as usize) };
    // PMD-001/009 diagnostics: remember the loader's own error for
    // the last candidate so the failure names the library tried and
    // why the loader rejected it (missing file, wrong architecture,
    // missing transitive dependency), not just "not found".
    let loader_error = |rt: &Rt| -> &'static [u8] {
        let _ = rt;
        if dlerror_addr == 0 {
            return b"unknown dlopen error";
        }
        let dlerror: Dlerror = unsafe { core::mem::transmute(dlerror_addr as usize) };
        let err = unsafe { dlerror() };
        if err.is_null() {
            return b"unknown dlopen error";
        }
        let mut len = 0usize;
        unsafe {
            while len < 4096 && *err.add(len) != 0 {
                len += 1;
            }
            core::slice::from_raw_parts(err, len)
        }
    };
    let mut handle: *mut u8 = core::ptr::null_mut();
    let mut loaded_name: &[u8] = b"";
    let mut last_error: &[u8] = b"unknown dlopen error";
    for name in [
        b"libsqlite3.so.0".as_slice(),
        b"libsqlite3.so".as_slice(),
        b"libsqlite3.dylib".as_slice(),
        b"/usr/lib/libsqlite3.dylib".as_slice(),
    ] {
        let cname = sqlite_cstr(rt, name, "sqlite library name");
        handle = unsafe { dlopen(cname, 2) }; // RTLD_NOW
        if !handle.is_null() {
            loaded_name = name;
            break;
        }
        last_error = loader_error(rt);
    }
    if handle.is_null() {
        rt.fail(format_args!(
            "sqlite: system libsqlite3 not found (tried libsqlite3.so.0, libsqlite3.so, libsqlite3.dylib, /usr/lib/libsqlite3.dylib; last loader error: {}); install libsqlite3 for this platform/architecture",
            core::str::from_utf8(last_error).unwrap_or("<dlerror>")
        ));
    }
    macro_rules! sym {
        ($name:literal) => {{
            let addr = unsafe { dlsym(handle, concat!($name, "\0").as_ptr()) };
            if addr.is_null() {
                rt.fail(format_args!(
                    "sqlite: library {:?} loaded but symbol {:?} is missing ({}); it is not a complete libsqlite3 for this platform/architecture",
                    core::str::from_utf8(loaded_name).unwrap_or("<library>"),
                    $name,
                    core::str::from_utf8(loader_error(rt)).unwrap_or("<dlerror>")
                ));
            }
            unsafe { core::mem::transmute(addr as usize) }
        }};
    }
    SqliteApi {
        open: sym!("sqlite3_open"),
        exec: sym!("sqlite3_exec"),
        prepare: sym!("sqlite3_prepare_v2"),
        step: sym!("sqlite3_step"),
        column_count: sym!("sqlite3_column_count"),
        column_name: sym!("sqlite3_column_name"),
        column_type: sym!("sqlite3_column_type"),
        column_int64: sym!("sqlite3_column_int64"),
        column_double: sym!("sqlite3_column_double"),
        column_text: sym!("sqlite3_column_text"),
        column_blob: sym!("sqlite3_column_blob"),
        column_bytes: sym!("sqlite3_column_bytes"),
        finalize: sym!("sqlite3_finalize"),
        close: sym!("sqlite3_close"),
        errmsg: sym!("sqlite3_errmsg"),
        free: sym!("sqlite3_free"),
        changes: sym!("sqlite3_changes"),
    }
}

fn sqlite_table(rt: &Rt) -> *mut u64 {
    // Cell 15 of the data page (ctx base + 15*8).
    let cell = unsafe { (rt.ctx as *mut u64).add(15) };
    let existing = unsafe { *cell };
    if existing != 0 {
        return existing as *mut u64;
    }
    let table = rt.alloc(66 * 16) as *mut u64;
    unsafe {
        core::ptr::write_bytes(table, 0, 66 * 2);
        *table = 1; // next handle
        *cell = table as u64;
    }
    table
}

fn sqlite_cstr(rt: &Rt, bytes: &[u8], what: &str) -> *const u8 {
    if bytes.contains(&0) {
        rt.fail(format_args!("{what} contains an interior NUL"));
    }
    let p = rt.alloc(bytes.len() + 1);
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        *p.add(bytes.len()) = 0;
    }
    p
}

fn sqlite_errmsg(api: &SqliteApi, db: *mut u8) -> &'static [u8] {
    let p = unsafe { (api.errmsg)(db) };
    if p.is_null() {
        return b"unknown sqlite error";
    }
    let mut len = 0usize;
    unsafe {
        while len < 4096 && *p.add(len) != 0 {
            len += 1;
        }
        core::slice::from_raw_parts(p, len)
    }
}

fn sqlite_lookup(rt: &Rt, handle: i64) -> *mut u8 {
    let table = sqlite_table(rt);
    let count = unsafe { *table.add(1) } as usize;
    for i in 0..count {
        let e = unsafe { table.add(2 + i * 2) };
        if unsafe { *e } == handle as u64 {
            return unsafe { *e.add(1) } as *mut u8;
        }
    }
    rt.fail(format_args!("sqlite: handle {handle} is not open"));
}

fn exec_sqlite_op(rt: &Rt, opcode: u64) {
    let api = sqlite_api(rt);
    match opcode {
        op::SQLITE_OPEN => {
            let path = rt.bytes_of(0);
            let cpath = sqlite_cstr(rt, path, "sqlite_open path");
            let mut db: *mut u8 = core::ptr::null_mut();
            let rc = unsafe { (api.open)(cpath, &mut db) };
            if rc != 0 {
                let msg = if db.is_null() {
                    b"sqlite3_open failed".as_slice()
                } else {
                    let m = sqlite_errmsg(&api, db);
                    unsafe { (api.close)(db) };
                    m
                };
                rt.fail(format_args!(
                    "sqlite_open {:?}: {}",
                    core::str::from_utf8(path).unwrap_or("<path>"),
                    core::str::from_utf8(msg).unwrap_or("<error>")
                ));
            }
            let table = sqlite_table(rt);
            let count = unsafe { *table.add(1) } as usize;
            if count >= 64 {
                unsafe { (api.close)(db) };
                rt.fail(format_args!("sqlite: too many open databases (max 64)"));
            }
            let handle = unsafe { *table };
            unsafe {
                *table = handle + 1;
                *table.add(1) = (count + 1) as u64;
                let e = table.add(2 + count * 2);
                *e = handle;
                *e.add(1) = db as u64;
            }
            rt.set_dst_i64(handle as i64);
        }
        op::SQLITE_EXEC => {
            let db = sqlite_lookup(rt, rt.i64_of(0));
            let sql = rt.bytes_of(1);
            let csql = sqlite_cstr(rt, sql, "sqlite_exec sql");
            let mut err: *mut u8 = core::ptr::null_mut();
            let rc = unsafe {
                (api.exec)(
                    db,
                    csql,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    &mut err,
                )
            };
            if rc != 0 {
                let msg: &[u8] = if err.is_null() {
                    sqlite_errmsg(&api, db)
                } else {
                    let mut len = 0usize;
                    let m = unsafe {
                        while len < 4096 && *err.add(len) != 0 {
                            len += 1;
                        }
                        core::slice::from_raw_parts(err, len)
                    };
                    // Copy before free: fail() never returns, but
                    // the message slice must stay valid until then.
                    let copy = rt.alloc_copy(m);
                    unsafe { (api.free)(err) };
                    unsafe { core::slice::from_raw_parts(copy, len) }
                };
                rt.fail(format_args!(
                    "sqlite_exec: {}",
                    core::str::from_utf8(msg).unwrap_or("<error>")
                ));
            }
            rt.set_dst_i64(unsafe { (api.changes)(db) } as i64);
        }
        op::SQLITE_QUERY => {
            let db = sqlite_lookup(rt, rt.i64_of(0));
            let sql = rt.bytes_of(1);
            let csql = sqlite_cstr(rt, sql, "sqlite_query sql");
            let mut stmt: *mut u8 = core::ptr::null_mut();
            let rc = unsafe {
                (api.prepare)(db, csql, -1, &mut stmt, core::ptr::null_mut())
            };
            if rc != 0 {
                rt.fail(format_args!(
                    "sqlite_query: {}",
                    core::str::from_utf8(sqlite_errmsg(&api, db)).unwrap_or("<error>")
                ));
            }
            let mut out = Buf::new(rt, MAX_STRING_BYTES, "sqlite_query result exceeds size limit");
            out.push_byte(b'[');
            if !stmt.is_null() {
                let mut rows = 0usize;
                loop {
                    let rc = unsafe { (api.step)(stmt) };
                    if rc == 101 {
                        break; // SQLITE_DONE
                    }
                    if rc != 100 {
                        let msg = sqlite_errmsg(&api, db);
                        let copy = rt.alloc_copy(msg);
                        let len = msg.len();
                        unsafe { (api.finalize)(stmt) };
                        rt.fail(format_args!(
                            "sqlite_query: {}",
                            core::str::from_utf8(unsafe {
                                core::slice::from_raw_parts(copy, len)
                            })
                            .unwrap_or("<error>")
                        ));
                    }
                    if rows > 0 {
                        out.push_byte(b',');
                    }
                    rows += 1;
                    if rows > 100_000 {
                        unsafe { (api.finalize)(stmt) };
                        rt.fail(format_args!(
                            "sqlite_query: more than 100000 rows; add a LIMIT"
                        ));
                    }
                    out.push_byte(b'{');
                    let ncols = unsafe { (api.column_count)(stmt) };
                    for i in 0..ncols {
                        if i > 0 {
                            out.push_byte(b',');
                        }
                        let name_ptr = unsafe { (api.column_name)(stmt, i) };
                        let name: &[u8] = if name_ptr.is_null() {
                            b"col"
                        } else {
                            let mut len = 0usize;
                            unsafe {
                                while len < 4096 && *name_ptr.add(len) != 0 {
                                    len += 1;
                                }
                                core::slice::from_raw_parts(name_ptr, len)
                            }
                        };
                        write_json_string(&mut out, name);
                        out.push_byte(b':');
                        // INTEGER=1 FLOAT=2 TEXT=3 BLOB=4 NULL=5
                        match unsafe { (api.column_type)(stmt, i) } {
                            1 => {
                                // Match interpreter: integer via f64 JSON
                                // number (exact for |v| < 2^53).
                                let x = unsafe { (api.column_int64)(stmt, i) } as f64;
                                if x.abs() < 1e15 && x == (x as i64) as f64 {
                                    let _ = write!(out, "{}", x as i64);
                                } else {
                                    let _ = write!(out, "{x}");
                                }
                            }
                            2 => {
                                let x = unsafe { (api.column_double)(stmt, i) };
                                if !x.is_finite() {
                                    unsafe { (api.finalize)(stmt) };
                                    rt.fail(format_args!(
                                        "sqlite_query: non-finite float value"
                                    ));
                                }
                                if x == 0.0 && x.is_sign_negative() {
                                    let _ = write!(out, "-0");
                                } else if x.abs() < 1e15 && x == (x as i64) as f64 {
                                    let _ = write!(out, "{}", x as i64);
                                } else {
                                    let _ = write!(out, "{x}");
                                }
                            }
                            3 => {
                                let p = unsafe { (api.column_text)(stmt, i) };
                                let len =
                                    unsafe { (api.column_bytes)(stmt, i) }.max(0) as usize;
                                let text: &[u8] = if p.is_null() {
                                    b""
                                } else {
                                    unsafe { core::slice::from_raw_parts(p, len) }
                                };
                                write_json_string(&mut out, text);
                            }
                            4 => {
                                let p = unsafe { (api.column_blob)(stmt, i) };
                                let len =
                                    unsafe { (api.column_bytes)(stmt, i) }.max(0) as usize;
                                out.push(b"\"blob:");
                                if !p.is_null() {
                                    let bytes =
                                        unsafe { core::slice::from_raw_parts(p, len) };
                                    for b in bytes {
                                        let _ = write!(out, "{b:02x}");
                                    }
                                }
                                out.push_byte(b'"');
                            }
                            _ => out.push(b"null"),
                        }
                    }
                    out.push_byte(b'}');
                }
                unsafe { (api.finalize)(stmt) };
            }
            out.push_byte(b']');
            if out.ptr.is_null() {
                out.reserve(1);
            }
            rt.set_dst_bytes(out.ptr, out.len);
        }
        op::SQLITE_CLOSE => {
            let handle = rt.i64_of(0);
            let table = sqlite_table(rt);
            let count = unsafe { *table.add(1) } as usize;
            let mut found: Option<usize> = None;
            for i in 0..count {
                let e = unsafe { table.add(2 + i * 2) };
                if unsafe { *e } == handle as u64 {
                    found = Some(i);
                    break;
                }
            }
            let i = match found {
                Some(i) => i,
                None => rt.fail(format_args!("sqlite: handle {handle} is not open")),
            };
            let db = unsafe { *table.add(2 + i * 2 + 1) } as *mut u8;
            // Swap-remove so the handle cannot be closed twice.
            unsafe {
                let last = table.add(2 + (count - 1) * 2);
                let e = table.add(2 + i * 2);
                *e = *last;
                *e.add(1) = *last.add(1);
                *table.add(1) = (count - 1) as u64;
            }
            let rc = unsafe { (api.close)(db) };
            if rc != 0 {
                rt.fail(format_args!(
                    "sqlite_close: {}",
                    core::str::from_utf8(sqlite_errmsg(&api, db)).unwrap_or("<error>")
                ));
            }
            rt.set_dst_bool(true);
        }
        _ => unreachable_op(rt, opcode),
    }
}

// ---- entry point ----

/// Single entry point called by AOT-generated code. See the module
/// docs for the context layout. Returns normally on success; on a
/// runtime error it prints to stderr and exits the process with 1.
#[no_mangle]
pub extern "C" fn pmd_rt(ctx: *mut Ctx) {
    let rt = Rt { ctx };
    let opcode = unsafe { (*ctx).op };
    match opcode {
        op::CONST_STR
        | op::CONST_BYTES
        | op::STR_LEN
        | op::BYTES_LEN
        | op::STR_CONCAT
        | op::BYTES_CONCAT
        | op::STR_EQ
        | op::STR_CMP
        | op::BYTES_EQ
        | op::STR_TO_BYTES
        | op::BYTES_TO_STR
        | op::I64_TO_STR
        | op::F64_TO_STR
        | op::STR_TO_I64
        | op::STR_TO_F64
        | op::PRINT_STR
        | op::STR_SLICE
        | op::BYTES_SLICE
        | op::BYTES_GET
        | op::STR_CONTAINS
        | op::STR_STARTS_WITH
        | op::STR_ENDS_WITH
        | op::STR_INDEX_OF
        | op::PRINT_F_INTERNAL => exec_string_op(&rt, opcode),
        op::JSON_PARSE
        | op::JSON_STRINGIFY
        | op::JSON_TYPE
        | op::JSON_GET
        | op::JSON_AT
        | op::JSON_LEN
        | op::JSON_AS_I64
        | op::JSON_AS_F64
        | op::JSON_AS_STR
        | op::JSON_AS_BOOL
        | op::JSON_NULL
        | op::JSON_FROM_I64
        | op::JSON_FROM_F64
        | op::JSON_FROM_STR
        | op::JSON_FROM_BOOL
        | op::JSON_PUSH
        | op::JSON_SET
        | op::JSON_VALID => exec_json_op(&rt, opcode),
        op::TIME_NOW_MS
        | op::RANDOM_SEED
        | op::RANDOM_NEXT_I64
        | op::RANDOM_RANGE
        | op::RANDOM_F64 => exec_stdlib_op(&rt, opcode),
        op::FILE_READ_STR | op::FILE_WRITE_STR | op::FILE_APPEND_STR | op::FILE_EXISTS => {
            exec_file_op(&rt, opcode)
        }
        op::FFI_CALL_I64 | op::FFI_CALL_STR => exec_ffi_op(&rt, opcode),
        op::SQLITE_OPEN | op::SQLITE_EXEC | op::SQLITE_QUERY | op::SQLITE_CLOSE => {
            exec_sqlite_op(&rt, opcode)
        }
        _ => unreachable_op(&rt, opcode),
    }
}

// ---- compiler-runtime support symbols ----
// core references these; there is no libc to provide them. Volatile
// accesses keep LLVM from recognizing the loops and replacing them
// with calls to themselves.

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let d = dst as *mut u8;
    let s = src as *const u8;
    let mut i = 0usize;
    while i + 8 <= n {
        let v = core::ptr::read_volatile(s.add(i) as *const u64);
        core::ptr::write_volatile(d.add(i) as *mut u64, v);
        i += 8;
    }
    while i < n {
        let v = core::ptr::read_volatile(s.add(i));
        core::ptr::write_volatile(d.add(i), v);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let d = dst as *mut u8;
    let s = src as *const u8;
    if (d as usize) <= (s as usize) {
        memcpy(dst, src, n)
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            let v = core::ptr::read_volatile(s.add(i));
            core::ptr::write_volatile(d.add(i), v);
        }
        dst
    }
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, c: i32, n: usize) -> *mut c_void {
    let d = dst as *mut u8;
    let byte = c as u8;
    let word = u64::from_ne_bytes([byte; 8]);
    let mut i = 0usize;
    while i + 8 <= n {
        core::ptr::write_volatile(d.add(i) as *mut u64, word);
        i += 8;
    }
    while i < n {
        core::ptr::write_volatile(d.add(i), byte);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let pa = a as *const u8;
    let pb = b as *const u8;
    let mut i = 0usize;
    while i < n {
        let (x, y) = (*pa.add(i), *pb.add(i));
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}

/// Referenced by core's unwind tables; panics abort, never unwind.
#[no_mangle]
pub extern "C" fn rust_eh_personality() {}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    // A panic here is a runtime bug, not a program error; still fail
    // deterministically instead of crashing with a signal.
    let msg = b"pmd runtime error: internal native runtime failure\n";
    unsafe {
        sys_write_all(2, msg.as_ptr(), msg.len());
    }
    sys_exit(1)
}

/// core's slice equality lowers to bcmp on some targets.
#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    memcmp(a, b, n)
}
