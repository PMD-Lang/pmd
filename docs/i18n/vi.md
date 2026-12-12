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

- 112 opcode, verifier, assembler (.pds), interpreter, decompiler
- Biên dịch AOT native cho Linux x86_64 và AArch64 (đủ 112 opcode, codegen vector SIMD)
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

**Benchmark và hỗ trợ AI (1.0.5):** cùng workload đo trên 11 ngôn ngữ (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; tốt nhất trong 5 lần chạy tính cả khởi động, hàng khởi động tốt nhất trong 20, output đối chiếu bằng nhau; phương pháp, bảng đầy đủ và giới hạn ở `benchmarks/RESULTS.md`, tái tạo bằng `python3 benchmarks/bench.py`). VM dùng chung rất nhiễu: chênh lệch dưới ~20% coi như hòa, và số vector/strings dao động giữa các lần chạy do tranh chấp băng thông nhớ/CPU dùng chung. Pmd native nhanh nhất ở khởi động (0.2 ms) và quét mảng (1.0 ms); ghi+đọc file (30.2 ms) thua sát nút Zig (28.7), thắng Rust/C/C++/Go; fib (4.9 ms) thua C/C++/Zig/Rust/Go, thắng Bun/Java/Node/Deno/Python; chuỗi (20.9 ms) thắng Java/Node/Deno/Python (Rust 22.5 coi như hòa), thua Go/C/Zig/C++/Bun; JSON (202.7 ms) thắng Go/Zig/Java/Node/Python, thua Bun/Deno và các parser viết tay Rust/C/C++ (không cùng điều kiện — xem RESULTS.md); vector (90.7 ms) và mảng (11.7 ms) còn thua nhóm native. HTTP một kết nối keep-alive: Pmd `/api/hello` 9564 req/s so với Go `net/http` 10531 (sát nút; `/health` 10201 so với 11064, `/` 7991 so với 11139). Bộ kiểm chứng kiểm tra chương trình 100k frame trong 133.7 ms. Máy chủ MCP có **16 tool** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) với chẩn đoán có cấu trúc (mã lỗi ổn định, vị trí frame/dòng, gợi ý sửa), cùng `llms.txt`, `llms-full.txt`, `AGENTS.md` và các chương trình chạy được trong `examples/agent/` cho AI agent.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 457.0 | 4.9 | 2.1 | 4.2 | 1.3 | 1.5 | 36.2 | 1.9 | 87.1 | 26.6 | 9.8 | 59.6 |
| strings x200k | 109.8 | 20.9 | 22.5 | 8.2 | 6.9 | 13.2 | 108.8 | 7.8 | 97.6 | 53.8 | 11.3 | 112.0 |
| json x200k | 490.2 | 202.7 | 61.2 | 1094.6 | 77.8 | 78.7 | 306.5 | 744.5 | 259.5 | 182.0 | 81.3 | 1328.2 |
| vector 1M f64 x10 | 142.7 | 90.7 | 11.3 | 21.7 | 16.7 | 19.1 | 94.9 | 8.8 | 110.5 | 70.9 | 27.8 | 1281.3 |
| arrays create/set/get x200k | 61.9 | 11.7 | 1.9 | 3.4 | 3.4 | 5.7 | 55.2 | 6.4 | 106.4 | 56.7 | 20.4 | 84.7 |
| arrays scan x100k | 17.2 | 1.0 | 1.1 | 2.7 | 1.4 | 2.6 | 36.1 | 1.1 | 87.0 | 41.1 | 10.0 | 39.1 |
| file write+read 44B x2000 | 38.0 | 30.2 | 31.3 | 53.2 | 34.1 | 33.1 | 127.5 | 28.7 | 118.4 | 85.7 | 37.4 | 93.9 |
| startup | 1.5 | 0.2 | 1.2 | 2.0 | 0.8 | 0.8 | 31.7 | 0.6 | 78.3 | 22.2 | 5.1 | 24.2 |

**Pmd 1.0.3 — công cụ phân tích cho agent:** `pmd repair` biến chương trình lỗi thành chẩn đoán có cấu trúc kèm patch máy đọc được, tự áp dụng sửa an toàn (thiếu capability, typo opcode/capability không mơ hồ) lặp tới khi verify pass; `pmd audit` báo cáo capability khai báo so với dùng thật và mọi điểm hiệu ứng, kèm verdict policy allow/deny cho CI; `pmd diff` so sánh hai chương trình bằng fingerprint SHA-256 chuẩn hoá (comment và đổi tên SSA không ảnh hưởng), kèm thay đổi opcode/capability/signature và cờ rủi ro hành vi; `pmd budget` ước tính frame thực thi (gấp vòng lặp hằng số), độ sâu/số lần gọi và bộ nhớ arena theo ngân sách người gọi đặt. Cả bốn đều là MCP tool (tổng 12), hỗ trợ `--json`, exit code cho CI, và không bao giờ chạy chương trình được phân tích.

**Pmd 1.0.4 — chứng chỉ chứng minh và phát lại xác định:** `pmd certify` cấp chứng chỉ chứng minh dạng JSON (`pmd-proof-certificate/1`) cho chương trình verify pass — fingerprint ngữ nghĩa, capability khai báo/dùng thật, điểm hiệu ứng, giới hạn gọi và tóm tắt ngân sách, niêm phong bằng digest SHA-256; `pmd verify-cert` tự verify lại chương trình và tính lại mọi trường một cách độc lập (thoát mã 1 nếu không hợp lệ), nên chứng chỉ không thể hợp lệ cho chương trình khác, capability rộng hơn hay giới hạn cao hơn. Đây không phải chữ ký mật mã: ai cũng cấp được chứng chỉ cho chương trình thật sự verify với đúng các capability đó. `pmd record` chạy chương trình trong interpreter và ghi mọi hiệu ứng capability (đồng hồ, ngẫu nhiên, file, FFI, in) theo thứ tự, nối chuỗi băm; `pmd replay` chạy lại bằng cách cấp lại đầu ra đã ghi mà không đọc đồng hồ hay RNG, không chạm file, không gọi FFI, và thoát mã 1 khi có bất kỳ sai lệch nào. Bản ghi chứa dữ liệu hiệu ứng trả về nên phải coi là nhạy cảm. Cả bốn cũng là MCP tool (`certify`, `verify_cert`, `record`, `replay`; tổng 16).

**Pmd 1.0.5 — benchmark mở rộng và tối ưu hiệu năng:** bộ benchmark mở rộng thành 11 ngôn ngữ kèm so sánh HTTP với Go `net/http`, và hai vòng tối ưu đo thật đã vào. Vòng 1: file I/O native đọc đúng kích thước `fstat` với buffer đường dẫn trên stack (trước: reserve 64 KiB rồi nhân đôi, heap phình ~192 KiB mỗi lần đọc nhỏ), ghi+đọc file 44B x2000 native 81.1 ms (1.0.2, thua interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` của interpreter mượn slot thay vì clone cả mảng mỗi lần đọc, quét mảng x100k interpreter 2508.5 → 17.2 ms (~146x); bỏ kiểm tra validity cho operand đã chứng minh được ở AOT (x86_64 + AArch64). Vòng 2: danh sách đối số cấp phát trên stack thay vì heap mỗi lần gọi — cùng với bỏ kiểm tra validity, fib(27) native 20.4 ms (1.0.2) → 4.9 ms; handler HTTP gọi trực tiếp trên thread kết nối, bỏ spawn thread stack 256 MB và verify lại mỗi request — `/api/hello` tăng ~2.9x lên 9564 req/s, `/` tăng ~2.3x lên 7991 req/s, gần Go 10531/11139; copy-on-write mảng dùng `rep movsb`; vòng lặp vector unroll 4 cặp SSE2 (8 f64/vòng) — không claim số gain cho hai mục cuối vì noise VM dùng chung lấn át. Vì sao vector/JSON/mảng còn thua nhóm native: vector SSE2 2-wide chưa AVX2 và 4 pass riêng chưa fusion; JSON cấp phát theo node; mảng copy-on-write mỗi lần set. Định dạng nhị phân `.pd` phiên bản 1.2, 112 opcode và 16 MCP tool không đổi.

## Trạng thái

Phiên bản 1.0.5 (Giai đoạn 9). Đặc tả đầy đủ ở SPEC.md (tiếng Anh); trang này là bản tóm tắt.

## Giới hạn đã biết

Chưa có TLS tích hợp (dùng reverse proxy), chưa HTTP/2/WebSocket, closure chữ ký cố định fn(i64) -> i64, package chỉ pin version chính xác, registry là thư mục (chưa có dịch vụ hosted).

Tài liệu đầy đủ: SPEC.md và README.md ở thư mục gốc repo.
