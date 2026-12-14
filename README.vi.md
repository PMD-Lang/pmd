[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — Ngôn ngữ lập trình nhị phân 128 bit cho AI agent" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Ngôn ngữ lập trình nhị phân 128 bit cho AI agent

**Pmd** là ngôn ngữ lập trình hệ thống đa dụng được thiết kế để AI agent
viết phần mềm bằng nó. Thay vì sinh ra hàng nghìn dòng văn bản để trình biên dịch
phải phân tích, suy luận và tối ưu lại, AI agent sinh trực tiếp các **lệnh
nhị phân 128 bit (16 byte)** đã chứa sẵn phép toán, toán hạng, kiểu kết quả
và bằng chứng để bộ kiểm chứng chứng minh chương trình an toàn. Pmd kiểm
chứng chương trình trong một lượt tuyến tính duy nhất và biên dịch thành
binary native độc lập, nhỏ gọn — không cần LLVM, không cần linker ngoài.

- Website: <https://pmdlang.com>
- Mã nguồn: <https://github.com/PMD-Lang/pmd>
- Liên hệ: <thuong@pmdlang.com>
- Bản phát hành hiện tại: **Pmd 1.0.28**
- Giấy phép: **MIT OR Apache-2.0**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

## Pmd trong một cái nhìn

| Hạng mục | Giá trị |
| :--- | :--- |
| Ngôn ngữ | Pmd |
| Định dạng nhị phân | `.pd`, phiên bản định dạng nhị phân 1.2 — frame lệnh cố định 16 byte (128 bit), magic `PMDC` |
| Định dạng văn bản | `.pds` — bản liệt kê ký hiệu dễ đọc, chuyển đổi qua lại với `.pd` không mất thông tin |
| Tập lệnh | 116 opcode |
| Bộ kiểm chứng | Kiểm chứng tĩnh một lượt (thứ tự SSA, giới hạn, làn kiểu, chữ ký hàm, giới hạn gọi, capability) |
| Backend native | AOT không dùng LLVM: Linux `x86_64`/`AArch64` phủ đủ 116 opcode; Windows PE và macOS Mach-O tập con lõi (59 opcode) |
| Thư viện chuẩn | Chuỗi, bytes, mảng, JSON, file, thời gian, số ngẫu nhiên và mạng TCP tích hợp sẵn |
| Công cụ cho AI | `pmd mcp` — máy chủ Model Context Protocol (tools, resources, prompts); `pmd lsp` cho trình soạn thảo |
| Binary | `pmd` (một binary duy nhất: trình biên dịch, web server, Lambda runtime, quản lý gói, MCP/LSP, debugger) |
| Giấy phép | MIT OR Apache-2.0 |

## Vì sao chọn Pmd?

Các ngôn ngữ như C, Go và Rust được thiết kế cho con người gõ văn bản. Khi
AI agent viết bằng những ngôn ngữ đó ngày nay, nó tạo ra các file văn bản
dài, và trình biên dịch tốn nhiều giây để phân tích cú pháp, giải ràng buộc
sở hữu và tìm tối ưu mà tác giả chưa hề nêu rõ.

Pmd loại bỏ lớp văn bản đó ở phía máy của lập trình:

1. **Không phân tích văn bản trên đường nóng.** Agent sinh trực tiếp lệnh
   nhị phân 16 byte, hoặc lắp ráp bản liệt kê `.pds` phẳng. Mỗi chương
   trình chỉ có một cách mã hóa chuẩn duy nhất, nên agent và công cụ luôn
   thống nhất chương trình nói gì — không mở rộng macro, không AST, không
   còn lớp lỗi cú pháp.
2. **An toàn được chứng minh trước khi chạy.** Bộ kiểm chứng kiểm tra thứ
   tự SSA, giới hạn toán hạng, tính nhất quán của làn kiểu, chữ ký hàm,
   giới hạn độ sâu và ngân sách gọi hàm, cấu trúc vòng lặp và quyền
   capability trong một lượt duyệt xuôi. Chương trình qua được kiểm chứng
   không thể đọc ngoài giới hạn, gọi vượt ngân sách, hay chạm vào tài
   nguyên chưa được cấp.
3. **Capability khai báo ngay từ đầu.** Header file 64 byte chứa mặt nạ
   capability (`stdio`, `fs_read`, `fs_write`, `net`, `clock`, `random`,
   `ffi`, `db`). Chương trình không có capability mạng thì không mở được socket;
   không có capability hệ thống file thì không chạm được vào file. Bộ kiểm
   chứng từ chối vi phạm trước khi chương trình chạy, nên chương trình do
   agent viết tự mang theo bản khai quyền của chính nó.
4. **Đệ quy bị chặn ngay từ cấu trúc.** Header khai báo độ sâu gọi tối đa
   và tổng ngân sách gọi. Vượt một trong hai giới hạn khi chạy là lỗi xác
   định, không bao giờ là crash hay treo máy.
5. **Đầu ra native nhỏ và nhanh.** Chương trình đã kiểm chứng biên dịch
   thẳng thành file thực thi Linux tĩnh độc lập cho `x86_64` và `AArch64`
   — không LLVM, không linker ngoài, không libc, không phụ thuộc runtime —
   với mã vector SIMD (SSE2 trên x86_64, NEON trên AArch64) ở những đoạn
   chương trình có dạng vector.
6. **Con người vẫn kiểm tra được mọi thứ.** `pmd decompile` hiện bản liệt
   kê `.pds` dễ đọc, `pmd inspect` tóm tắt module, `pmd trace` in từng
   frame khi chạy, và `pmd debug` bước qua chương trình từng frame. Con
   người định ra ranh giới — schema, capability, khẳng định — và agent tái
   sinh, tái kiểm chứng binary bên trong những ranh giới đó.

## Tính năng

- **IR nhị phân 128 bit** — 116 opcode bao phủ luồng dữ liệu vô hướng và
  vector, điều khiển cấu trúc, hàm và đệ quy có giới hạn, closure có
  capture, biến toàn cục và hằng của module, kiểu result với truyền lỗi,
  chuỗi và bytes, mảng copy-on-write, JSON, và I/O theo capability
  (console, file, đồng hồ, ngẫu nhiên, mạng TCP, FFI C-ABI).
- **Bộ kiểm chứng một lượt** — thứ tự SSA, giới hạn, làn kiểu, chữ ký hàm,
  độ sâu/ngân sách gọi, cấu trúc vòng lặp và quyền capability đều được
  chứng minh tĩnh trước khi bất cứ thứ gì chạy.
- **Trình biên dịch AOT native đầy đủ** — cả 116 opcode đều biên dịch được
  trên Linux `x86_64` lẫn `AArch64`, gồm chuỗi, JSON, truy cập file và
  mạng, closure và handler web. Đầu ra là file thực thi ELF64 tĩnh gọi
  syscall trực tiếp; chương trình dùng FFI thì liên kết động qua
  `dlopen`/`dlsym`.
- **Mã vector SIMD** — phép toán và rút gọn vector biên dịch thành lệnh
  AVX2 (x86_64, dispatch theo CPU lúc chạy với fallback SSE2) hoặc NEON
  (AArch64) với phần đuôi vô hướng; chuỗi phổ biến
  binop/binop/cmp/select_zero/reduce_sum được fusion thành một vòng lặp
  không vector trung gian.
- **Hiệu năng đo thật** — cùng workload trên 11 ngôn ngữ
  (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno,
  Bun, Python; tốt nhất trong năm lần chạy, tính cả khởi động tiến
  trình; bảng đầy đủ, phương pháp và giới hạn ở
  [`benchmarks/RESULTS.md`](./benchmarks/RESULTS.md), tóm tắt ở mục
  [Benchmark](#benchmark) bên dưới). Đợt đo này chạy trên host dùng
  chung khác và bận hơn (AMD EPYC 9D64) so với bản ghi, nên
  số tuyệt đối không so trực tiếp giữa hai bản; RESULTS.md có thêm
  số đo trước/sau trong cùng một phiên cho các tối ưu.
  Chênh lệch dưới ~20% coi như hòa. Pmd native nhanh nhất ở vector
  (7.5 ms), khởi động (0.6 ms) và quét mảng (1.3 ms), hòa Zig ở
  ghi+đọc file (93.6 so với 94.0 ms); fib (8.0 ms) thua
  C/C++/Zig/Rust/Go, thắng Bun/Java/Node/Deno/Python; chuỗi
  (18.8 ms) thua Go/C/Zig/Bun, thắng Rust/C++/Java/Node/Deno/Python;
  JSON (201.5 ms) thắng Go/Zig/Java/Node/Deno/Python, thua Bun và
  các parser viết tay Rust/C/C++; mảng (7.1 ms) thua Rust/Go/C/Zig.
  Native so với interpreter: vector **30.6x**, quét mảng **16.9x**,
  mảng **11.2x**, fib **68.7x**, chuỗi **5.6x**, khởi động
  **5.0x**, JSON **1.5x**, file I/O **1.2x**. Pmd Web phục vụ
  `/api/hello` ở **4964 req/s** so với Go `net/http` **4893 req/s**
  (một kết nối keep-alive; `/health` 5790 so với 4996, `/` 3713 so
  với 4649), và bộ kiểm chứng kiểm tra chương trình sinh tự động
  100k frame trong **171.4 ms**. Tái tạo bằng
  `python3 benchmarks/bench.py`.
- **Pmd Web** — `pmd new --web <dir>` tạo sẵn một website hoàn chỉnh mà
  handler xử lý yêu cầu viết bằng chính Pmd, và `pmd serve` / `pmd dev`
  chạy nó: HTTP/1.1 keep-alive, body chunked, header tùy chỉnh từ handler,
  gzip, file tĩnh, JSON API, cùng `/health` và `/metrics` Prometheus tích
  hợp sẵn.
- **Runtime AWS Lambda** — `pmd new --lambda <dir>` tạo sẵn dự án Lambda
  custom runtime (bootstrap + handler) nói chuyện với Lambda Runtime API;
  cùng binary native chạy trên Graviton (AArch64) và x86_64.
- **Quản lý gói** — phụ thuộc dạng path, registry và git khai báo trong
  `pmd.toml`, phiên bản đã xuất bản là bất biến, và lockfile checksum
  (`pmd.lock`) được kiểm tra bằng `pmd install --locked`.
- **Công cụ cho agent và trình soạn thảo** — `pmd mcp` mở toolchain qua
  Model Context Protocol với **22 tool** (`check`, `run`, `inspect`,
  `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`,
  `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`,
  `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`),
  resources và prompts; lời gọi thất bại trả chẩn
  đoán có cấu trúc (mã lỗi ổn định, vị trí frame/dòng, gợi ý sửa).
  `llms.txt`, `llms-full.txt`, `AGENTS.md` và `examples/agent/` giúp AI
  agent nắm nền trước khi viết mã. `pmd lsp` phục vụ trình soạn thảo với
  chẩn đoán, định dạng, hoàn thành, hover và nhảy tới định nghĩa,
  `pmd fmt` định dạng mã `.pds`, và `pmd debug` là trình gỡ lỗi theo
  frame.
- **Công cụ phân tích cho agent** — bốn câu trả lời máy đọc được
  về một chương trình, dạng lệnh CLI và MCP tool, không cái nào chạy
  chương trình: `pmd repair` trả chẩn đoán có cấu trúc kèm patch cụ thể
  cho chương trình lỗi và tự áp dụng sửa an toàn (thiếu capability,
  typo opcode/capability không mơ hồ) lặp tới khi verify pass;
  `pmd audit` báo cáo capability khai báo so với dùng thật và mọi điểm
  hiệu ứng (file/clock/random/FFI) kèm verdict policy allow/deny cho
  CI; `pmd diff` so sánh hai chương trình bằng fingerprint SHA-256
  chuẩn hoá — comment, số dòng và đổi tên SSA không ảnh hưởng, thay đổi
  giá trị/toán hạng/hiệu ứng thì có — kèm delta opcode/capability/
  signature và cờ rủi ro hành vi; `pmd budget` ước tính frame thực thi
  (gấp vòng lặp hằng số), độ sâu/số lần gọi và bộ nhớ arena theo ngân
  sách người gọi đặt. Cả bốn hỗ trợ `--json` và exit code cho CI.
- **Chứng chỉ chứng minh và phát lại xác định** — hai cách trao
  bằng chứng về một chương trình thay vì bắt người khác tin lời bạn.
  `pmd certify <file> [--out FILE] [--json]` cấp chứng chỉ chứng minh
  dạng JSON (`pmd-proof-certificate/1`, mặc định `<file>.cert.json`) cho
  chương trình verify pass: fingerprint ngữ nghĩa SHA-256, digest và
  kích thước `.pd`, số frame, chữ ký hàm, biến toàn cục/arena,
  capability khai báo/dùng thật/không dùng, mọi điểm hiệu ứng, thư viện
  FFI, giới hạn độ sâu và ngân sách gọi, tóm tắt ngân sách, và niêm
  phong digest SHA-256 trên JSON chuẩn hoá. `pmd verify-cert <file>
  <cert.json> [--json]` không tin người cấp: nó tự verify lại chương
  trình và tính lại mọi trường, thoát mã 1 khi có bất kỳ sai lệch nào —
  trường bị sửa, capability giả mạo, chương trình khác hay giới hạn bị
  nâng đều không thể hợp lệ. Giới hạn trung thực: chứng chỉ **không
  phải chữ ký mật mã** (không có khóa); ai cũng cấp được chứng chỉ cho
  chương trình thật sự verify với đúng các capability đó, nhưng không
  ai làm chứng chỉ hợp lệ cho chương trình khác, capability rộng hơn,
  giới hạn cao hơn hay chương trình bị bộ kiểm chứng từ chối, và
  `certify` từ chối chương trình không verify. `pmd record <file>
  [--out FILE] [--json] [--call FN --arg S ...]` chạy chương trình
  trong interpreter và ghi mọi hiệu ứng capability theo thứ tự — đồng
  hồ, ngẫu nhiên (seed/next/range/f64), đọc/ghi/nối thêm/kiểm tra tồn
  tại file, FFI và in — thành bản ghi JSON nối chuỗi băm
  (`pmd-replay-recording/1`); `--call` ghi một lần gọi handler
  web/Lambda cùng đối số của nó. `pmd replay <file> <recording.json>
  [--json]` chạy lại chương trình bằng cách cấp lại đầu ra đã ghi: nó
  không đọc đồng hồ hay RNG, không chạm hệ thống file (lệnh ghi chỉ
  được khớp và đếm, không thực hiện) và không gọi FFI, thoát mã 1 khi
  có bất kỳ sai lệch nào — hiệu ứng hay đầu vào khác, sự kiện thừa/
  thiếu/đổi thứ tự, đầu ra, kết quả hay lỗi khác, hoặc bản ghi bị sửa
  (digest và chuỗi băm). Lần chạy lỗi cũng ghi và phát lại đúng lỗi đó.
  Phát lại chỉ có ở interpreter (binary native AOT không ghi/phát lại),
  và bản ghi chứa dữ liệu hiệu ứng trả về (nội dung file, kết quả FFI)
  nên phải coi nhạy cảm như dữ liệu chương trình đã chạm. Cả bốn cũng
  là MCP tool (`certify`, `verify_cert`, `record`, `replay`).
- **Kiểm thử differential, bằng chứng bounds, telemetry** —
  `pmd difftest [--seed N] [--count N] [--native N] [--json]` sinh chương
  trình có seed (số học i64, hỗn hợp f64/string/array/JSON, điều khiển,
  lỗi kỳ vọng) và đối chiếu interpreter + native AOT với oracle độc lập,
  kèm mã nguồn tái hiện khi lệch (đã kiểm chứng 10.000 chương trình +
  200 native cho bản này); proof certificate mang `boundsEvidence` từ
  phân tích hằng số + khoảng (điểm truy cập proven-safe so với
  runtime-checked, `verify-cert` tính lại); `pmd telemetry <file>` chạy
  với đếm số lần thực thi chính xác theo opcode/frame dạng opt-in. Cả ba
  đều có tool MCP tương ứng (`difftest`, `telemetry`).
- **Gợi ý lịch phần cứng + tự động tinh chỉnh** — directive
  tùy chọn ở cấp cao nhất `schedule width 4 chunk 8192 workers 2
  align 32 locality stream fusion on` (kèm `pmd run/build
  --schedule SPEC`, ghi đè bằng `PMD_SCHEDULE`) gợi ý độ rộng
  vector, kích thước chunk, số worker, alignment, locality và
  fusion cho các kernel vector. Gợi ý chỉ là tư vấn: kết quả giống
  hệt từng bit dù bật hay tắt gợi ý, width/workers bị kẹp theo
  CPU, và gợi ý nằm trong một word header `.pd` đã dành sẵn nên
  binary format 1.2 và chương trình cũ không đổi. `pmd autotune`
  (MCP `autotune`) đo các ứng viên trong ngân sách thời gian, kiểm
  chứng từng ứng viên với oracle vô hướng, cache cấu hình thắng
  theo CPU + phiên bản compiler + kích thước workload, và báo cáo
  median, độ phân tán, speedup, chi phí tinh chỉnh và số lần chạy
  hòa vốn.
- **Quyền sở hữu bộ nhớ theo phiên bản** — buffer
  `vec<f64>` thuộc sở hữu trong main code với generation token:
  `own NAME vec_f64 COUNT gen KIND [PARAM]` khai báo buffer, `%s =
  own_snapshot NAME` lấy snapshot bất biến kèm token, và `%n =
  own_mutate %token %vec` tiêu thụ token hiện hành, cài vector
  mới và trả generation kế tiếp. Verifier theo dõi live token của
  mỗi buffer và reject stale token, alias conflict, double
  mutation, snapshot sau mutation, mutate trong counted loop,
  mutate điều kiện rồi mutate tiếp, và ownership trong function;
  snapshot cũ vẫn đọc được như vec thường và runtime generation
  check không bao giờ bị bỏ. Không opcode mới (vẫn 116) và binary
  format 1.2 không đổi (buffer thuộc sở hữu dùng arena descriptor
  kind=1 mà verifier cũ reject fail-closed, cộng flags byte trên
  `load_arena`). `pmd ownership <file> [--json]` (MCP `ownership`)
  báo cáo bằng chứng tĩnh; `examples/ownership.pds` chạy được.
  Phạm vi chỉ buffer `vec<f64>` ở main code, không áp toàn heap.
- **Hợp nhất toán tử SIMD mở rộng** — chuỗi vector hợp nhất
- **1.0.24** — Cứng hoá ứng dụng + ứng dụng mẫu: ba ứng dụng
  hoàn chỉnh trong `examples/apps/` (REST API + SQLite, công cụ
  CLI/JSON/FFI, data pipeline; bộ acceptance độc lập, 62 + 60
  cases/417 checks + 76 checks) dẫn tới ba fix: opcode host-effect
  native x86_64 (`file_*`, `ffi_call_*`, `time_now_ms`, SQLite)
  trong function không còn segfault ở độ sâu call chẵn (căn lề
  stack của segment); `pmd run` stream từng dòng in ra ngay khi
  thực thi nên stdout sống sót qua runtime error và FFI `exit`,
  giữ thứ tự với FFI `write`, khớp native; ZoneMap không còn
  đánh rơi site khi derived-vector filter-reduce đứng sau. Không
  opcode mới (116), binary format 1.2 không đổi, MCP vẫn 22
  tools, 301 tests.
- **Kiểm chứng soundness hình thức (formal)** — fragment lõi
  21 opcode i64/bool (`const_i64`, `const_bool`, `param`, `arg`,
  `arg_push`, `call`, `return`, `add_i`, `sub_i`, `mul_i`, `div_i`,
  `cmp_gt_i`, `cmp_lt_i`, `cmp_eq_i`, `select`, `not_bool`,
  `and_bool`, `or_bool`, `jump_if_false`, `print_i`, `print_bool`;
  chỉ `stdio`, không arena/global/capture, bắt buộc
  definedness/dominance, hàm kết thúc bằng `return`) mang đối
  tượng chứng minh suy diễn kiểu mà một checker độc lập suy diễn
  lại từ chương trình — chứng minh giả, sửa, niêm phong lại, cũ
  hoặc của chương trình khác đều bị từ chối. Định lý
  `core-soundness/1`: đánh giá theo semantics tham chiếu không
  bao giờ kẹt; nó hoàn thành hoặc kết thúc bằng lỗi đã định
  nghĩa (tràn số, chia cho 0, độ sâu gọi, ngân sách gọi) trong
  `(call_budget + 1) * frames` bước. Bề mặt: `pmd formal <file>
  [--json] [--proof-out FILE] [--check-proof FILE] [--eval]`,
  tool MCP `formal`, và `formalEvidence` trong chứng chỉ cạnh
  `boundsEvidence`. 95 opcode còn lại, sinh mã AOT native và an
  toàn bộ nhớ phía host rõ ràng không được bao phủ; xem
  `docs/FORMAL.md`. Không opcode mới (116), binary format 1.2
  không đổi, MCP tăng lên 22 tools, 273 tests.
- **Thực thi dạng cột (columnar)** — engine cột có kiểu phía host chuyển dữ liệu dạng hàng (mảng JSON các object, dạng của `sqlite_query`, hoặc buffer arena/owned của chương trình) thành cột f64/i64/bool/chuỗi mã hoá từ điển với bitmap hợp lệ và metadata zone-map theo block; một bộ lọc so sánh cộng một phép tổng hợp `count`/`sum`/`min`/`max`/`avg` chạy theo batch 1024 hàng với bỏ qua block, qua `pmd columnar` và tool MCP `columnar`. Null không bao giờ khớp bộ lọc và bị phép tổng hợp bỏ qua; tổng giống hệt từng bit so với quét hàng; `PMD_COLUMNAR=off` là fallback quét hàng đó. Chuyển đổi tốn thời gian thật: ở 1M hàng một query đơn trên dữ liệu mới thua quét hàng (tỉ lệ query đầu khoảng 0,19x) và bảng hoà vốn sau khoảng 5 query lặp lại. Không opcode mới (116), binary format 1.2 không đổi, MCP tăng lên 21 tools, 265 tests.
- **Bỏ qua block bằng ZoneMap** — interpreter cache metadata min/max theo block cho buffer arena/owned `vec<f64>` (theo generation sở hữu) và bỏ qua block chắc chắn không khớp mẫu cmp+select_zero+reduce_sum hoặc cmp+reduce_count; kết quả giống hệt từng bit, `PMD_ZONEMAP=off` tắt, `pmd zonemap` báo metadata. Kèm bản Linux glibc dynamic bên cạnh bản musl static (musl không dlopen được nên SQLite/FFI/TLS ở interpreter cần glibc/.deb) và sửa panic native compiler với main rỗng. Không opcode mới (116), binary format 1.2 không đổi, MCP vẫn 20 tools, 258 tests.
  native x86_64 nay bao phủ tối đa ba binop f64 nối chuỗi với bộ lọc
  cmp/select_zero tùy chọn, kết thúc bằng reduce_sum hoặc vector được
  lưu, cộng filter-reduce đơn thuần và map-reduce một binop; vec
  cmp/select/select_zero độc lập phát AVX2 (fallback SSE2/scalar không
  đổi, width cap vẫn ép SSE2, fusion=off tắt hợp nhất chuỗi với kết quả
  giống hệt). Không opcode mới (116), binary format 1.2 không đổi, MCP
  vẫn 20 tool, 246 test. Phát mã AArch64 NEON và interpreter không
  đổi; packed reduce_sum vẫn reassociate như trước.
- **Cấp phát thanh ghi linear-scan** — AOT native x86_64
  cấp phát giá trị scalar i64/bool/f64 vào r8..r11 bằng linear scan
  trên live interval SSA; frame slot vẫn là spill home, interval kết
  thúc tại call/merge/biên vòng lặp, và `PMD_REGALLOC=off` khôi phục
  phát mã frame-slot thuần. AArch64 và interpreter không đổi. Không
  opcode mới (116), binary format 1.2 không đổi, MCP vẫn 20 tool,
  258 test.
- **Không phụ thuộc ngoài** — toolchain chỉ cần Cargo để build; runtime
  native nhúng được biên dịch từ `runtime/pmd_rt.rs` và đi kèm trong repo.

## Benchmark

Ghi nhận ngày 2026-12-12 cho Pmd trên VM AMD EPYC 9D64 dùng
chung (4 vCPU, 7.8 GiB, Ubuntu 24.04.5): tốt nhất trong 5 lần chạy
tính cả khởi động tiến trình (hàng khởi động tốt nhất trong 20),
output đối chiếu bằng nhau giữa các bản cài đặt, chênh lệch dưới
~20% coi như hòa. Host này khác và bận hơn host của bản ghi (EPYC 9D25), nên số tuyệt đối không so trực tiếp giữa hai bản;
bảng trước/sau trong cùng một phiên ở RESULTS.md mới là bằng
chứng tối ưu của 1.0.6. Phiên bản: rustc 1.100.1 (`-O`), Go
1.27.5, gcc/g++ 13.3.0 (`-O2`), OpenJDK 25.0.5.1, Zig 0.17.1
(ReleaseFast), Node v24.22.1, Deno 2.9.9, Bun 1.4.4, Python
3.12.3. Phương pháp đầy đủ, bảng HTTP/verifier/biên dịch và giới
hạn: [`benchmarks/RESULTS.md`](./benchmarks/RESULTS.md). Tái tạo
bằng `python3 benchmarks/bench.py`.

Mili-giây, thấp hơn là tốt hơn:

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

Đọc trung thực: Pmd native nhanh nhất ở vector (7.5 ms), khởi
động (0.6 ms) và quét mảng (1.3 ms), hòa Zig ở ghi+đọc file
(93.6 so với 94.0 ms, thắng Rust 101.2, C++ 100.6, C 106.5, Bun
97.6 và Go 141.3). Fib (8.0 ms) thua C (2.1), C++ (2.1), Zig
(2.2), Rust (3.1) và Go (5.4), thắng Bun (18.3), Deno (49.5),
Java (57.0), Python (77.4) và Node (115.9). Chuỗi (18.8 ms) thua
Go (10.4), C (8.8), Zig (10.0) và Bun (17.3), thắng Rust (31.5),
C++ (19.8), Java, Node, Deno và Python. JSON (201.5 ms) thắng
Go/Zig/Java/Node/Deno/Python, thua Bun (115.9) — và thua
Rust/C/C++, mà mục JSON của chúng (như Java) là parser tối thiểu
viết tay cho document cố định, không phải thư viện JSON tổng
quát, nên hàng đó không cùng điều kiện; Go/Zig/Node/Deno/Bun/
Python/Pmd dùng JSON thật. Mảng (7.1 ms) thua Rust (2.5), Go
(5.8), C (5.3) và Zig (3.7). Java tính cả khởi động JVM và JIT
warmup. Vì sao fib/chuỗi/JSON/mảng còn thua một phần nhóm native:
fib là chuỗi gọi theo frame dispatch, chưa cấp phát thanh ghi qua
các lần gọi; chuỗi native đi qua mô hình cấp phát theo thao tác
của runtime nhúng; JSON vẫn cấp phát một node cho mỗi giá trị
(bỏ copy chuỗi và duyệt độ sâu, chưa bỏ node); mảng vẫn
cấp phát heap khi quá 16 phần tử và copy khi nguồn còn sống.

Tối ưu 1.0.6, đo trước/sau trong cùng một phiên (chỉ Pmd, tốt
nhất trong 9 lần, khởi động tốt nhất trong 20; bảng đầy đủ ở
RESULTS.md): vector native 220.5 → 7.8 ms (AVX2 dispatch lúc chạy
với fallback SSE2, fusion chuỗi binop/binop/cmp/select_zero/
reduce_sum không vector trung gian, unroll 16; NEON trên
AArch64), JSON native ~280 → ~117-186 ms tùy tải (chuỗi zero-copy,
stringify theo chunk, đường nhanh số nguyên, độ sâu lưu sẵn O(1))
và interpreter 575.8 → ~290 ms (giá trị chia sẻ bằng Arc, move
nguồn đã chết, parser/stringify theo chunk), mảng native 12.2 →
7.1 ms (set tại chỗ khi nguồn chứng minh được đã chết, scratch
stack 128 byte cho mảng nhỏ không thoát ra ngoài) và chuỗi
interpreter 122.4 → ~102 ms. Fib native không đổi trong noise
(8.0 ms cả hai phía của phiên đo).

HTTP, request tuần tự trên một kết nối keep-alive, tốt nhất trong
3 × 2000: Pmd `/api/hello` **4964 req/s** (p50 0.177 ms),
`/health` 5790 req/s, `/` 3713 req/s; Go `net/http` phục vụ cùng
body: `/api/hello` **4893 req/s**, `/health` 4996 req/s, `/`
4649 req/s — Pmd dẫn ở `/api/hello` và `/health`, Go dẫn ở `/`,
tất cả trong noise host dùng chung. Bộ kiểm chứng kiểm tra 100k
frame trong 171.4 ms (583,554 frame/s). `pmd build` biên dịch
fib(27) trong 2.9 ms thành binary 4,104 B và hello trong 3.3 ms
thành 98,312 B (rustc `-O`: 0.15 s, 4,493,088 B; `go build`:
0.11 s, 2,346,618 B; gcc `-O2`: 0.13 s, 16,000 B; Zig
ReleaseFast: 29.63 s, 4,138,816 B; javac: 1.14 s, 515 B .class;
binary toolchain `pmd` là 3,131,864 B; build sạch toolchain
40.8 s).

## Cài đặt

> **Trạng thái:** Pmd 1.0.28 là bản phát hành ổn định hiện tại. Pmd **chưa
> có trong kho gói Ubuntu chính thức** — `sudo apt install pmd` hiện chưa
> dùng được. Các đường hỗ trợ là gói `.deb`, tarball phát hành, script cài
> đặt, hoặc build từ mã nguồn bằng Cargo. Kho APT riêng và, dài hạn, đưa
> vào kho Ubuntu chính thức nằm trong lộ trình. Xem
> [`INSTALL_UBUNTU.vi.md`](./INSTALL_UBUNTU.vi.md) để đọc hướng dẫn Ubuntu
> đầy đủ bằng 12 ngôn ngữ.

### Ubuntu / Debian (gói `.deb`)

Tải `pmd_1.0.28_amd64.deb` từ trang phát hành tại
<https://github.com/PMD-Lang/pmd/releases> (hoặc từ <https://pmdlang.com>),
rồi cài bằng APT để phụ thuộc được xử lý tự động:

```bash
sudo apt install ./pmd_1.0.28_amd64.deb
pmd --version
```

Lệnh này cài binary `pmd` cho toàn hệ thống, sẵn sàng dùng trên máy làm
việc hoặc VPS.

### Tarball Linux

Tarball phát hành có cho `x86_64` và `AArch64`
(`pmd-1.0.28-linux-x86_64.tar.gz`, `pmd-1.0.28-linux-aarch64.tar.gz`), kèm
`SHA256SUMS` để kiểm tra. Archive giải nén thành thư mục con
`pmd-1.0.28-linux-x86_64/` chứa binary `pmd`, các file giấy phép và script
cài đặt:

```bash
tar -xzf pmd-1.0.28-linux-x86_64.tar.gz
cd pmd-1.0.28-linux-x86_64
./install.sh            # mặc định cài vào ~/.local
pmd --version
```

### Script cài đặt

Script cài đặt trong repo này cài từ tarball local, từ bản build local,
hoặc tải archive phát hành phù hợp từ GitHub Releases:

```bash
./install.sh                          # từ thư mục này / tarball
PMD_DOWNLOAD=1 ./install.sh           # tải Pmd 1.0.28 từ GitHub
PMD_VERSION=1.0.28 PMD_DOWNLOAD=1 ./install.sh ~/.local
```

Script nằm ở [`install.sh`](./install.sh) trong repo; hãy đọc trước khi
chạy, như với mọi trình cài đặt.

### Từ mã nguồn (Cargo)

Bạn cần toolchain Rust (`rustc` + `cargo`). Sau đó build từ bản checkout
local:

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
./target/release/pmd --version
# pmd 1.0.28
```

Build chính Pmd chỉ cần Cargo — không có crate ngoài nào. Cài binary vào
bất cứ đâu trên `PATH`, ví dụ:

```bash
sudo install -m 0755 target/release/pmd /usr/local/bin/
```


### Windows and macOS

Every release also ships `pmd-1.0.28-windows-x86_64.zip`
(`pmd.exe`), `pmd-1.0.28-macos-arm64.tar.gz`, and
`pmd-1.0.28-macos-x86_64.tar.gz`. The interpreter is complete
on all three systems; Windows/macOS native AOT covers the
59-opcode core subset. Binaries are not code-signed/notarized
yet, so SmartScreen/Gatekeeper may warn on browser downloads.

```sh
# macOS / Linux (Homebrew tap)
brew install PMD-Lang/pmd/pmd
```

```powershell
# Windows (Scoop bucket)
scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd
scoop install pmd
# or the checksum-verifying installer from the release zip:
.\install.ps1
```

Channel status (winget, Chocolatey, AUR, Snap, nixpkgs,
Homebrew core, notarization, code signing):
[`docs/DISTRIBUTION.md`](./docs/DISTRIBUTION.md).

## Bắt đầu nhanh

Tạo, kiểm chứng và chạy dự án Pmd đầu tiên của bạn:

```bash
pmd new my-ai-pipeline
cd my-ai-pipeline
pmd check src/main.pds    # kiểm chứng tĩnh một lượt
pmd run src/main.pds      # kiểm chứng và chạy
pmd build src/main.pds --target x86_64 -o my-ai-pipeline
./my-ai-pipeline          # binary native độc lập
```

Ví dụ có sẵn [`examples/hello.pds`](./examples/hello.pds) tính tổng bình
phương các giá trị arena lớn hơn `100.0`:

```text
# Tổng bình phương các giá trị arena lớn hơn 100.
cap stdio
arena a0 f64 4096 gen seq_mod 200
%data = load_arena a0
%limit = const_f64 100.0
%mask = cmp_gt %data %limit
%sq = mul_f %data %data
%kept = select_zero %mask %sq
%total = reduce_sum %kept
%ok = assert_finite %total
%out = print_f %ok
```

```bash
pmd check examples/hello.pds
pmd run examples/hello.pds        # in ra 46167000
pmd build examples/hello.pds --target x86_64 -o hello && ./hello
pmd build examples/hello.pds --target aarch64 -o hello_arm
pmd trace examples/hello.pds      # từng frame, khi nó chạy
```

Cùng một chương trình chạy giống hệt nhau dưới interpreter và dưới dạng
file thực thi native trên cả hai kiến trúc. Thêm ví dụ nằm trong
[`examples/`](./examples/): hàm và đệ quy, closure, chuỗi, mảng, JSON,
file I/O, FFI, gói, web server và một hàm Lambda.

### Bắt đầu nhanh với web (Pmd Web)

Tạo và chạy một website hoàn chỉnh với framework Pmd Web tích hợp sẵn.
`pmd new --web <dir>` tạo `src/main.pds` (handler xử lý yêu cầu, viết bằng
Pmd), `public/index.html`, `public/style.css`, `public/app.js`,
`public/404.html`, `pmd.toml` và một README:

```bash
pmd new --web my-site
cd my-site
pmd serve            # http://127.0.0.1:8080/  (Ctrl+C để dừng)
# pmd dev            # bí danh của pmd serve
```

Mở <http://127.0.0.1:8080/> trong trình duyệt, hoặc kiểm tra các endpoint
JSON bằng `curl -i http://127.0.0.1:8080/health` và
`curl -i http://127.0.0.1:8080/api/hello`.

## Pmd Web: Web server và framework

**Pmd Web** là framework web tích hợp sẵn: một máy chủ HTTP/1.1 mà logic
định tuyến và handler viết bằng Pmd (`.pds`), được tạo sẵn bằng
`pmd new --web <dir>` và chạy bằng `pmd serve` (bí danh `pmd dev`). Runtime
chủ sở hữu socket, phân tích yêu cầu và file tĩnh; chương trình handler sở
hữu các route. Một ví dụ tối thiểu có sẵn nằm trong
[`examples/web_server/`](./examples/web_server/).

| Route | Kết quả |
| :--- | :--- |
| `GET /` | `200 OK`, `public/index.html` (trang chỉ mục thư mục) |
| `GET /<file>` | `200 OK`, file từ `public/` với `Content-Type` đúng |
| `GET /health` | `200 OK`, trạng thái sức khỏe JSON kèm thời gian hoạt động |
| `GET /metrics` | `200 OK`, chỉ số Prometheus (`pmd_http_requests_total`, `pmd_up 1`, …) |
| `GET /api/hello` | `200 OK`, JSON từ handler Pmd |

```bash
pmd new --web my-site
cd my-site
pmd serve --port 8080
curl -i http://127.0.0.1:8080/
curl -i http://127.0.0.1:8080/health
curl -i http://127.0.0.1:8080/api/hello
```

Hợp đồng handler là một hàm duy nhất —
`fn handle(str, str, str, str, str) -> str` nhận method, path, query, body
và headers, và trả về `"<status>\n<content-type>\n<body>"`. Trả status `0`
nghĩa là chuyển tiếp yêu cầu sang file tĩnh, rồi 404. Handler đặt được
header phản hồi tùy chỉnh, yêu cầu phản hồi chunked, và khớp route chính
xác hoặc theo tiền tố. Máy chủ nói HTTP/1.1 với kết nối keep-alive, body
yêu cầu và phản hồi chunked, nén gzip, và đồng thời theo từng kết nối.
File tĩnh được phục vụ từ thư mục gốc tài liệu (`public/` mặc định, đổi
bằng `--docroot <path>`) với `Content-Type` đúng theo đuôi file; đường dẫn
không tồn tại trả `404.html` đã tạo sẵn (JSON dưới `/api/`), `HEAD` trả
header không body, method không hỗ trợ trả `405`, và các nỗ lực vượt thư
mục, dotfile, thoát qua symlink đều bị chặn (segment đầu tiên đúng
bằng `.well-known` thì được phục vụ, ví dụ `/.well-known/mcp.json`;
dotfile bên trong nó vẫn bị chặn).

**Triển khai trên VPS:** sao chép dự án lên máy chủ, cài Pmd (gói `.deb`
hoặc tarball ở trên), và chạy `pmd serve` dưới systemd, thường đứng sau
Nginx, Caddy hoặc LiteSpeed làm reverse proxy — TLS kết thúc ở proxy, với
mẫu sẵn trong [`examples/tls-proxy/`](./examples/tls-proxy/). Mặc định máy
chủ chỉ bind loopback (`127.0.0.1:8080`); truyền `--host 0.0.0.0` để mở ra
trực tiếp. [`Dockerfile`](./Dockerfile) và
[`docker-compose.yml`](./docker-compose.yml) đi kèm cho triển khai
container.

## Giao diện dòng lệnh

Toolchain là một binary duy nhất, `pmd`:

| Lệnh | Mô tả |
| :--- | :--- |
| `pmd new <dir>` | Tạo dự án Pmd mới (`pmd.toml`, `src/main.pds`) |
| `pmd new --web <dir>` | Tạo dự án Pmd Web (handler, file tĩnh `public/`, `pmd.toml`) |
| `pmd new --lambda <dir>` | Tạo dự án AWS Lambda custom runtime (`bootstrap`, handler, `event.json`) |
| `pmd check <file>` | Chạy bộ kiểm chứng tĩnh một lượt trên chương trình `.pds` hoặc `.pd` |
| `pmd run <file>` | Kiểm chứng và chạy một chương trình |
| `pmd build <file> [-o out] [--target pd\|x86_64\|aarch64]` | Build bytecode `.pd` (mặc định) hoặc file thực thi Linux native |
| `pmd serve [dir] [--port N] [--host IP] [--docroot DIR]` | Chạy máy chủ HTTP Pmd Web (mặc định `127.0.0.1:8080`) |
| `pmd dev [dir] [...]` | Bí danh của `pmd serve` |
| `pmd install [dir] [--locked]` | Giải quyết phụ thuộc path/registry/git, ghi `pmd.lock` |
| `pmd publish [dir] --registry <dir>` | Xuất bản một phiên bản gói bất biến vào thư mục registry |
| `pmd fmt [file...] [--check]` | Định dạng mã nguồn `.pds` |
| `pmd repair <file> [--json] [--max-rounds N] [--write] [--out FILE] [--allow-capability-escalation] [--allow a,b] [--deny a,b]` | Vòng lặp sửa lỗi: chẩn đoán + patch máy đọc được đã verify; tự áp dụng sửa an toàn tới khi verify pass; không tự thêm capability nếu chưa được phê duyệt rõ ràng (thoát mã 1 nếu không sửa được) |
| `pmd audit <file> [--json] [--allow a,b] [--deny a,b] [--fail-on-unused]` | Kiểm tra capability: khai báo so với dùng thật, điểm hiệu ứng, verdict policy (thoát mã 1 khi vi phạm) |
| `pmd diff <a> <b> [--json] [--fail-on-diff]` | So sánh ngữ nghĩa bằng fingerprint chuẩn hoá, kèm cờ rủi ro hành vi |
| `pmd budget <file> [--json] [--max-* N] [--strict-unknown]` | Ước tính ngân sách tĩnh: frame thực thi, độ sâu/số lần gọi, bộ nhớ arena (thoát mã 1 khi vượt ngân sách) |
| `pmd certify <file> [--out FILE] [--json]` | Cấp chứng chỉ chứng minh JSON cho chương trình verify pass (mặc định `<file>.cert.json`); từ chối chương trình không verify |
| `pmd verify-cert <file> <cert.json> [--json]` | Tự verify lại chương trình và tính lại mọi trường của chứng chỉ (thoát mã 1 nếu không hợp lệ) |
| `pmd record <file> [--out FILE] [--json] [--call FN --arg S ...]` | Chạy trong interpreter, ghi mọi hiệu ứng capability theo thứ tự (JSON nối chuỗi băm) |
| `pmd replay <file> <recording.json> [--json]` | Phát lại xác định một bản ghi, không chạm đồng hồ/RNG/file/FFI (thoát mã 1 khi sai lệch) |
| `pmd debug <file>` | Debugger tương tác theo từng frame |
| `pmd trace <file>` | Chạy và in từng frame khi nó thực thi |
| `pmd inspect <file>` | Tóm tắt module: header, capability, hàm, frame |
| `pmd decompile <file.pd>` | Hiện bản liệt kê `.pds` dễ đọc của module nhị phân `.pd` |
| `pmd mcp` | Máy chủ Model Context Protocol qua stdio (tools, resources, prompts) |
| `pmd lsp` | Máy chủ Language Server Protocol qua stdio |
| `pmd lambda-run [handler.pds]` | Vòng lặp AWS Lambda Runtime API |
| `pmd --version` | In phiên bản toolchain |

## Kiến trúc

### Định dạng nhị phân

File `.pd` bắt đầu bằng header 64 byte (magic `PMDC`, phiên bản định dạng
1.2, số lượng frame/hằng/arena, mặt nạ capability, checksum FNV-1a của
body, các trường bảng hàm và giới hạn gọi), tiếp theo là bể hằng, mô tả
arena, bể chuỗi, bảng hàm, bảng biến toàn cục, và chính dòng lệnh: các
frame cố định 16 byte trên **116 opcode**. Mỗi frame nêu một opcode, một
làn kiểu kết quả (`f64`, `i64`, `bool`, `vec<f64>`, `str`, `bytes`, mảng,
`json`, `closure`, `result_i64`, …), cờ, hai chỉ số frame nguồn, và một
giá trị tức thời. Ô đích của một frame là chính chỉ số của nó — chương
trình ở dạng SSA. Định dạng văn bản `.pds` là hình ảnh dễ đọc, không mất
thông tin của cùng chương trình: lắp ráp nó bằng toolchain, hoặc dịch
ngược bất kỳ `.pd` nào về `.pds` để xem xét. Bộ giải mã chấp nhận định
dạng 1.0, 1.1 và 1.2; không có thay đổi phá vỡ với chương trình cũ hơn.
Bố cục đầy đủ được đặc tả trong [`SPEC.md`](./SPEC.md) và [`docs/LIMITATIONS.md`](./docs/LIMITATIONS.md) (cú pháp dài dòng, bằng chứng chương trình lớn, tiết kiệm token chưa chứng minh — không tuyên bố con số nào — phạm vi HTTP native, và điều repair/certificate không bảo đảm).

### Bộ kiểm chứng

Kiểm chứng là một lượt duyệt xuôi duy nhất. Nó kiểm tra thứ tự SSA (toán
hạng tham chiếu frame trước đó của cùng đoạn), giới hạn toán hạng, tính
nhất quán của làn kiểu và phát tán vô hướng, chữ ký hàm và làn đối số,
capture của closure, biến toàn cục, giới hạn độ sâu và ngân sách gọi, cấu
trúc vòng lặp, và rằng mọi hiệu ứng — file, mạng, đồng hồ, ngẫu nhiên, FFI,
console — đều được bao phủ bởi một capability khai báo trong header.
Chương trình không qua kiểm chứng thì không bao giờ chạy: `pmd run` luôn
kiểm chứng trước, và trình biên dịch AOT chỉ biên dịch frame đã kiểm
chứng.

### Thực thi và backend AOT

Interpreter là ngữ nghĩa tham chiếu. Trình biên dịch AOT dịch cùng các
frame đã kiểm chứng thẳng thành mã native qua **hai backend không dùng
LLVM**:

| Đích | Đầu ra | Ghi chú |
| :--- | :--- | :--- |
| Linux `x86_64` | File thực thi `ELF64` tĩnh | Mã vector SSE2, syscall trực tiếp, không libc |
| Linux `AArch64` | File thực thi `ELF64` tĩnh | Mã vector NEON, syscall trực tiếp, không libc |

Cả 116 opcode đều biên dịch được trên cả hai đích, ở mọi làn, gồm chữ ký
hàm với tham số và giá trị trả về `str`/`bytes`/`json`. Sáu mươi opcode
dùng sinh mã nội tuyến; 52 opcode còn lại gọi một runtime native nhúng
(chuỗi, JSON, file/thời gian/ngẫu nhiên, FFI) chỉ được đưa vào khi chương
trình cần, nên binary số học thuần chỉ vài kilobyte. Chương trình dùng
FFI thì là ELF động, giải quyết `dlopen`/`dlsym` khi chạy. Ngữ nghĩa khớp
với interpreter: số học nguyên có kiểm tra, lỗi runtime xác định kèm thông
báo và mã thoát 1, ngẫu nhiên có hạt giống giống hệt interpreter từng
bit, và định dạng `f64` chính xác dạng thập phân ngắn nhất quay vòng được.

### Thư viện chuẩn

Các phép toán tích hợp sẵn bao phủ bề mặt hằng ngày, mỗi phép chạm ra thế
giới bên ngoài đều đứng sau quyền capability của nó:

| Lĩnh vực | Nội dung |
| :--- | :--- |
| Chuỗi và bytes | Độ dài, nối, so sánh, cắt, tìm kiếm, chuyển đổi UTF-8, định dạng/phân tích số |
| Mảng | `arr_i64` / `arr_f64` copy-on-write với truy cập kiểm tra giới hạn |
| JSON | Phân tích và chuỗi hóa object, array, string, number, boolean, null; giữ nguyên thứ tự khóa |
| File I/O | Đọc, ghi, nối thêm, tồn tại (`fs_read` / `fs_write`) |
| Thời gian và ngẫu nhiên | Mili giây kỷ nguyên Unix (`clock`); PRNG SplitMix64 có hạt giống (`random`) |
| Mạng | Runtime máy chủ TCP sau `net` (Pmd Web) |
| FFI | Gọi C-ABI theo capability (`ffi`) vào thư viện dùng chung |
| SQLite | `sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close` (`db`), `libsqlite3` hệ thống qua dlopen (Windows: `winsqlite3.dll`/`sqlite3.dll` qua LoadLibraryA) |

Các dự án ví dụ trong [`examples/`](./examples/) luyện từng lĩnh vực:
hello, hàm, closure, chuỗi, mảng, JSON, file I/O, FFI, gói, registry, web
server, mẫu TLS proxy và một hàm Lambda.

### Máy chủ MCP (`pmd mcp`)

`pmd mcp` là máy chủ Model Context Protocol JSON-RPC 2.0 qua stdio, cho AI
agent dùng toàn bộ toolchain một cách native. Nó mở **22 tool** —
`check`, `run`, `inspect`, `fmt`, `decompile`, `new` (tạo khung dự án
hello/web/lambda), `benchmark` (đo interpreter so với native),
`explain` (giải thích chương trình hoặc lỗi), và bốn công cụ phân tích
`repair` (chẩn đoán + patch máy đọc được, tự áp dụng sửa an toàn
theo vòng lặp), `audit` (capability khai báo so với dùng thật, điểm
hiệu ứng, verdict policy allow/deny), `diff` (so sánh ngữ nghĩa bằng
fingerprint chuẩn hoá) và `budget` (ước tính tĩnh frame thực thi/lần
gọi/bộ nhớ theo ngân sách người gọi) — cả bốn đều không chạy chương
trình được phân tích — và bốn công cụ chứng minh/phát lại
`certify` (cấp chứng chỉ chứng minh JSON), `verify_cert` (tính lại và
kiểm tra độc lập), `record` (chạy và ghi mọi hiệu ứng capability) và
`replay` (chạy lại xác định từ bản ghi, không chạm gì bên ngoài), và
hai công cụ `difftest` (kiểm thử differential có seed đối chiếu
oracle độc lập, gồm tập con native) và `telemetry` (đếm số lần thực
thi theo từng instruction, opt-in), công cụ `autotune` (tự
động tinh chỉnh phần cứng: đo các ứng viên lịch trên CPU này, kiểm
chứng từng ứng viên với oracle vô hướng trước khi được thắng), và
công cụ `ownership` (bằng chứng tĩnh về quyền sở hữu theo
phiên bản cho buffer `vec<f64>` thuộc sở hữu, chỉ phân tích),
công cụ `columnar` (lọc+tổng hợp dạng cột trên hàng
JSON/SQLite hoặc buffer arena, chạy query, không bao giờ chạy
chương trình) và công cụ `formal` (kiểm chứng soundness
hình thức cho fragment lõi 21 opcode, sinh chứng minh và kiểm
tra độc lập, không bao giờ chạy interpreter); **resources** giúp agent
nắm nền trước khi viết mã (`pmd://spec`, `pmd://readme`,
`pmd://opcodes` với cả 116 opcode và capability yêu cầu của chúng,
`pmd://llms`, `pmd://llms-full`, `pmd://agents`, cùng các ví dụ đi kèm
gồm `pmd://examples/agent/*`); và **prompts** để viết, rà soát, giải
thích và sửa chương trình. Lời gọi tool thất bại trả chẩn đoán có cấu
trúc — `code` lỗi ổn định, vị trí `frame`/`line` và `hint` sửa lỗi — và
lỗi assembler/verifier dạng văn bản thuần cũng kèm gợi ý tương tự. Với
agent không có MCP, `llms.txt` / `llms-full.txt` và `AGENTS.md` ở gốc
repo cùng các chương trình chạy được trong `examples/agent/` cung cấp
nền tảng tương tự. Trỏ MCP client của bạn vào lệnh `pmd mcp`; nó chờ
trên stdin, nên đừng chạy trần trong terminal. `pmd lsp` phục vụ trình
soạn thảo với chẩn đoán, định dạng, hoàn thành, hover và nhảy tới định
nghĩa. Mọi MCP tool đều có annotations (`readOnlyHint` /
`destructiveHint` / `idempotentHint` / `openWorldHint`) để client phân
biệt công cụ phân tích chỉ-đọc với công cụ thực thi (`run` /
`benchmark` / `record` / `telemetry`) khi xét duyệt.

### Extension cho AI agent

Repo đóng gói sẵn cho các AI coding agent chính, tất cả dùng chung
skill + MCP server (cần binary `pmd` trên PATH; gói không kèm binary):

- **Claude Code** — plugin + marketplace tự host:
  `claude plugin marketplace add PMD-Lang/pmd`, rồi
  `claude plugin install pmd@pmd-lang`.
- **Codex** — `AGENTS.md` + skill dự án (`.agents/skills/pmd/`), MCP
  qua `[mcp_servers.pmd]` trong `config.toml`, và plugin Codex
  (`.codex-plugin/`).
- **Cursor / Grok Build** — `.cursor/rules/pmd.mdc` (globs
  `**/*.pds`) + `.cursor/mcp.json`.
- **VS Code** — extension trong `editors/vscode/` (highlight đủ 116
  opcode, chẩn đoán/định dạng/hoàn thành/hover/định nghĩa qua
  `pmd lsp`, lệnh check/run/repair/audit, MCP provider cho agent
  mode); cài `.vsix` của release bằng
  `code --install-extension pmd-<version>.vsix`.
- **Gemini CLI** — `gemini extensions install
  https://github.com/PMD-Lang/pmd`.
- **Cline / Devin / generic** — `.muserules/pmd.md`, `AGENTS.md`,
  skill dùng chung trong `skills/pmd/`, và config MCP mẫu từng
  client trong `agents/configs/`.

Config MCP luôn là executable + args —
`{ "mcpServers": { "pmd": { "command": "pmd", "args": ["mcp"] } } }`
— không bao giờ là `"command": "pmd mcp"`. `pmd new` sinh sẵn
`AGENTS.md` + `.mcp.json` trong dự án mới. Hướng dẫn đầy đủ:
[docs/AGENT_EXTENSIONS.md](./docs/AGENT_EXTENSIONS.md).

## Tài liệu và ngôn ngữ

- [Đặc tả](./SPEC.md) — bố cục nhị phân, tập lệnh 116 opcode, quy tắc kiểm
  chứng, hợp đồng HTTP/Lambda và bảo đảm tương thích.
- [Nhật ký thay đổi](./CHANGELOG.md) và [lộ trình](./ROADMAP.md) — đã phát
  hành gì và dự định gì.
- [Hướng dẫn cài Ubuntu](./INSTALL_UBUNTU.vi.md) — `.deb`, tarball, script
  cài đặt và build từ mã nguồn, bằng 12 ngôn ngữ.
- [Ví dụ](./examples/) — chương trình chạy được cho mọi phần của ngôn ngữ,
  gồm [`examples/web_server/`](./examples/web_server/) và
  [`examples/lambda/`](./examples/lambda/).
- Website: <https://pmdlang.com> — đặc tả, ISA, CLI, MCP, thư viện chuẩn,
  hướng dẫn cài đặt, benchmark, cloud và nhật ký thay đổi bằng đủ
  12 ngôn ngữ.

Tóm tắt tài liệu có bằng cùng 12 ngôn ngữ như README này, dưới
[`docs/i18n/`](./docs/i18n/):
[English](./docs/i18n/en.md), [Tiếng Việt](./docs/i18n/vi.md),
[中文](./docs/i18n/zh.md), [日本語](./docs/i18n/ja.md),
[한국어](./docs/i18n/ko.md), [Русский](./docs/i18n/ru.md),
[Deutsch](./docs/i18n/de.md), [Français](./docs/i18n/fr.md),
[Español](./docs/i18n/es.md), [Português](./docs/i18n/pt.md),
[Italiano](./docs/i18n/it.md), [Nederlands](./docs/i18n/nl.md). Khi bản
dịch và văn bản tiếng Anh không thống nhất, văn bản tiếng Anh là chuẩn.

## Pmd Cloud

Pmd đi kèm các mảnh cần thiết để chạy phần mềm do AI sinh ra trên cloud:

- **Runtime AWS Lambda** — `pmd new --lambda my-fn` tạo sẵn một hàm Lambda
  (bootstrap + handler viết bằng Pmd) nói chuyện với Lambda Runtime API,
  với event và context được giao dưới dạng JSON; xem
  [`examples/lambda/`](./examples/lambda/).
- **Graviton / ARM64** — chương trình biên dịch chéo sang AArch64 với độ
  phủ đủ 116 opcode, và tarball toolchain `aarch64` Linux được xuất bản
  cùng các gói `x86_64`, sẵn sàng cho instance Graviton và hàm Lambda ARM.
- **Container** — [`Dockerfile`](./Dockerfile) đa giai đoạn và
  [`docker-compose.yml`](./docker-compose.yml) chạy web server Pmd dưới
  dạng container non-root với healthcheck `/health`, sẵn sàng cho ECS
  Fargate hoặc App Runner.
- **Quan sát** — framework web phục vụ `GET /health` và `GET /metrics`
  Prometheus ngay từ đầu.
- **Hồ sơ chương trình** — bản thảo hồ sơ AWS Activate và NVIDIA Inception
  nằm trong [`AWS_ACTIVATE.vi.md`](./AWS_ACTIVATE.vi.md) và
  [`NVIDIA_INCEPTION.vi.md`](./NVIDIA_INCEPTION.vi.md) (kèm bản tiếng Anh).

Hướng dẫn cloud nằm trên website tại <https://pmdlang.com/cloud/>.

## Trạng thái dự án và lộ trình

Pmd 1.0.28 là bản phát hành ổn định hiện tại: ngôn ngữ, bộ kiểm chứng,
trình biên dịch native, framework web, runtime Lambda, quản lý gói, máy
chủ MCP/LSP, trình định dạng và debugger đều hoàn chỉnh và đã kiểm tra —
301 test (Linux), với CI chạy định dạng, clippy, toàn bộ bộ test và kiểm tra build
AArch64 ở mỗi lần push. Gói phát hành (`.deb`, tarball `x86_64` và
`AArch64`, `SHA256SUMS`) được xuất bản trên GitHub Releases, và website
chính thức <https://pmdlang.com> đang hoạt động. Các giới hạn đã biết được
ghi trung thực trong [`SPEC.md`](./SPEC.md).

Các bước tiếp theo dự định, theo thứ tự rộng:

1. **Xuất bản và đóng gói** — kho APT riêng (`apt.pmdlang.com`), và cuối
   cùng là nộp vào kho Ubuntu chính thức.
2. **Hoàn thiện ngôn ngữ** — chữ ký closure và result tổng quát, kiểu FFI
   rộng hơn.
3. **Hiệu năng** — dispatch AVX2 và bộ cấp phát AOT có giải phóng.
4. **Hệ sinh thái** — khoảng phiên bản gói, registry hosted, transport MCP
   HTTP, LSP rename/references/incremental sync.
5. **Chiều sâu cloud** — payload streaming/binary của Lambda kiểm chứng
   trên AWS thật, HTTP/2, handler WebSocket lập trình được và parity host-runtime đầy đủ cho Windows/macOS.

Xem [`ROADMAP.md`](./ROADMAP.md) để đọc lộ trình kỹ thuật chi tiết.

## Đóng góp

Mọi đóng góp đều được chào đón. Hãy đọc
[`CONTRIBUTING.md`](./CONTRIBUTING.md) và
[`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md) trước. Vấn đề bảo mật nên theo
[`SECURITY.md`](./SECURITY.md); hỗ trợ chung được mô tả trong
[`SUPPORT.md`](./SUPPORT.md). Trước khi nộp, hãy chạy cùng các kiểm tra CI
chạy:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Giấy phép và liên hệ

Pmd được cấp phép kép theo [Giấy phép MIT](./LICENSE-MIT) hoặc
[Giấy phép Apache, Phiên bản 2.0](./LICENSE-APACHE), tùy bạn chọn. Việc
phân phối lại phải giữ thông báo ghi công trong [`NOTICE`](./NOTICE). Tên
và logo "Pmd" được quản lý bởi [`TRADEMARK.md`](./TRADEMARK.md); siêu dữ
liệu trích dẫn nằm trong [`CITATION.cff`](./CITATION.cff).

- Website: <https://pmdlang.com>
- Mã nguồn: <https://github.com/PMD-Lang/pmd>
- Email: <thuong@pmdlang.com>

## Lịch sử phiên bản

| Phiên bản | Điểm nổi bật |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Cấp phát thanh ghi linear-scan: giá trị scalar native x86_64 trong r8..r11, frame slot là spill home, bỏ store slot khi mọi use trong interval, fallback PMD_REGALLOC=off; AArch64 frame-slot không đổi; không opcode mới, binary format 1.2 không đổi, MCP 20 tool, 251 test. |
| 1.0.20 | Hợp nhất toán tử SIMD mở rộng: chuỗi hợp nhất native x86_64 tối đa ba binop với bộ lọc cmp/select_zero tùy chọn kết thúc bằng reduce_sum hoặc kết quả vector, filter-reduce đơn thuần, map-reduce, cmp/select/select_zero độc lập AVX2; sửa -0.0 ở đuôi hợp nhất; không opcode mới, binary format 1.2 không đổi, MCP 20 tool, 246 test. |
| 1.0.18 | Quyền sở hữu bộ nhớ theo phiên bản cho buffer `vec<f64>` thuộc sở hữu (`own`/`own_snapshot`/`own_mutate`, generation token kiểm chứng tĩnh, runtime generation check luôn bật; chỉ main code, không opcode mới, binary format 1.2 không đổi, `pmd ownership`); MCP tăng lên 20 tool. |
| 1.0.17 | Gợi ý lịch phần cứng (directive `schedule`, `--schedule`, `PMD_SCHEDULE`; chỉ là gợi ý, kết quả giống hệt từng bit, binary format 1.2 không đổi) và tự động tinh chỉnh phần cứng (`pmd autotune`, ứng viên được kiểm chứng, cache theo CPU); MCP tăng lên 19 tool. |
| 1.0.16 | Engine kiểm thử differential (`pmd difftest`, 10.000 chương trình có seed đối chiếu oracle + tập con native), bằng chứng bounds tĩnh trong proof certificate (phân tích hằng số + khoảng), telemetry theo từng instruction dạng opt-in (`pmd telemetry`); MCP tăng lên 18 tool. |
| 1.0.15 | Sửa theo technical review (PMD-001..013): chính sách capability cho repair + audit trail, phân tích bounds tĩnh, repair nhận biết kiểu đã verify, phạm vi/tamper test cho certificate, chẩn đoán loader SQLite, test differential/fuzz có seed, tài liệu giới hạn trung thực. |
| 1.0.14 | Sửa Windows (mã hóa SIB cho PE, SQLite qua winsqlite3.dll), phục vụ tĩnh `.well-known`, hiệu năng interpreter/native. |
| 1.0.13 | Proof pack: build từ mã nguồn sạch, website do Pmd phục vụ, API Pmd + SQLite, benchmark tải HTTP đã ghi lại; sửa CI macOS/Windows. |
| 1.0.12 | Hiệu năng native: codegen x86_64 và inline thao tác chuỗi/JSON; fib, chuỗi, JSON và mảng nhỏ đều nhanh hơn trong cùng phiên đo. |
| 1.0.11 | Bộ benchmark cho AI agent (50 tác vụ), benchmark vector công bằng và tài liệu định vị. |
| 1.0.10 | Sửa đa nền tảng: thư viện FFI theo nền tảng trong test, escape đường dẫn Windows trong `.pds` sinh ra, nhãn version trong tài liệu. |
| 1.0.9 | Sửa HTTP macOS (socket blocking); FFI trên Windows; `bootstrap.cmd` cho Lambda trên Windows. |
| 1.0.8 | Sửa CI: clippy sạch trên ARM/macOS/Windows (helper test x86_64-Linux được cfg-gate). |
| 1.0.7 | Backend Windows/macOS (lõi 59 opcode), opcode SQLite (tổng 116), WebSocket echo, TLS termination. |
| | Hiệu năng vector/JSON/mảng nhỏ: AVX2 dispatch và loop fusion, chuỗi JSON zero-copy, mảng sửa tại chỗ. |
|  | Benchmark 11 ngôn ngữ và so sánh HTTP với Go; sửa hiệu năng file I/O, quét mảng và fib. |
| 1.0.4 | Chứng chỉ chứng minh (`certify`/`verify-cert`) và record/replay xác định; MCP lên 16 tool. |
| 1.0.3 | Công cụ phân tích cho agent: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Chi tiết đầy đủ của mọi bản phát hành: [CHANGELOG.md](./CHANGELOG.md).
