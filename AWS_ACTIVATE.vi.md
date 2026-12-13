# AWS Activate Founders — Bản thảo hồ sơ cho Pmd

> Nội dung hồ sơ nháp cho chương trình AWS Activate Founders, soạn cho
> Pmd 1.0.19. Hãy điền các trường trong ngoặc vuông trước khi nộp.
> **Pmd không phải là đối tác của AWS** và chưa có bất kỳ quan hệ đối tác,
> chứng thực hay credit nào từ AWS; tài liệu này chỉ là bản thảo hồ sơ.
> Tài liệu không khẳng định khách hàng, doanh thu hay traction không có thật.

[English](AWS_ACTIVATE.md)

## Thông tin người nộp

| Trường | Giá trị |
| --- | --- |
| Dự án / sản phẩm | Pmd (`.pd`) — ngôn ngữ lập trình nhị phân cho AI agent |
| Founder | Pham Van Thuong |
| Email liên hệ | thuong@pmdlang.com |
| Website | https://pmdlang.com |
| Mã nguồn | https://github.com/PMD-Lang/pmd |
| Phiên bản hiện tại | 1.0.19 |
| Pháp nhân / ngày thành lập | [điền trước khi nộp] |
| Quốc gia | Việt Nam |
| Tài khoản AWS | [điền trước khi nộp — Activate Founders yêu cầu tài khoản AWS gói Paid Tier] |

## Pmd là gì

Pmd là ngôn ngữ lập trình mã nguồn mở (MIT) được thiết kế để AI agent viết,
kiểm chứng và chạy. Chương trình là đồ thị các khung lệnh cố định 16 byte
(128 bit) — 116 opcode trong một mã hóa chuẩn duy nhất, nên không có mơ hồ
phân tích cú pháp giữa agent và công cụ. Bộ kiểm chứng tĩnh (verifier) kiểm
tra cấu trúc, giới hạn, kiểu, giới hạn lời gọi và quyền truy cập (file,
mạng, FFI, console) trước khi bất cứ thứ gì được thực thi, vì vậy chương
trình do agent sinh ra mang theo bản kê quyền của chính nó và không thể chạm
vào tài nguyên không được cấp. Dạng symbolic assembler (`.pds`) giúp mọi
chương trình vẫn đọc và kiểm toán được bởi con người, và trình biên dịch AOT
sinh file thực thi Linux native cho x86_64 và AArch64, gồm mã vector SIMD
(SSE2 / NEON).

Toàn bộ toolchain đóng gói trong một binary `pmd` duy nhất, không phụ thuộc
crate bên ngoài: verifier, interpreter, trình biên dịch AOT, package manager,
MCP và LSP server, formatter và frame debugger.

## Vì sao Pmd chạy trên AWS

Pmd đã hướng trực tiếp tới các workload trên AWS:

- **AWS Lambda custom runtime** — `pmd new --lambda` tạo sẵn dự án Lambda
  custom runtime: bootstrap nói chuyện với Lambda Runtime API cùng handler
  viết bằng Pmd nhận event dạng JSON. Handler do agent sinh và đã kiểm chứng
  tĩnh rất hợp với các hàm Lambda ngắn hạn, quyền tối thiểu.
- **Graviton / AArch64** — trình biên dịch AOT sinh file thực thi Linux
  AArch64 native và bản phát hành 1.0.19 có tarball aarch64
  (`pmd-1.0.19-linux-aarch64.tar.gz`), nên chương trình Pmd và chính toolchain
  chạy native trên EC2 Graviton và Lambda (arm64) mà không cần giả lập.
- **Web server** — Pmd Web là HTTP/1.1 server tích hợp (`pmd serve`) với
  handler viết bằng Pmd, phục vụ file tĩnh, cùng endpoint `/health` và
  `/metrics` (kiểu Prometheus) tích hợp sẵn, sẵn sàng chạy sau load balancer
  trên EC2/ECS hoặc dạng container image (repo có sẵn Dockerfile và
  docker-compose).
- **Observability** — endpoint `/metrics` tích hợp và log server có cấu trúc
  được thiết kế để đưa vào dashboard và alarm của CloudWatch.

## Kế hoạch sử dụng credit

Credit Activate sẽ dùng để build, kiểm thử và host phần cloud của Pmd —
không dùng cho chi phí kinh doanh chung. Thứ tự ưu tiên dự kiến:

1. **Lambda** — CI và smoke test cho Lambda custom runtime của Pmd trên cả
   x86_64 và arm64, cùng một hàm demo công khai trình diễn handler do agent
   viết và đã kiểm chứng.
2. **EC2 (gồm Graviton)** — máy CI và build bản phát hành cho tarball
   x86_64/aarch64 và gói `.deb`, máy benchmark, và kiểm thử output native
   của trình biên dịch AOT trên phần cứng Graviton thật.
3. **ECS / Fargate** — chạy Pmd Web server dạng container cho phần động của
   website dự án và các demo công khai, kiểm chứng toàn trình đường triển
   khai Dockerfile/compose.
4. **S3 + CloudFront** — host artifact bản phát hành (tarball, `.deb`,
   checksum) và website/tài liệu tĩnh tại pmdlang.com với CDN phía trước.
5. **CloudWatch** — log, metrics và alarm cho các workload demo và website
   nêu trên.

## Giai đoạn và traction (nói thẳng)

Pmd là dự án mã nguồn mở giai đoạn đầu, do founder trực tiếp dẫn dắt. Phiên
bản 1.0.19 đã phát hành với website công khai (pmdlang.com), repo GitHub công
khai (PMD-Lang/pmd), tài liệu 12 ngôn ngữ và gói Linux tải về cho x86_64 và
AArch64. Dự án **chưa** có khách hàng trả phí, doanh thu hay số liệu áp dụng
đáng kể, và hồ sơ này không khẳng định điều đó. Mục tiêu ngắn hạn là thu hút
developer: giúp người xây AI agent chạy chương trình Pmd đã kiểm chứng trên
Lambda và Graviton thật dễ dàng, đồng thời công bố benchmark và hướng dẫn
triển khai AWS có thể tái lập.

## Đề nghị

Được nhận vào AWS Activate Founders cùng credit tương ứng, dùng như mô tả
trên cho Lambda, EC2/Graviton, ECS/Fargate, S3, CloudFront và CloudWatch
trong lúc câu chuyện triển khai AWS của Pmd được xây dựng và kiểm chứng công
khai.

## Liên kết

- Website: https://pmdlang.com
- GitHub: https://github.com/PMD-Lang/pmd
- Bản phát hành (v1.0.19): https://github.com/PMD-Lang/pmd/releases/tag/v1.0.19
- Liên hệ: Pham Van Thuong <thuong@pmdlang.com>
