# cli_tools — CLI / JSON / file / FFI apps in Pmd

Three small applications written in Pmd (`.pds`), acceptance-tested on
Pmd 1.0.24 against an independent Python oracle, in both the interpreter
and the native x86_64 AOT build. They exist to answer a practical
question: **how far can you get building ordinary command-line tools in
Pmd today**, given that the language has no argv/env/stdin/exit-code/
stderr opcode (116 opcodes; verified — `argv`, `env_get`, `stdin_read`,
`exit` and `print_err` are all unknown opcodes, and `pmd run` rejects
extra arguments while a native binary silently ignores argv).

| App | Caps | Input contract | Exit codes |
|---|---|---|---|
| `json_processor.pds` | `stdio, fs_read, fs_write` | optional fixed-name config file | always 0 (see below) |
| `ffi_tool.pds` | `ffi` | environment variables via FFI | 0..125 chosen by env, 2 on usage error |
| `cli_tool.pds` | `fs_read, fs_write, ffi` | required fixed-name config file | 0 ok, 2 config error, 3 input error |

Run any of them with the interpreter or as a native binary; behaviour
(stdout, stderr, exit code, output files) is identical in both, which
the acceptance test checks case by case:

```sh
pmd run json_processor.pds
pmd build json_processor.pds --target x86_64 -o json_processor
./json_processor
```

> FFI note: the interpreter needs a glibc/dynamic build for `ffi`
> (the musl static build cannot `dlopen`). `cap ffi` is a full
> native-code trust boundary — only run FFI programs you trust as
> native code. The libc name is hard-coded as `libc.so.6` (Linux).

## The apps

### `json_processor.pds` — JSON/file processor, no FFI

Reads a JSON array of records
(`{"id","name","score","active","tags","meta":{"n",...}}`), filters by
`score >= min_score` and optionally `active`, streams kept records to
an output file as JSON Lines, and writes aggregates (kept / filtered /
invalid counts, score sum/min/max, id/tag/meta-n sums, name byte total)
to a summary JSON file and stdout as `key=value`.

Parameters come from an optional fixed-name config file in the current
directory, `json_processor.config.json`
(`input`/`output`/`summary` paths, `min_score`, `require_active`;
defaults `input.json` / `output.jsonl` / `summary.json` / `0.0` /
`false`). A present field with the wrong type is a config error.
Invalid records (not an object, non-integral `id`, wrong-typed fields,
non-array `tags`, non-object `meta`, non-integral `meta.n`) are counted
and skipped, never fatal. Malformed config/input, a non-array top
level, or a missing input prints `ERROR: ...`, writes an
`{"ok":false,"error":...}` summary, and prints `status=error`.

Because it uses no FFI it **cannot set a process exit code**: it always
exits 0, so callers must check `status=`/the summary file. That is the
price of least privilege; `cli_tool` shows the FFI alternative.

Tested with a generated 20,000-record file (Unicode names, nested
`meta`, boundary scores, sprinkled invalid rows; ~2.7 MB): both
runtimes together finish the case in about 1.2 s, output matching the
Python oracle exactly (floats within 1e-12 relative).

### `ffi_tool.pds` — libc through the FFI

Calls `abs` (including `abs(INT_MIN)`, which glibc wraps to
`INT_MIN` — undefined behaviour in C, reported as-is), `labs`,
`strlen` (byte length: `"héllo😀"` is 10), `strerror` (0/2/13/9999),
`setenv`/`getenv` round-trip and `getpid`, printing `key=value` lines.

Environment input uses the pattern that actually works (see
"Workarounds" below): `setenv(name, default, overwrite=0)` then
`getenv(name)`. `PMD_FFI_TOOL_NAME` (default `ffi_tool`; empty stays
empty) is reported back, and `PMD_FFI_TOOL_EXIT` (default `0`) selects
the exit code 0..125; anything else is a usage error on stderr with
exit 2. The value is validated byte-by-byte before parsing, because
`str_to_i64` aborts the program on bad input.

### `cli_tool.pds` — CLI-style text/JSON processor

Required fixed-name config `cli_tool.config.json`:
`{"input","output","mode":"text"|"json","needle"}` (`needle` optional,
default `""`). Errors go to stderr as `error: ...` with exit 2
(config/usage) or 3 (input missing, malformed JSON in json mode), and
no output file is written.

- **text mode** byte-scans the input (string slices are char-boundary
  checked, so byte work goes through `bytes`): bytes, lines (newline
  count plus a final unterminated line), words (separators space/tab/
  CR/LF), and lines containing `needle` (empty needle matches every
  line). Report JSON to the output file, `key=value` to stdout.
- **json mode** validates the input, writes it back normalised
  (`json_stringify`) to the output file, and reports the top-level
  `type` and `count` (array/object length, string byte length, else 0).

Invalid UTF-8 input is an unhandled runtime error (exit 1) in both
runtimes, because `file_read_str` is UTF-8-only and capped at 16 MiB.

## Workarounds for the missing CLI opcodes, evaluated

| Need | Workaround | Verdict |
|---|---|---|
| Parameters | Fixed-name JSON config file in cwd, read with `file_exists` + `file_read_str` + `json_valid` guards | **Works well.** Portable, least-privilege (`fs_read`), typed, defaults possible. Costs: caller must write a file; one instance per directory; no `--help`/flags UX. |
| Environment | FFI `setenv(name, default, 0)` then `getenv(name)` | **Works, with care.** A bare `getenv` of an unset variable returns NULL, which Pmd turns into a runtime error that aborts the program (exit 1, both runtimes) — there is no way to test "is it set?" without the `setenv`-default step. Empty-vs-unset is distinguishable after it. Requires `cap ffi` (full native trust) just to read config. |
| Exit code + stderr | FFI `write(2, ...)` + `exit(code)`; the FFI apps send all output via `write(1/2, ...)` | **Works.** Since 1.0.24 `print_*` streams immediately in both runtimes — it survives runtime errors and FFI `exit` and stays ordered against FFI `write` — but it still cannot reach stderr or set an exit code, so the FFI apps keep one channel for all three. Requires `cap ffi`. |
| stdin | `file_read_str "/dev/stdin"` | Works in both runtimes on Linux (verified), but Linux-only, UTF-8-only, 16 MiB cap, blocks until EOF. Not used by the apps. |
| argv | Read `/proc/self/cmdline` | **Not viable.** Native binaries see their real argv (NUL-separated), but under `pmd run` you see the interpreter's own argv and extra arguments are rejected by the CLI, so behaviour differs by runtime. Not used. |

Bottom line: a Pmd CLI tool today is practical if it is config-file
driven, and fully conventional (stderr + exit codes) if you accept the
FFI trust boundary. Argument parsing, pipes and `--help` are not
really available.

## Bugs found by these apps, fixed in 1.0.24

Building these apps against 1.0.23 exposed two defects, both fixed
in 1.0.24 and pinned by the acceptance probes below:

1. **Host-effect opcodes inside a function segfaulted native
   x86_64** (`file_exists`, `file_read_str`, `ffi_call_*`,
   `time_now_ms` in a `fn`; interpreter correct). Root cause: the
   native segment prologue did not align the stack, so the embedded
   runtime was entered on the wrong stack parity at even call
   depths. The apps keep host effects in the main segment as a
   readability split, but that is no longer required.
2. **The interpreter lost buffered stdout** on a runtime error or
   FFI `exit`, and reordered `print_*` against FFI `write`.
   `pmd run` now streams each printed line as it executes, matching
   native stdout byte-for-byte in program order.

## Language semantics worth knowing (verified by the tests)

- JSON numbers are f64: `9007199254740993` parses to
  `9007199254740992`; `json_as_i64` rejects non-integral numbers
  (guard with type + integral checks, as `json_processor` does).
  Duplicate object keys: last wins. `json_len` on a string is its
  **byte** length. `json_get` on a non-object is a runtime error
  (missing key on an object returns null). `json_valid` rejects
  trailing garbage, `NaN`, `1e999`, and nesting deeper than 128.
- Strings are UTF-8 with byte lengths/indices; `str_slice` off a char
  boundary is a runtime error — scan bytes via `str_to_bytes` /
  `bytes_get` / `bytes_slice` instead.
- There is no mutable local: accumulate across a counted `loop` with
  globals (`global_get`/`global_set`) and `select` a zero addend for
  skipped iterations. Values defined inside a jumped-over branch are
  not usable after the label — carry cross-branch state in globals.
- Runtime errors exit 1 in both runtimes; the message prefix differs
  (`error: frame N: ...` vs `pmd runtime error: frame N: ...`).
- `str_to_i64` and friends abort on bad input — validate first if the
  input is untrusted.

## Acceptance tests

```sh
python3 acceptance_test.py [--pmd PATH] [--keep]
```

The pmd binary comes from `--pmd`, `$PMD_BIN`, the repo
`target/release/pmd`, or the repo `dist/` glibc tarball. Each case runs interpreter + native in fresh
directories with identical inputs and checks stdout/stderr/exit-code
parity, output-file parity, and an independent Python oracle. Probe
cases pin the limitation behaviour above and the 1.0.24 fixes,
so a future fix shows up as a probe failure to update, not a silent
change.

Latest run on Pmd 1.0.24: **60 cases, 417 checks, all passing**
(large-JSON, boundary/invalid records, malformed config/input,
Unicode, CRLF, empty inputs, env/exit-code matrix, error exit codes,
and the probes). `pmd fmt --check` and `pmd audit` are clean for all
three apps, with exactly the capabilities in the table above.
