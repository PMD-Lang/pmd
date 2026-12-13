# Pmd — Tiếng Việt (summary)

Pmd là ngôn ngữ lập trình nhị phân frame cố định cho AI agent, được thiết kế và viết mới hoàn toàn từ đầu. Chương trình là đồ thị các frame lệnh 16 byte; verifier tĩnh kiểm tra thứ tự SSA, giới hạn, lane kiểu, chữ ký hàm, giới hạn gọi hàm và capability trước khi chạy.

## Cài đặt

Từ tarball phát hành, gói .deb, hoặc biên dịch từ mã nguồn bằng Cargo (không dùng crate ngoài).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Tính năng

- 116 opcode, verifier, assembler (.pds), interpreter, decompiler
- Biên dịch AOT native cho Linux x86_64 và AArch64 (đủ 116 opcode, codegen vector SIMD)
- Pmd Web: HTTP server HTTP/1.1 với handler viết bằng chính Pmd (keep-alive, chunked, gzip)
- Package manager: dependency path, registry thư mục và git, kèm lockfile checksum
- MCP server (tools/resources/prompts), LSP (completion/hover/definition), debugger theo frame
- AWS Lambda custom runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmark và hỗ trợ AI (1.0.6):** cùng các workload đo trên 11 ngôn ngữ (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 gồm startup, dòng startup best of 20, output đã đối chiếu bằng nhau; phương pháp, bảng và giới hạn đầy đủ trong `benchmarks/RESULTS.md`, chạy lại bằng `python3 benchmarks/bench.py`). Đợt đo này chạy trên host chia sẻ khác và bận hơn (AMD EPYC 9D64) so với bản ghi 1.0.6, nên số tuyệt đối không so trực tiếp giữa hai bản; `benchmarks/RESULTS.md` có thêm số đo trước/sau trong cùng một phiên. Chênh lệch dưới ~20% coi như hòa. Pmd native nhanh nhất ở vector (7.5 ms), startup (0.6 ms) và array scan (1.3 ms), hòa Zig ở file write+read (93.6 so với 94.0 ms); fib (8.0 ms) thua C/C++/Zig/Rust/Go và thắng Bun/Java/Node/Deno/Python; strings (18.8 ms) thua Go/C/Zig/Bun và thắng Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) thắng Go/Zig/Java/Node/Deno/Python và thua Bun cùng các parser Rust/C/C++ viết tay (không cùng điều kiện — xem RESULTS.md); arrays (7.1 ms) thua Rust/Go/C/Zig. HTTP một kết nối keep-alive: Pmd `/api/hello` 4964 req/s so với Go `net/http` 4893 (`/health` 5790 so với 4996, `/` 3713 so với 4649). Verifier kiểm tra chương trình 100k frame trong 171.4 ms. MCP server có **20 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) với chẩn đoán có cấu trúc (mã lỗi ổn định, vị trí frame/dòng, gợi ý sửa), cùng `llms.txt`, `llms-full.txt`, `AGENTS.md` và chương trình `examples/agent/` chạy được cho AI agent.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 548.4 | 8.0 | 3.1 | 5.4 | 2.1 | 2.1 | 57.0 | 2.2 | 115.9 | 49.5 | 18.3 | 77.4 |
| strings x200k | 105.8 | 18.8 | 31.5 | 10.4 | 8.8 | 19.8 | 127.5 | 10.0 | 133.1 | 52.1 | 17.3 | 138.1 |
| json x200k | 294.1 | 201.5 | 77.9 | 1271.4 | 93.9 | 111.1 | 379.9 | 1197.1 | 351.1 | 211.1 | 115.9 | 1542.1 |
| vector 1M f64 x10 | 229.1 | 7.5 | 14.9 | 28.2 | 23.9 | 28.6 | 119.6 | 13.0 | 148.0 | 71.4 | 37.5 | 1726.2 |
| arrays create/set/get x200k | 79.5 | 7.1 | 2.5 | 5.8 | 5.3 | 9.1 | 79.3 | 3.7 | 139.8 | 61.1 | 31.5 | 108.8 |
| arrays scan x100k | 21.9 | 1.3 | 2.1 | 4.5 | 2.4 | 3.9 | 51.1 | 2.2 | 111.0 | 36.2 | 12.7 | 49.3 |
| file write+read 44B x2000 | 111.5 | 93.6 | 101.2 | 141.3 | 106.5 | 100.6 | 231.1 | 94.0 | 217.3 | 149.3 | 97.6 | 197.0 |
| startup | 2.7 | 0.6 | 2.0 | 3.6 | 1.5 | 1.5 | 47.2 | 1.3 | 110.2 | 30.9 | 9.6 | 33.3 |

**Pmd 1.0.3 — công cụ phân tích cho agent:** `pmd repair` biến chương trình lỗi thành chẩn đoán có cấu trúc kèm patch máy đọc được, tự áp dụng sửa an toàn (thiếu capability, typo opcode/capability không mơ hồ) lặp tới khi verify pass; `pmd audit` báo cáo capability khai báo so với dùng thật và mọi điểm hiệu ứng, kèm verdict policy allow/deny cho CI; `pmd diff` so sánh hai chương trình bằng fingerprint SHA-256 chuẩn hoá (comment và đổi tên SSA không ảnh hưởng), kèm thay đổi opcode/capability/signature và cờ rủi ro hành vi; `pmd budget` ước tính frame thực thi (gấp vòng lặp hằng số), độ sâu/số lần gọi và bộ nhớ arena theo ngân sách người gọi đặt. Cả bốn đều là MCP tool (tổng 12), hỗ trợ `--json`, exit code cho CI, và không bao giờ chạy chương trình được phân tích.

**Pmd 1.0.4 — chứng chỉ chứng minh và phát lại xác định:** `pmd certify` cấp chứng chỉ chứng minh dạng JSON (`pmd-proof-certificate/1`) cho chương trình verify pass — fingerprint ngữ nghĩa, capability khai báo/dùng thật, điểm hiệu ứng, giới hạn gọi và tóm tắt ngân sách, niêm phong bằng digest SHA-256; `pmd verify-cert` tự verify lại chương trình và tính lại mọi trường một cách độc lập (thoát mã 1 nếu không hợp lệ), nên chứng chỉ không thể hợp lệ cho chương trình khác, capability rộng hơn hay giới hạn cao hơn. Đây không phải chữ ký mật mã: ai cũng cấp được chứng chỉ cho chương trình thật sự verify với đúng các capability đó. `pmd record` chạy chương trình trong interpreter và ghi mọi hiệu ứng capability (đồng hồ, ngẫu nhiên, file, FFI, in) theo thứ tự, nối chuỗi băm; `pmd replay` chạy lại bằng cách cấp lại đầu ra đã ghi mà không đọc đồng hồ hay RNG, không chạm file, không gọi FFI, và thoát mã 1 khi có bất kỳ sai lệch nào. Bản ghi chứa dữ liệu hiệu ứng trả về nên phải coi là nhạy cảm. Cả bốn cũng là MCP tool (`certify`, `verify_cert`, `record`, `replay`; tổng 16).

**Pmd 1.0.5 — benchmark mở rộng và tối ưu hiệu năng:** bộ benchmark mở rộng thành 11 ngôn ngữ kèm so sánh HTTP với Go `net/http`, và hai vòng tối ưu đo thật đã vào. Vòng 1: file I/O native đọc đúng kích thước `fstat` với buffer đường dẫn trên stack (trước: reserve 64 KiB rồi nhân đôi, heap phình ~192 KiB mỗi lần đọc nhỏ), ghi+đọc file 44B x2000 native 81.1 ms (1.0.2, thua interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` của interpreter mượn slot thay vì clone cả mảng mỗi lần đọc, quét mảng x100k interpreter 2508.5 → 17.2 ms (~146x); bỏ kiểm tra validity cho operand đã chứng minh được ở AOT (x86_64 + AArch64). Vòng 2: danh sách đối số cấp phát trên stack thay vì heap mỗi lần gọi — cùng với bỏ kiểm tra validity, fib(27) native 20.4 ms (1.0.2) → 4.9 ms; handler HTTP gọi trực tiếp trên thread kết nối, bỏ spawn thread stack 256 MB và verify lại mỗi request — `/api/hello` tăng ~2.9x lên 9564 req/s, `/` tăng ~2.3x lên 7991 req/s, gần Go 10531/11139; copy-on-write mảng dùng `rep movsb`; vòng lặp vector unroll 4 cặp SSE2 (8 f64/vòng) — không claim số gain cho hai mục cuối vì noise VM dùng chung lấn át. Vì sao vector/JSON/mảng còn thua nhóm native: vector SSE2 2-wide chưa AVX2 và 4 pass riêng chưa fusion; JSON cấp phát theo node; mảng copy-on-write mỗi lần set. Định dạng nhị phân `.pd` phiên bản 1.2, 112 opcode và 16 MCP tool không đổi.

**Pmd 1.0.6 — hiệu năng vector, JSON và mảng nhỏ:** AVX2 dispatch lúc chạy (CPUID/OSXSAVE/XCR0) với fallback SSE2 và fusion chuỗi binop/binop/cmp/select_zero/reduce_sum (một vòng lặp, không vector trung gian; NEON trên AArch64) đưa vector native 220.5 → 7.8 ms trong cùng phiên đo, nhanh nhất bảng 11 ngôn ngữ ở 7.5 ms. JSON có chuỗi zero-copy, stringify theo chunk, đường nhanh số nguyên và độ sâu lưu sẵn O(1) ở runtime native, cùng giá trị chia sẻ bằng Arc và move nguồn đã chết ở interpreter (JSON interpreter 575.8 → ~290 ms cùng phiên). Mảng set tại chỗ khi nguồn chứng minh được đã chết và mảng nhỏ không thoát ra ngoài dùng scratch stack 128 byte (mảng native 12.2 → 7.1 ms cùng phiên). AVX2 cmp/select_zero độc lập chưa phát riêng. Định dạng nhị phân `.pd` phiên bản 1.2, 112 opcode và 16 MCP tool không đổi.

**Pmd 1.0.7 — backend Windows/macOS, SQLite, WebSocket và TLS:** `pmd build --target windows-x86_64` xuất file thực thi console PE32+ (import kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) và `--target macos-arm64` xuất file Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, chữ ký ad-hoc). Cả hai mới phủ tập con lõi inline 59 opcode trong 1.0.7; các opcode host-operation (chuỗi, JSON, file I/O, FFI, SQLite, `print_str`/`print_f`) bị từ chối theo tên, nên đây chưa phải parity đầy đủ cho Windows/macOS — Linux x86_64/AArch64 vẫn là đích đầy đủ 116 opcode. Bốn opcode SQLite mới (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, capability `db`) dùng `libsqlite3` hệ thống qua dlopen trong interpreter và binary native Linux; kết quả truy vấn là mảng JSON các object (giới hạn 100.000 dòng). Pmd Web có endpoint WebSocket echo RFC 6455 tại `/ws` (echo text/binary, ping→pong, bắt tay đóng; chưa phải bus pub/sub lập trình được) và TLS tích hợp qua OpenSSL hệ thống (`pmd serve --tls-cert PEM --tls-key PEM`; thiếu libssl là lỗi khởi động, không bao giờ âm thầm quay về plaintext). GitHub Actions nay chạy matrix macOS/Windows/Ubuntu (x86_64 + ARM64) thực thi native các output PE/Mach-O/ELF. Định dạng nhị phân `.pd` phiên bản 1.2 không đổi; ISA tăng lên 116 opcode và MCP vẫn 16 tool.

**Pmd 1.0.12 — hiệu năng native:** codegen x86_64 đếm ngược ngân sách bước, cache kết quả frame trước trong rax, gấp hằng const_i64 thành immediate, fill mảng scratch nhỏ bằng SSE, và inline const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (đường lỗi vẫn qua runtime nhúng nên thông báo không đổi). Đo cùng phiên best-of-9 gồm startup: fib(27) 5,14→3,57 ms, strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, mảng nhỏ x200k 7,34→1,75 ms (VM dùng chung, nhiễu; xem benchmarks/RESULTS.md). Định dạng nhị phân 1.2, 116 opcode, 16 tool MCP không đổi.

## Trạng thái

Phiên bản 1.0.19 (Giai đoạn 9). Đặc tả đầy đủ ở SPEC.md (tiếng Anh); trang này là bản tóm tắt.

## Giới hạn đã biết

Chưa có TLS tích hợp (dùng reverse proxy), chưa HTTP/2/WebSocket, closure chữ ký cố định fn(i64) -> i64, package chỉ pin version chính xác, registry là thư mục (chưa có dịch vụ hosted).

Tài liệu đầy đủ: SPEC.md và README.md ở thư mục gốc repo.

## Định vị (1.0.11)

Pmd hướng tới phân khúc AI-native secure execution runtime: con người đặt yêu cầu và giới hạn, agent sinh chương trình, verifier kiểm chứng trước khi chạy, capability giới hạn tác động. Xem `docs/POSITIONING.md` để biết so sánh trung thực với WebAssembly/eBPF/LLVM IR/PCC và giới hạn verifier. Harness agent và benchmark công bằng ở `benchmarks/agent_harness.py` và `benchmarks/fair_vector.py`; kết quả agent giả lập chỉ kiểm chứng pipeline, không phải bằng chứng về model.

## Proof pack (1.0.13)

`docs/PROOF_PACK.md` ghi quy trình kiểm chứng tái lập: build từ mã nguồn sạch, website do Pmd phục vụ, API Pmd + SQLite (`examples/proof_pack/`), benchmark tải HTTP thật (`benchmarks/proof_pack.py`, 2000 request, đồng thời 16, 0 lỗi ghi nhận 2026-12-12 trên VM dùng chung).

## Sửa Windows, `.well-known` và hiệu năng (1.0.14)

Trình ghi PE cho Windows nay phát byte SIB cho các biến cục bộ `[rsp+disp]` trong helper `write_all` (thiếu nó, displacement bị giải mã thành SIB sai), test giai thừa của tập con lõi định nghĩa `%one` trước lệnh nhảy và khẳng định output của interpreter trên mọi host, và interpreter nạp SQLite trên Windows qua `LoadLibraryA` (`winsqlite3.dll`, rồi `sqlite3.dll`; thiếu thư viện vẫn là lỗi có tên `libsqlite3 not found`). `pmd serve` phục vụ segment đầu tiên đúng bằng `.well-known` (ví dụ `/.well-known/mcp.json`); mọi dot-segment khác vẫn 403. Interpreter không còn cấp phát tên segment/mục call-stack hay buffer slot cho mỗi lần gọi, tra cache dead-source theo segment, và peek operand chuỗi/JSON/vector thay vì clone; code native x86_64 bỏ qua việc materialize các `const_i64` mà mọi lần dùng đều gấp thành immediate và cache con trỏ danh sách tham số trong rax qua `arg`/`arg_push`/`call`. Định dạng nhị phân 1.2, 116 opcode, 16 tool MCP không đổi. Việc chạy native trên Windows vẫn cần job CI windows-2025 xác nhận.

## Sửa theo technical review (1.0.15)

Repair không tự thêm capability theo mặc định: phê duyệt bằng `--allow-capability-escalation` hoặc `--allow a,b` (`--deny` luôn thắng), mọi quyết định capability đều nằm trong audit trail. Patch của repair nhận biết kiểu và được verify bằng cách assemble lại trước khi trả về (`add_i` với i64+str không còn gợi ý `add_f`); biến chưa định nghĩa chỉ tự sửa khi ứng viên duy nhất và đã verify. Verifier nay từ chối index mảng chắc chắn ngoài giới hạn theo phân tích tĩnh (index hằng + độ dài đã biết, index âm, mảng rỗng); index động vẫn giữ runtime check. Proof certificate chứa phạm vi/TCB và từ chối version cũ, byte bị sửa, capability bị đổi, trường lạ và chương trình không khớp. Lỗi nạp SQLite nêu mọi ứng viên đã thử, lỗi loader của hệ điều hành và symbol `sqlite3_*` bị thiếu (`PMD_SQLITE_LIBRARY` ghim thư viện). Test differential/fuzz có seed đối chiếu interpreter, oracle và native. Giới hạn trung thực (cú pháp dài dòng, chương trình lớn, tiết kiệm token chưa chứng minh, HTTP native, repair không hiểu nghiệp vụ) nằm ở `docs/LIMITATIONS.md` — không tuyên bố con số tiết kiệm token nào. Định dạng nhị phân 1.2, 116 opcode, 16 tool MCP không đổi.

## Kiểm thử differential, bằng chứng bounds, telemetry (1.0.16)

Engine kiểm thử differential (`pmd difftest`, 10.000 chương trình có seed đối chiếu oracle + tập con native), bằng chứng bounds tĩnh trong proof certificate (phân tích hằng số + khoảng), telemetry theo từng instruction dạng opt-in (`pmd telemetry`); MCP tăng lên 18 tool.

## Gợi ý lịch và tự động tinh chỉnh (1.0.17)

Gợi ý lịch phần cứng (directive `schedule`, `pmd run/build --schedule`, `PMD_SCHEDULE`) gợi ý độ rộng vector, kích thước chunk, số worker, alignment, locality và fusion; kết quả giống hệt từng bit với mọi lịch và binary format 1.2 không đổi. `pmd autotune` đo các ứng viên trong ngân sách thời gian, kiểm chứng từng ứng viên với oracle vô hướng, và cache cấu hình thắng theo CPU + phiên bản compiler + kích thước workload; MCP tăng lên 19 tool.

## Quyền sở hữu bộ nhớ theo phiên bản (1.0.18)

Quyền sở hữu bộ nhớ theo phiên bản cho buffer `vec<f64>` thuộc sở hữu trong main code: `own NAME vec_f64 COUNT gen KIND [PARAM]` khai báo buffer, `%s = own_snapshot NAME` lấy snapshot bất biến kèm generation token, và `%n = own_mutate %token %vec` tiêu thụ token hiện hành, cài vector mới và trả generation kế tiếp. Verifier theo dõi live token của mỗi buffer và reject stale token, alias conflict, double mutation, snapshot sau mutation, mutate trong counted loop, mutate điều kiện rồi mutate tiếp, và ownership trong function; snapshot cũ vẫn đọc được như vec thường. Runtime generation check không bao giờ bị bỏ. Không opcode mới (vẫn 116) và binary format 1.2 không đổi (buffer thuộc sở hữu dùng arena descriptor kind=1 mà verifier cũ reject fail-closed, cộng flags byte trên frame `load_arena`). `pmd ownership <file> [--json]` và MCP tool `ownership` báo cáo bằng chứng; MCP tăng lên 20 tool.

## Hợp nhất toán tử SIMD mở rộng (1.0.19)

Chuỗi vector hợp nhất native x86_64 nay bao phủ tối đa ba binop f64 nối chuỗi với bộ lọc cmp/select_zero tùy chọn, kết thúc bằng reduce_sum hoặc vector được lưu, cộng filter-reduce đơn thuần và map-reduce một binop. Vec cmp/select/select_zero độc lập phát AVX2, trong khi fallback SSE2/scalar không đổi, width cap vẫn ép SSE2 và fusion=off tắt hợp nhất chuỗi với kết quả giống hệt. Không opcode mới (116), binary format 1.2 không đổi, MCP vẫn 20 tool và có 246 test. Phát mã AArch64 NEON cùng interpreter không đổi, và packed reduce_sum vẫn reassociate như trước.
