[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — AI 에이전트를 위한 128비트 바이너리 프로그래밍 언어

**Pmd는 AI 에이전트가 작성하고, 검증하고, 실행하도록 설계된 바이너리 프로그래밍 언어입니다.** 프로그램은 고정 16바이트 명령 프레임의 그래프입니다. 정적 검증기가 실행 전에 구조, 경계, 타입, 호출 제한, 권한 부여를 검사하며, 기호 어셈블리 형식(`.pds`) 덕분에 사람과 에이전트 모두 읽기 쉽습니다.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 주요 기능

- 112개 오퍼코드, 통일된 고정 프레임 형식(`.pd`, 바이너리 형식 버전 1.2), 실행 전 검증
- Linux x86_64와 AArch64를 완전히 지원하는 네이티브 AOT 컴파일러, SIMD 벡터 코드 생성
- Pmd Web: 핸들러를 Pmd 자체로 작성하는 HTTP/1.1 서버
- AWS Lambda 커스텀 런타임, 패키지 매니저, MCP·LSP 서버, 포매터, 프레임 단위 디버거
- 외부 크레이트 없음. 빌드에는 Cargo만 필요

**벤치마크와 AI 지원(1.0.5):** 같은 워크로드를 11개 언어로 측정(Pmd 인터프리터/네이티브, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; 시작 포함 best of 5, 시작 행은 best of 20, 출력 일치 교차 확인; 전체 방법·표·한계는 `benchmarks/RESULTS.md`, `python3 benchmarks/bench.py`로 재현). 공유 VM은 노이즈가 크다: ~20% 미만 차이는 동률로 보고, vector/strings 수치는 공유 메모리 대역폭/CPU 경합으로 실행마다 흔들린다. Pmd 네이티브는 시작(0.2 ms)과 배열 스캔(1.0 ms)에서 가장 빠르다; 파일 쓰기+읽기(30.2 ms)는 Zig(28.7)에 근소하게 뒤지고 Rust/C/C++/Go보다 빠르다; fib(4.9 ms)는 C/C++/Zig/Rust/Go에 지고 Bun/Java/Node/Deno/Python을 이긴다; 문자열(20.9 ms)은 Java/Node/Deno/Python을 이기고(Rust 22.5는 동률) Go/C/Zig/C++/Bun에 진다; JSON(202.7 ms)은 Go/Zig/Java/Node/Python을 이기고 Bun/Deno와 수작업 Rust/C/C++ 파서에 진다(동일 조건 아님 — RESULTS.md 참조); vector(90.7 ms)와 arrays(11.7 ms)는 아직 네이티브 그룹에 뒤진다. 단일 keep-alive 연결 HTTP: Pmd `/api/hello` 9564 req/s 대 Go `net/http` 10531(근소; `/health` 10201 대 11064, `/` 7991 대 11139). 검증기는 100k 프레임 프로그램을 133.7 ms에 검사했다. MCP 서버는 구조화 진단(안정적인 오류 코드, 프레임/줄 위치, 수정 힌트)과 함께 **16개 도구** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`)를 제공하고, AI 에이전트용 `llms.txt`, `llms-full.txt`, `AGENTS.md`, 실행 가능한 `examples/agent/` 프로그램도 갖춘다.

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

**Pmd 1.0.3 — 에이전트 분석 도구:** `pmd repair`는 깨진 프로그램을 구조화된 진단과 기계 판독 가능한 패치로 바꾸고, 안전한 수정(누락된 capability, 모호하지 않은 opcode/capability 오타)을 검증 통과까지 반복 적용합니다. `pmd audit`는 선언된 capability와 실제 사용, 모든 부작용 지점을 보고하고 CI용 allow/deny 정책 판정을 반환합니다. `pmd diff`는 정규화된 SHA-256 지문(주석과 SSA 이름 변경은 보이지 않음)으로 두 프로그램을 비교해 opcode/capability/시그니처 변경과 동작 위험 표시를 제공합니다. `pmd budget`은 실행 프레임 수(상수 루프 접기), 호출 깊이/횟수, arena 메모리를 예산과 비교합니다. 네 가지 모두 MCP 도구(총 12개)이기도 하며 `--json`과 CI 종료 코드를 지원하고, 분석 대상을 실행하지 않습니다.

**Pmd 1.0.4 — 증명 인증서와 결정적 재생:** `pmd certify`는 검증을 통과한 프로그램에 JSON 증명 인증서(`pmd-proof-certificate/1`)를 발급합니다. 의미 지문, 선언된 capability와 실제 사용, 부작용 지점, 호출 제한, 예산 요약을 담고 SHA-256 다이제스트로 봉인합니다. `pmd verify-cert`는 프로그램을 독립적으로 다시 검증하고 모든 필드를 재계산하므로(유효하지 않으면 종료 코드 1) 인증서가 다른 프로그램, 더 넓은 capability, 더 높은 제한을 정당화할 수 없습니다. 암호학적 서명은 아닙니다. 해당 capability로 실제로 검증을 통과하는 프로그램은 누구나 인증할 수 있습니다. `pmd record`는 인터프리터에서 프로그램을 실행하며 모든 capability 부작용(시계, 난수, 파일, FFI, 출력)을 순서대로 해시 체인으로 기록합니다. `pmd replay`는 기록된 출력을 다시 공급해 재실행하며 시계나 난수를 읽지 않고, 파일을 건드리지 않고, FFI를 호출하지 않으며, 어떤 차이든 있으면 종료 코드 1로 끝납니다. 기록에는 부작용이 반환한 데이터가 들어 있으므로 민감하게 취급하세요. 네 가지 모두 MCP 도구이기도 합니다(`certify`, `verify_cert`, `record`, `replay`; 총 16개).

**Pmd 1.0.5 — 벤치마크 확장과 성능 수정:** 스위트는 Go `net/http`와의 HTTP 비교를 포함해 11개 언어로 확장됐고, 측정된 최적화 두 라운드를 포함한다. 라운드 1: 네이티브 파일 I/O는 `fstat` 크기만큼 정확히 읽고 경로 버퍼는 스택에 둔다(이전: 64 KiB 예약 후 배가, 작은 읽기마다 힙 ~192 KiB 증가), 44B 쓰기+읽기 x2000 네이티브 81.1 ms(1.0.2, 인터프리터보다 느림) → 30.2 ms; 인터프리터의 `array_len`/`array_i64_get`/`array_f64_get`는 읽기마다 배열 전체를 복제하지 않고 슬롯을 빌려, x100k 배열 스캔 인터프리터 2508.5 → 17.2 ms(~146x); AOT는 증명된 피연산자의 유효성 검사를 생략(x86_64 + AArch64). 라운드 2: 인수 목록은 호출마다 힙이 아닌 스택에 할당 — 유효성 검사 생략과 함께 fib(27) 네이티브 20.4 ms(1.0.2) → 4.9 ms; HTTP 핸들러는 연결 스레드에서 직접 호출되며 256 MB 스택 스레드 생성도 요청별 재검증도 없다 — `/api/hello` ~2.9x인 9564 req/s, `/` ~2.3x인 7991 req/s로 Go의 10531/11139에 가깝다; 배열 copy-on-write는 `rep movsb` 사용; 벡터 루프는 SSE2 4쌍으로 언롤(8 f64/반복) — 마지막 둘은 공유 VM 노이즈에 묻혀 이득을 주장하지 않는다. vector/JSON/arrays가 네이티브 그룹에 뒤지는 이유: vector는 AVX2가 아닌 SSE2 2-wide에 융합 없는 4개 패스; JSON은 노드마다 할당; 배열은 set마다 copy-on-write. `.pd` 바이너리 형식 버전 1.2, 112개 오퍼코드, 16개 MCP 도구는 변하지 않는다.

## 설치

[GitHub Releases](https://github.com/PMD-Lang/pmd/releases)에서 Pmd 1.0.5을 내려받으세요. Linux x86_64·AArch64 tarball과 Debian 패키지가 있으며 `SHA256SUMS`로 검증할 수 있습니다.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

현재 안정 버전은 1.0.5입니다. 전체 사양은 [SPEC.md](SPEC.md)(영어)를 참고하세요. 이 페이지는 요약입니다.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
