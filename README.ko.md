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
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 주요 기능

- 112개 오퍼코드, 통일된 고정 프레임 형식(`.pd`, 바이너리 형식 버전 1.2), 실행 전 검증
- Linux x86_64와 AArch64를 완전히 지원하는 네이티브 AOT 컴파일러, SIMD 벡터 코드 생성
- Pmd Web: 핸들러를 Pmd 자체로 작성하는 HTTP/1.1 서버
- AWS Lambda 커스텀 런타임, 패키지 매니저, MCP·LSP 서버, 포매터, 프레임 단위 디버거
- **AI 에이전트 확장** — Claude Code 플러그인 + 자체 호스팅 마켓플레이스(`claude plugin marketplace add PMD-Lang/pmd`), Codex 플러그인/스킬, Cursor 규칙, VS Code 확장(`.vsix`, LSP 클라이언트와 MCP 제공자 포함), Gemini CLI 확장, Cline 규칙, 휴대용 스킬 `skills/pmd/`. MCP 설정은 항상 `command: "pmd"` + `args: ["mcp"]`이며, 도구에는 읽기 전용 분석과 실행을 구분하는 annotations가 있습니다. 가이드: `docs/AGENT_EXTENSIONS.md`.
- 외부 크레이트 없음. 빌드에는 Cargo만 필요
- **확장된 SIMD 연산자 융합** — 네이티브 x86_64 융합 벡터 체인은 이제 선택적 cmp/select_zero 필터를 갖춘 최대 세 개의 연결된 f64 binop를 reduce_sum 또는 저장되는 벡터로 끝나는 형태까지, 여기에 bare filter-reduce와 binop 하나짜리 map-reduce까지 지원합니다; 독립적인 vec cmp/select/select_zero는 AVX2를 생성합니다(SSE2/스칼라 폴백 불변, width cap은 여전히 SSE2를 강제하고, fusion=off는 체인 융합을 비활성화하며 결과는 동일합니다). 새 opcode 없음(116), 바이너리 형식 1.2 불변, MCP는 여전히 20개 도구, 246개 테스트. AArch64 NEON 생성과 인터프리터는 불변이며, packed reduce_sum은 이전처럼 재결합합니다.
- **선형 스캔 레지스터 할당** — 네이티브 x86_64 AOT는 SSA 라이브 구간 선형 스캔으로 스칼라 i64/bool/f64를 r8..r11에 할당합니다. 프레임 슬롯이 스필 홈, 구간은 호출/병합/루프 경계에서 종료, `PMD_REGALLOC=off`는 순수 프레임 슬롯 방출 복원. AArch64와 인터프리터 변경 없음. 새 opcode 없음 (116), 바이너리 형식 1.2 변경 없음, MCP 20개 도구, 251개 테스트.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **형식 건전성 검증** — 21개 i64/bool 코어 오프코드 조각은 독립 검사기가 프로그램에서 다시 도출하는 타입 도출 증명 객체를 가집니다. 위조·수정·재봉인·다른 프로그램의 증명은 거부됩니다. 정리 `core-soundness/1`: 참조 의미론 평가는 절대 막히지 않으며, 정상 종료하거나 정의된 오류(오버플로, 0으로 나누기, 호출 깊이, 호출 예산)로 `(call_budget + 1) * frames` 단계 안에 끝납니다. 정의성/지배성이 필요하며, 나머지 95개 오프코드, 네이티브 AOT 코드 생성, 호스트 메모리 안전성은 명시적으로 제외됩니다(`docs/FORMAL.md`). `pmd formal`, MCP `formal` 도구, 인증서의 `formalEvidence`를 통해 제공됩니다. 새 오프코드 없음(116), 바이너리 형식 1.2 불변, MCP 22개 도구로 확장, 273개 테스트.
- **컬럼형 실행** — 호스트 측 타입 컬럼 엔진이 행 형태 데이터(JSON 객체 배열, `sqlite_query` 형태, 또는 프로그램의 arena/owned 버퍼)를 유효성 비트맵과 블록별 zone-map 메타데이터를 갖춘 f64/i64/bool/사전 인코딩 문자열 컬럼으로 변환합니다. 비교 필터 하나와 `count`/`sum`/`min`/`max`/`avg` 집계 하나를 1024행 배치로 블록 건너뛰기와 함께 실행하며, `pmd columnar`와 MCP `columnar` 도구로 사용합니다. null은 필터와 절대 일치하지 않고 집계에서 건너뛰며, 합계는 행 스캔과 비트 단위로 동일하고 `PMD_COLUMNAR=off`가 그 행 폴백입니다. 변환에는 실제 시간이 듭니다: 100만 행에서는 새 데이터에 대한 단일 쿼리가 행 스캔에 지고(첫 쿼리 비율 약 0.19x), 약 5회 반복 쿼리 후 손익분기점에 도달합니다. 새 opcode 없음(116), 바이너리 형식 1.2 불변, MCP 21개 도구로 확장, 265개 테스트.
- **ZoneMap 블록 건너뛰기** — 인터프리터가 arena/owned `vec<f64>` 버퍼의 블록별 min/max 메타데이터를 캐시하고(소유권 generation 기준), cmp+select_zero+reduce_sum 또는 cmp+reduce_count 패턴과 일치할 수 없는 블록을 건너뜁니다. 결과는 비트 단위로 동일하고 `PMD_ZONEMAP=off`로 끌 수 있으며 `pmd zonemap`이 메타데이터를 보고합니다. musl 정적 빌드 옆에 glibc 동적 Linux 빌드 추가(musl은 dlopen 불가라 인터프리터 SQLite/FFI/TLS에는 glibc/.deb 필요), 네이티브 컴파일러 빈 main 패닉 수정. 새 opcode 없음(116), 바이너리 형식 1.2 불변, MCP 20개 도구, 258개 테스트.

**벤치마크와 AI 지원:** 같은 워크로드를 11개 언어로 측정(Pmd 인터프리터/네이티브, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; 시작 포함 best of 5, 시작 행은 best of 20, 출력 일치 교차 확인; 전체 방법·표·한계는 `benchmarks/RESULTS.md`, `python3 benchmarks/bench.py`로 재현). 이번 측정은 기록과 다른, 더 바쁜 공유 호스트(AMD EPYC 9D64)에서 수행되어 절대 수치를 릴리스 간 직접 비교할 수 없다; `benchmarks/RESULTS.md`에는 같은 세션의 최적화 전후 측정도 기록되어 있다. ~20% 미만 차이는 동률로 본다. Pmd 네이티브는 vector(7.5 ms), 시작(0.6 ms), 배열 스캔(1.3 ms)에서 가장 빠르고 파일 쓰기+읽기는 Zig와 동률(93.6 대 94.0 ms)이다; fib(8.0 ms)는 C/C++/Zig/Rust/Go에 지고 Bun/Java/Node/Deno/Python을 이긴다; 문자열(18.8 ms)은 Go/C/Zig/Bun에 지고 Rust/C++/Java/Node/Deno/Python을 이긴다; JSON(201.5 ms)은 Go/Zig/Java/Node/Deno/Python을 이기고 Bun과 수작업 Rust/C/C++ 파서에 진다(동일 조건 아님 — RESULTS.md 참조); arrays(7.1 ms)는 Rust/Go/C/Zig에 진다. 단일 keep-alive 연결 HTTP: Pmd `/api/hello` 4964 req/s 대 Go `net/http` 4893(`/health` 5790 대 4996, `/` 3713 대 4649). 검증기는 100k 프레임 프로그램을 171.4 ms에 검사했다. MCP 서버는 구조화 진단(안정적인 오류 코드, 프레임/줄 위치, 수정 힌트)과 함께 **20개 도구** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`)를 제공하고, AI 에이전트용 `llms.txt`, `llms-full.txt`, `AGENTS.md`, 실행 가능한 `examples/agent/` 프로그램도 갖춘다.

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

## 버전 기록

| 버전 | 주요 변경 사항 |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Linear-scan register allocation (native x86_64, r8..r11, PMD_REGALLOC=off fallback); MCP 20, 251. |
| 1.0.19 | 확장된 SIMD 연산자 융합: 네이티브 x86_64 융합 체인은 최대 세 개의 binop와 선택적 cmp/select_zero 필터를 갖추고 reduce_sum 또는 벡터 결과로 끝나며, bare filter-reduce, map-reduce, 독립 AVX2 cmp/select/select_zero 포함; 융합 꼬리의 -0.0 수정; 새 opcode 없음, 바이너리 형식 1.2 불변, MCP 20개 도구, 246개 테스트. |
| 1.0.18 | 소유 `vec<f64>` 버퍼의 버전 관리 메모리 소유권(`own`/`own_snapshot`/`own_mutate`, 세대 토큰을 정적으로 검증, 런타임 세대 검사는 항상 활성; 메인 코드 전용, 새 opcode 없음, 바이너리 형식 1.2 불변, `pmd ownership`); MCP 20개 도구로 확장. |
| 1.0.17 | 하드웨어 스케줄 힌트(`schedule` 지시문, `--schedule`, `PMD_SCHEDULE`; 조언 전용, 비트 단위 동일 결과, 바이너리 형식 1.2 불변)와 자동 하드웨어 튜닝(`pmd autotune`, 검증된 후보, CPU별 캐시); MCP 19개 도구로 확장. |
| 1.0.16 | 차등 테스트 엔진(`pmd difftest`, 시드 기반 10,000개 프로그램을 oracle + 네이티브 부분집합과 비교), 증명 인증서의 정적 경계 증거(상수 + 구간 분석), 옵트인 명령어 단위 텔레메트리(`pmd telemetry`); MCP 18개 도구로 확장. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Windows 수정(PE SIB 인코딩, winsqlite3.dll을 통한 SQLite), `.well-known` 정적 제공, 인터프리터/네이티브 성능. |
| 1.0.13 | 프루프 팩: 클린 소스 빌드, Pmd가 제공하는 웹사이트, Pmd + SQLite API, 기록된 HTTP 부하 테스트; macOS/Windows CI 수정. |
| 1.0.12 | 네이티브 성능: x86_64 코드젠과 문자열/JSON 연산 인라인. 같은 세션 측정에서 fib, 문자열, JSON, 작은 배열 모두 빨라짐. |
| 1.0.11 | AI 에이전트 벤치마크 하니스(작업 50개), 공정한 vector 벤치마크, 포지셔닝 문서. |
| 1.0.10 | 크로스플랫폼 수정: 테스트의 플랫폼별 FFI 라이브러리, 생성된 `.pds`의 Windows 경로 이스케이프, 문서 버전 라벨. |
| 1.0.9 | macOS HTTP 수정(블로킹 소켓), Windows FFI, Windows용 Lambda `bootstrap.cmd`. |
| 1.0.8 | CI 수정: ARM/macOS/Windows에서 clippy 클린(x86_64-Linux 테스트 헬퍼 cfg 게이트). |
| 1.0.7 | Windows/macOS 백엔드(59 opcode 코어), SQLite opcode(총 116개), WebSocket echo, TLS 종료. |
| | vector/JSON/작은 배열 성능: AVX2 디스패치와 루프 퓨전, JSON 문자열 제로카피, 배열 제자리 갱신. |
|  | 11개 언어 벤치마크와 Go 대비 HTTP 비교. 파일 I/O, 배열 스캔, fib 성능 수정. |
| 1.0.4 | 증명 인증서(`certify`/`verify-cert`)와 결정적 record/replay. MCP 16개 도구로 확장. |
| 1.0.3 | 에이전트 분석 도구: `repair`, `audit`, `diff`, `budget`(CLI + MCP). |

모든 릴리스의 자세한 내용은 [CHANGELOG.md](./CHANGELOG.md)를 참조하세요.

## 설치

[GitHub Releases](https://github.com/PMD-Lang/pmd/releases)에서 Pmd 1.0.28을 내려받으세요. Linux x86_64·AArch64 tarball과 Debian 패키지가 있으며 `SHA256SUMS`로 검증할 수 있습니다.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Windows/macOS: `pmd-1.0.28-windows-x86_64.zip`,
`pmd-1.0.28-macos-arm64.tar.gz`, `pmd-1.0.28-macos-x86_64.tar.gz`;
`brew install PMD-Lang/pmd/pmd` (macOS/Linux),
`scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd` +
`scoop install pmd` (Windows). Details: docs/DISTRIBUTION.md.


현재 안정 버전은 1.0.28입니다. 전체 사양은 [SPEC.md](SPEC.md)(영어)를 참고하세요. 이 페이지는 요약입니다.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
