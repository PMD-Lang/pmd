<p align="center">
  <img src="assets/pmd-banner-dark.png" alt="Pmd Language" width="100%">
</p>

# Pmd (`.pd`) — Ngôn ngữ lập trình nhị phân 128 bit cho AI agent

**Pmd là ngôn ngữ lập trình nhị phân được thiết kế để AI agent viết, kiểm
chứng và chạy.** Chương trình là đồ thị các frame lệnh cố định 16 byte.
Verifier tĩnh kiểm tra cấu trúc, giới hạn, kiểu dữ liệu, giới hạn gọi hàm và
quyền capability trước khi chương trình chạy; assembler ký hiệu (`.pds`)
giúp chương trình dễ đọc đối với cả con người lẫn AI agent.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE-MIT)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](https://github.com/PMD-Lang/pmd/releases)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Pmd trong một cái nhìn

| | |
| --- | --- |
| **Định dạng** | `.pd` v1.2 — frame lệnh cố định 16 byte (128 bit) |
| **Opcode** | 112, được trình biên dịch native phủ đầy đủ |
| **Kiểm chứng** | Verifier tĩnh một lượt: thứ tự SSA, giới hạn, lane kiểu, chữ ký hàm, giới hạn đệ quy, capability |
| **Thực thi** | Interpreter và trình biên dịch AOT native cho Linux x86_64 và AArch64 |
| **Mã vector** | Sinh mã SIMD (SSE2 trên x86_64, NEON trên AArch64) |
| **Web** | Máy chủ HTTP/1.1 Pmd Web, handler viết bằng chính Pmd |
| **Cloud** | Runtime tùy chỉnh cho AWS Lambda (`pmd new --lambda`) |
| **Công cụ** | Trình quản lý gói, máy chủ MCP, máy chủ LSP, trình định dạng, debugger theo frame |
| **Phụ thuộc** | Không dùng crate ngoài; biên dịch chỉ cần Cargo |
| **Giấy phép** | MIT |

## Vì sao chọn Pmd?

AI agent sinh mã với tốc độ máy, nhưng các ngôn ngữ chúng viết được thiết kế
cho việc gõ phím của con người: văn bản tự do, hiệu ứng ngầm, và lỗi chỉ lộ
ra khi chạy. Pmd đi theo hướng ngược lại.

- **Frame cố định, không mơ hồ khi phân tích.** Mọi lệnh đều đúng 16 byte.
  Chỉ có một cách mã hóa chuẩn duy nhất, nên agent và công cụ luôn thống
  nhất về nội dung chương trình.
- **Kiểm chứng trước khi chạy.** Giới hạn, kiểu dữ liệu, độ sâu gọi hàm và
  quyền capability được chứng minh tĩnh. Chương trình qua được kiểm chứng
  không thể đọc ngoài giới hạn, gọi vượt ngân sách, hay chạm vào tài nguyên
  chưa được cấp quyền.
- **Capability rõ ràng.** Quyền truy cập file, mạng, FFI và console được
  khai báo trong chương trình và được verifier thực thi — chương trình do
  agent viết tự mang theo bản kê khai quyền của chính nó.
- **Đọc được khi cần.** Dạng ký hiệu `.pds` lắp ráp thành `.pd` và dịch
  ngược lại được, nên con người kiểm tra được chính xác những gì agent tạo ra.
- **Tốc độ native.** Trình biên dịch AOT tạo file thực thi Linux tĩnh cho
  x86_64 và AArch64, với mã vector SIMD ở những phần chương trình có dạng
  vector.

## Tính năng

- **112 opcode** trong một định dạng frame cố định: số học, điều khiển
  luồng, hàm và đệ quy có giới hạn, closure, biến toàn cục và hằng số
  module, kiểu result với lan truyền lỗi, chuỗi, mảng và JSON.
- **Trình biên dịch AOT native** phủ đủ 112 opcode trên cả hai kiến trúc,
  sinh mã vector SIMD, tạo file thực thi tĩnh tự chứa.
- **Truy cập có kiểm soát bằng capability**: console, file, thời gian,
  số ngẫu nhiên, mạng TCP và FFI theo chuẩn C-ABI, mỗi quyền đều phải được
  cấp rõ ràng.
- **Pmd Web**: máy chủ HTTP/1.1 với keep-alive, body dạng chunked, header
  handler tùy chỉnh, gzip, file tĩnh và API JSON.
- **AWS Lambda**: tạo sẵn dự án runtime tùy chỉnh và công cụ chạy thử
  Runtime API tại máy local.
- **Trình quản lý gói** với dependency theo đường dẫn, registry và git,
  phiên bản đã phát hành là bất biến, kèm lockfile checksum.
- **Công cụ cho agent**: máy chủ MCP với tools, resources và prompts; máy
  chủ LSP với chẩn đoán, định dạng, gợi ý, hover và nhảy tới định nghĩa;
  trình định dạng mã nguồn; debugger theo frame kèm trace.
- **Hiệu năng đo được** (native so với interpreter, tốt nhất trong năm lần
  chạy, tính cả khởi động): đệ quy 29,0 lần, chuỗi 10,7 lần, vector 3,2
  lần, JSON 2,8 lần.

## Cài đặt

Pmd 1.0.1 có tại
[GitHub Releases](https://github.com/PMD-Lang/pmd/releases) kèm `SHA256SUMS`
để kiểm chứng.

### Ubuntu / Debian (gói `.deb`)

```sh
sudo dpkg -i pmd_1.0.1_amd64.deb
pmd --version
```

### Tarball Linux

```sh
tar -xzf pmd-1.0.1-linux-x86_64.tar.gz   # hoặc pmd-1.0.1-linux-aarch64.tar.gz
cd pmd-1.0.1-linux-x86_64
./install.sh                            # mặc định cài vào ~/.local
pmd --version
```

### Từ mã nguồn (Cargo)

```sh
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
./target/release/pmd --version
```

## Chạy thử

```sh
pmd new myapp
pmd run examples/functions.pds
pmd check examples/hello.pds
pmd build examples/functions.pds --target x86_64 -o functions
./functions
```

Chương trình đầu tiên (`examples/hello.pds`) tính tổng bình phương các giá
trị arena lớn hơn 100 và in kết quả — cùng một chương trình chạy giống hệt
nhau dưới interpreter và dưới dạng file thực thi native trên cả hai kiến
trúc.

### Chạy thử web (Pmd Web)

```sh
pmd new --web myweb
pmd serve myweb              # http://127.0.0.1:8080/
```

## Pmd Web: máy chủ và framework

`pmd new --web` tạo dự án mà handler xử lý yêu cầu được viết bằng chính
Pmd, bên cạnh thư mục trang tĩnh. Máy chủ nói HTTP/1.1 với kết nối
keep-alive, body yêu cầu và phản hồi dạng chunked, header handler tùy chỉnh
và nén gzip. Route khớp chính xác hoặc theo tiền tố; file tĩnh được phục vụ
với kiểu nội dung đúng; tấn công duyệt thư mục, file ẩn và thoát qua symlink
đều bị chặn. Endpoint kiểm tra sức khỏe và số liệu có sẵn. Để dùng TLS, đặt
một reverse proxy phía trước — mẫu cấu hình cho Nginx, Caddy và LiteSpeed
có trong `examples/tls-proxy/`.

## Giao diện dòng lệnh

| Lệnh | Mục đích |
| --- | --- |
| `pmd new <dir>` | Tạo dự án (biến thể `--web` và `--lambda`) |
| `pmd check <file>` | Kiểm chứng chương trình `.pds` hoặc `.pd` |
| `pmd run <file>` | Kiểm chứng và chạy |
| `pmd build <file> --target pd\|x86_64\|aarch64` | Biên dịch bytecode hoặc file thực thi native |
| `pmd serve [dir]` / `pmd dev [dir]` | Chạy máy chủ HTTP Pmd Web |
| `pmd install [--locked]` | Giải quyết dependency, ghi `pmd.lock` |
| `pmd publish --registry <dir>` | Phát hành phiên bản gói bất biến |
| `pmd fmt [--check]` | Định dạng mã nguồn `.pds` |
| `pmd debug <file>` / `pmd trace <file>` | Debugger và trace theo frame |
| `pmd mcp` / `pmd lsp` | Máy chủ MCP và LSP qua stdio |
| `pmd inspect <file>` / `pmd decompile <file.pd>` | Xem thông tin và liệt kê chương trình |
| `pmd --version` | In phiên bản toolchain |

## Kiến trúc

### Định dạng nhị phân

File `.pd` gồm phần đầu, bể hằng số, mô tả arena và dãy frame 16 byte. Mỗi
frame nêu opcode, toán hạng và lane kết quả. Định dạng v1.2 là bản hiện tại;
file v1.0 và v1.1 vẫn đọc và chạy được. Bố cục đầy đủ được đặc tả trong
[SPEC.md](SPEC.md).

### Verifier

Kiểm chứng là một lượt duyệt tiến duy nhất. Nó chứng minh thứ tự SSA, giới
hạn toán hạng, tính nhất quán của lane kiểu, chữ ký hàm, giới hạn độ sâu và
ngân sách gọi hàm, cấu trúc vòng lặp, và mọi hiệu ứng đều được một
capability đã khai báo bao phủ. Chương trình không qua kiểm chứng sẽ không
bao giờ được thực thi.

### Thực thi và backend AOT

Interpreter là ngữ nghĩa tham chiếu. Trình biên dịch AOT dịch cùng các frame
đã kiểm chứng thành file thực thi Linux tĩnh cho x86_64 và AArch64, phủ đủ
112 opcode, gồm chuỗi, JSON, truy cập file và mạng, và handler web. Thao tác
vector được biên dịch thành lệnh SSE2 hoặc NEON.

### Thư viện chuẩn

Chương trình dùng các thao tác tích hợp cho chuỗi, mảng, JSON, file, thời
gian, số ngẫu nhiên và mạng, cùng các dự án mẫu trong `examples/` — máy chủ
web, Lambda, gói, registry, FFI và nhiều mẫu khác.

### Máy chủ MCP

`pmd mcp` mở toolchain cho AI agent qua Model Context Protocol: các tool để
kiểm chứng, chạy, xem thông tin và định dạng chương trình, cùng resources và
prompts mô tả ngôn ngữ. `pmd lsp` phục vụ trình soạn thảo với chẩn đoán,
định dạng, gợi ý, hover và nhảy tới định nghĩa.

## Tài liệu và ngôn ngữ

Đặc tả đầy đủ là [SPEC.md](SPEC.md) (tiếng Anh). Bản tóm tắt có đủ mười hai
ngôn ngữ trong `docs/i18n/`:
[English](docs/i18n/en.md) · [Tiếng Việt](docs/i18n/vi.md) ·
[中文](docs/i18n/zh.md) · [日本語](docs/i18n/ja.md) ·
[한국어](docs/i18n/ko.md) · [Русский](docs/i18n/ru.md) ·
[Deutsch](docs/i18n/de.md) · [Français](docs/i18n/fr.md) ·
[Español](docs/i18n/es.md) · [Português](docs/i18n/pt.md) ·
[Italiano](docs/i18n/it.md) · [Nederlands](docs/i18n/nl.md).
Trang web của dự án là [pmdlang.com](https://pmdlang.com).

## Pmd Cloud

`pmd new --lambda` tạo dự án runtime tùy chỉnh cho AWS Lambda: một bootstrap
nói chuyện với Lambda Runtime API và một handler viết bằng Pmd nhận sự kiện
dạng JSON. Cùng các binary native chạy trên Graviton (AArch64) và x86_64, và
Pmd Web phục vụ trực tiếp sau reverse proxy cho triển khai container và máy
ảo. Xem [pmdlang.com/cloud](https://pmdlang.com/cloud/).

## Trạng thái dự án và lộ trình

Pmd 1.0.1 là bản phát hành ổn định hiện tại: ngôn ngữ, verifier, trình biên
dịch native, máy chủ web, trình quản lý gói và công cụ phát triển đã hoàn
chỉnh và được kiểm thử (127 test, CI chạy mỗi lần push). Các giới hạn đã
biết được ghi trung thực trong [SPEC.md](SPEC.md).

Lộ trình:

- Chữ ký closure và result tổng quát
- Điều phối AVX2 và bộ cấp phát AOT có giải phóng bộ nhớ
- Registry gói dạng dịch vụ hosted và khoảng phiên bản
- TLS tích hợp, HTTP/2 và WebSocket
- LSP đổi tên, tìm tham chiếu và đồng bộ tăng dần

## Đóng góp

Mọi issue và pull request đều được chào đón. Vui lòng chạy
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` và
`cargo test` trước khi gửi; CI chạy cùng các kiểm tra này trên Ubuntu, kèm
kiểm tra biên dịch AArch64.

## Giấy phép và liên hệ

MIT. Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com>.
Xem [LICENSE-MIT](LICENSE-MIT) và [NOTICE](NOTICE).
Trang web: [pmdlang.com](https://pmdlang.com).
