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

**Benchmark và hỗ trợ AI:** đo thật native so với interpreter (tốt nhất trong 5 lần chạy, tính cả khởi động; phương pháp và giới hạn đầy đủ ở `benchmarks/RESULTS.md`, chạy lại bằng `python3 benchmarks/bench.py`): fib(27) **22,4x**, chuỗi **10,7x**, JSON **2,1x**, vector **1,8x**, và native **thua** I/O file (**0,4x**); Pmd Web phục vụ `/api/hello` ở **2.948 req/s** và bộ kiểm chứng kiểm tra chương trình 100k frame trong **246 ms**. Máy chủ MCP nay có **16 tool** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) với chẩn đoán có cấu trúc (mã lỗi ổn định, vị trí frame/dòng, gợi ý sửa), kèm `llms.txt`, `llms-full.txt`, `AGENTS.md` và các chương trình chạy được trong `examples/agent/` cho AI agent.

**Pmd 1.0.3 — công cụ phân tích cho agent:** `pmd repair` biến chương trình lỗi thành chẩn đoán có cấu trúc kèm patch máy đọc được, tự áp dụng sửa an toàn (thiếu capability, typo opcode/capability không mơ hồ) lặp tới khi verify pass; `pmd audit` báo cáo capability khai báo so với dùng thật và mọi điểm hiệu ứng, kèm verdict policy allow/deny cho CI; `pmd diff` so sánh hai chương trình bằng fingerprint SHA-256 chuẩn hoá (comment và đổi tên SSA không ảnh hưởng), kèm thay đổi opcode/capability/signature và cờ rủi ro hành vi; `pmd budget` ước tính frame thực thi (gấp vòng lặp hằng số), độ sâu/số lần gọi và bộ nhớ arena theo ngân sách người gọi đặt. Cả bốn đều là MCP tool (tổng 12), hỗ trợ `--json`, exit code cho CI, và không bao giờ chạy chương trình được phân tích.

**Pmd 1.0.4 — chứng chỉ chứng minh và phát lại xác định:** `pmd certify` cấp chứng chỉ chứng minh dạng JSON (`pmd-proof-certificate/1`) cho chương trình verify pass — fingerprint ngữ nghĩa, capability khai báo/dùng thật, điểm hiệu ứng, giới hạn gọi và tóm tắt ngân sách, niêm phong bằng digest SHA-256; `pmd verify-cert` tự verify lại chương trình và tính lại mọi trường một cách độc lập (thoát mã 1 nếu không hợp lệ), nên chứng chỉ không thể hợp lệ cho chương trình khác, capability rộng hơn hay giới hạn cao hơn. Đây không phải chữ ký mật mã: ai cũng cấp được chứng chỉ cho chương trình thật sự verify với đúng các capability đó. `pmd record` chạy chương trình trong interpreter và ghi mọi hiệu ứng capability (đồng hồ, ngẫu nhiên, file, FFI, in) theo thứ tự, nối chuỗi băm; `pmd replay` chạy lại bằng cách cấp lại đầu ra đã ghi mà không đọc đồng hồ hay RNG, không chạm file, không gọi FFI, và thoát mã 1 khi có bất kỳ sai lệch nào. Bản ghi chứa dữ liệu hiệu ứng trả về nên phải coi là nhạy cảm. Cả bốn cũng là MCP tool (`certify`, `verify_cert`, `record`, `replay`; tổng 16).

## Trạng thái

Phiên bản 1.0.4 (Giai đoạn 9). Đặc tả đầy đủ ở SPEC.md (tiếng Anh); trang này là bản tóm tắt.

## Giới hạn đã biết

Chưa có TLS tích hợp (dùng reverse proxy), chưa HTTP/2/WebSocket, closure chữ ký cố định fn(i64) -> i64, package chỉ pin version chính xác, registry là thư mục (chưa có dịch vụ hosted).

Tài liệu đầy đủ: SPEC.md và README.md ở thư mục gốc repo.
