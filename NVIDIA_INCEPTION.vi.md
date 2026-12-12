# NVIDIA Inception — Bản thảo hồ sơ cho Pmd

> Nội dung hồ sơ nháp cho chương trình NVIDIA Inception, soạn cho Pmd 1.0.13.
> Hãy điền các trường trong ngoặc vuông trước khi nộp.
> **Pmd hiện chưa hỗ trợ GPU** — thực thi trên GPU là hạng mục roadmap tương
> lai, được ghi rõ như vậy bên dưới. Bản thảo này không khẳng định khách
> hàng, doanh thu hay traction không có thật, và không khẳng định quan hệ
> đối tác nào với NVIDIA.

[English](NVIDIA_INCEPTION.md)

## Thông tin người nộp

| Trường | Giá trị |
| --- | --- |
| Dự án / sản phẩm | Pmd (`.pd`) — ngôn ngữ lập trình nhị phân cho AI agent |
| Founder | Pham Van Thuong |
| Email liên hệ | thuong@pmdlang.com |
| Website | https://pmdlang.com |
| Mã nguồn | https://github.com/PMD-Lang/pmd |
| Phiên bản hiện tại | 1.0.13 |
| Pháp nhân / ngày thành lập | [điền trước khi nộp] |
| Quốc gia | Việt Nam |
| Giai đoạn | Dự án mã nguồn mở giai đoạn đầu, founder trực tiếp dẫn dắt (MIT) |

## Pmd là gì

Pmd là hạ tầng cho AI agent (AI agent infrastructure): ngôn ngữ lập trình
được thiết kế để AI agent viết, kiểm chứng và chạy, thay vì để con người gõ.
Chương trình là đồ thị các khung lệnh cố định 16 byte (128 bit) — 116 opcode
trong một mã hóa chuẩn duy nhất, không mơ hồ phân tích cú pháp. Trước khi
bất cứ thứ gì được thực thi, bộ kiểm chứng tĩnh chứng minh cấu trúc, giới
hạn, kiểu, giới hạn lời gọi và quyền truy cập (file, mạng, FFI, console),
nên code do agent sinh ra mang theo bản kê quyền của chính nó và chạy được
với quyền tối thiểu. Dạng symbolic (`.pds`) giúp chương trình vẫn kiểm toán
được bởi con người, và trình biên dịch AOT sinh file thực thi Linux native
cho x86_64 và AArch64 kèm sinh mã vector SIMD (SSE2 / NEON).

Toolchain là một binary `pmd` duy nhất không phụ thuộc bên ngoài: verifier,
interpreter, trình biên dịch AOT, web server, AWS Lambda custom runtime,
package manager, MCP và LSP server (để agent và editor điều khiển trực
tiếp), formatter và frame debugger. Tài liệu được xuất bản bằng 12 ngôn ngữ.

## Vì sao dự án phù hợp với NVIDIA Inception

AI agent ngày càng cần *thực thi* code do chính chúng sinh ra — công cụ,
pipeline dữ liệu, lớp keo inference, tự động hóa — một cách an toàn và với
tốc độ native. Pmd là lớp thực thi đã kiểm chứng cho loại code đó: ngữ nghĩa
khung lệnh xác định, kiểm tra quyền tĩnh và output native AOT, được thiết kế
từ đầu cho chương trình do máy sinh ra thay vì chắp vá lên ngôn ngữ cho con
người.

Bước tiếp theo tự nhiên cho workload của agent là tính toán tăng tốc. Đồ thị
chương trình khung cố định, đã kiểm chứng tĩnh của Pmd rất hợp để offload
công việc dạng vector: trình biên dịch đã nhận diện phép toán vector và sinh
mã SIMD trên CPU (SSE2/NEON hiện nay), và chính đồ thị đã kiểm chứng đó là
đơn vị chúng tôi dự định hạ xuống GPU kernel.

## Roadmap GPU (công việc tương lai — chưa hỗ trợ)

Nói rõ ràng: **Pmd 1.0.13 không có hỗ trợ GPU.** Bản phát hành hiện tại không
có CUDA backend, không sinh GPU kernel và không tích hợp thư viện NVIDIA
nào. Các hạng mục roadmap chúng tôi sẽ theo đuổi với sự hỗ trợ của Inception:

1. **Sinh mã GPU** — backend CUDA/PTX (hoặc NVVM) cho trình biên dịch AOT,
   hạ các vùng vector/đồ thị đã kiểm chứng của chương trình `.pd` xuống GPU
   kernel, giữ nguyên bảo đảm giới hạn và quyền của verifier qua ranh giới
   CPU/GPU.
2. **Workload inference của agent** — chạy chương trình xử lý dữ liệu và lớp
   keo embedding/inference do agent sinh trên GPU NVIDIA với cùng mô hình
   quyền tối thiểu, benchmark công khai.
3. **Truy cập phần cứng cho phát triển và CI** — máy/phần cứng GPU NVIDIA để
   phát triển và kiểm thử liên tục GPU backend, điều mà dự án mã nguồn mở do
   founder dẫn dắt khó tự chi trả.
4. **Hệ sinh thái** — hướng dẫn và kết nối trong hệ sinh thái hạ tầng AI, và
   độ hiển thị cho cách tiếp cận thực thi-đã-kiểm-chứng đối với code do agent
   sinh.

## Giai đoạn và traction (nói thẳng)

Pmd ở giai đoạn đầu và do founder trực tiếp dẫn dắt. Phiên bản 1.0.13 đã phát
hành với website công khai (pmdlang.com), repo GitHub công khai
(PMD-Lang/pmd), tài liệu 12 ngôn ngữ và gói Linux cho x86_64 và AArch64. Dự
án **chưa** có khách hàng trả phí, doanh thu, hỗ trợ GPU hay số liệu áp dụng
đáng kể, và hồ sơ này không khẳng định điều đó. Hồ sơ dựa trên công nghệ và
roadmap nêu trên.

## Đề nghị

Được nhận vào NVIDIA Inception để nhận hướng dẫn kỹ thuật, tài nguyên GPU
cho phát triển/CI và hỗ trợ hệ sinh thái, nhằm xây dựng GPU backend cho Pmd
và kiểm chứng workload agent đã kiểm chứng trên phần cứng NVIDIA.

## Liên kết

- Website: https://pmdlang.com
- GitHub: https://github.com/PMD-Lang/pmd
- Bản phát hành (v1.0.13): https://github.com/PMD-Lang/pmd/releases/tag/v1.0.13
- Liên hệ: Pham Van Thuong <thuong@pmdlang.com>
