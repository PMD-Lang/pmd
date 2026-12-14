# Pmd — 한국어 (summary)

Pmd는 AI 에이전트를 위한 고정 프레임 바이너리 프로그래밍 언어로, 처음부터 설계하고 구현했습니다. 프로그램은 16바이트 명령 프레임의 그래프이며, 정적 검증기가 실행 전에 SSA 순서, 경계, 타입 레인, 함수 시그니처, 호출 제한, 권한 부여를 검사합니다.

## 설치

릴리스 tarball, .deb 패키지, 또는 Cargo 소스 빌드(외부 크레이트 없음)로 설치할 수 있습니다.

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## 기능

- 112개 옵코드, 검증기, 어셈블러(.pds), 인터프리터, 디컴파일러
- Linux x86_64 및 AArch64용 AOT 네이티브 컴파일러(112개 옵코드 전체, SIMD 벡터 코드 생성)
- Pmd Web: 핸들러를 Pmd 자체로 작성하는 HTTP/1.1 서버(keep-alive, chunked, gzip)
- 패키지 관리자: 경로/레지스트리 디렉터리/git 의존성과 체크섬 잠금 파일
- MCP 서버(tools/resources/prompts), LSP(완성/호버/정의), 프레임 디버거
- **AI 에이전트 확장** — Claude Code 플러그인 + 자체 호스팅 마켓플레이스(`claude plugin marketplace add PMD-Lang/pmd`), Codex 플러그인/스킬, Cursor 규칙, VS Code 확장(`.vsix`, LSP 클라이언트와 MCP 제공자 포함), Gemini CLI 확장, Cline 규칙, 휴대용 스킬 `skills/pmd/`. MCP 설정은 항상 `command: "pmd"` + `args: ["mcp"]`이며, 도구에는 읽기 전용 분석과 실행을 구분하는 annotations가 있습니다. 가이드: `docs/AGENT_EXTENSIONS.md`.
- AWS Lambda 커스텀 런타임

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**벤치마크와 AI 지원:** 같은 워크로드를 11개 언어로 측정(Pmd 인터프리터/네이티브, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; 시작 포함 best of 5, 시작 행은 best of 20, 출력 일치 교차 확인; 전체 방법·표·한계는 `benchmarks/RESULTS.md`, `python3 benchmarks/bench.py`로 재현). 이번 측정은 기록과 다른, 더 바쁜 공유 호스트(AMD EPYC 9D64)에서 수행되어 절대 수치를 릴리스 간 직접 비교할 수 없다; `benchmarks/RESULTS.md`에는 같은 세션의 최적화 전후 측정도 기록되어 있다. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — 에이전트 분석 도구:** `pmd repair`는 깨진 프로그램을 구조화된 진단과 기계 판독 가능한 패치로 바꾸고, 안전한 수정(누락된 capability, 모호하지 않은 opcode/capability 오타)을 검증 통과까지 반복 적용합니다. `pmd audit`는 선언된 capability와 실제 사용, 모든 부작용 지점을 보고하고 CI용 allow/deny 정책 판정을 반환합니다. `pmd diff`는 정규화된 SHA-256 지문(주석과 SSA 이름 변경은 보이지 않음)으로 두 프로그램을 비교해 opcode/capability/시그니처 변경과 동작 위험 표시를 제공합니다. `pmd budget`은 실행 프레임 수(상수 루프 접기), 호출 깊이/횟수, arena 메모리를 예산과 비교합니다. 네 가지 모두 MCP 도구(총 12개)이기도 하며 `--json`과 CI 종료 코드를 지원하고, 분석 대상을 실행하지 않습니다.

**Pmd 1.0.4 — 증명 인증서와 결정적 재생:** `pmd certify`는 검증을 통과한 프로그램에 JSON 증명 인증서(`pmd-proof-certificate/1`)를 발급합니다. 의미 지문, 선언된 capability와 실제 사용, 부작용 지점, 호출 제한, 예산 요약을 담고 SHA-256 다이제스트로 봉인합니다. `pmd verify-cert`는 프로그램을 독립적으로 다시 검증하고 모든 필드를 재계산하므로(유효하지 않으면 종료 코드 1) 인증서가 다른 프로그램, 더 넓은 capability, 더 높은 제한을 정당화할 수 없습니다. 암호학적 서명은 아닙니다. 해당 capability로 실제로 검증을 통과하는 프로그램은 누구나 인증할 수 있습니다. `pmd record`는 인터프리터에서 프로그램을 실행하며 모든 capability 부작용(시계, 난수, 파일, FFI, 출력)을 순서대로 해시 체인으로 기록합니다. `pmd replay`는 기록된 출력을 다시 공급해 재실행하며 시계나 난수를 읽지 않고, 파일을 건드리지 않고, FFI를 호출하지 않으며, 어떤 차이든 있으면 종료 코드 1로 끝납니다. 기록에는 부작용이 반환한 데이터가 들어 있으므로 민감하게 취급하세요. 네 가지 모두 MCP 도구이기도 합니다(`certify`, `verify_cert`, `record`, `replay`; 총 16개).

**Pmd 1.0.5 — 벤치마크 확장과 성능 수정:** 스위트는 Go `net/http`와의 HTTP 비교를 포함해 11개 언어로 확장됐고, 측정된 최적화 두 라운드를 포함한다. 라운드 1: 네이티브 파일 I/O는 `fstat` 크기만큼 정확히 읽고 경로 버퍼는 스택에 둔다(이전: 64 KiB 예약 후 배가, 작은 읽기마다 힙 ~192 KiB 증가), 44B 쓰기+읽기 x2000 네이티브 81.1 ms(1.0.2, 인터프리터보다 느림) → 30.2 ms; 인터프리터의 `array_len`/`array_i64_get`/`array_f64_get`는 읽기마다 배열 전체를 복제하지 않고 슬롯을 빌려, x100k 배열 스캔 인터프리터 2508.5 → 17.2 ms(~146x); AOT는 증명된 피연산자의 유효성 검사를 생략(x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — vector, JSON, 작은 배열 성능:** AVX2 런타임 디스패치(CPUID/OSXSAVE/XCR0, SSE2 폴백)와 binop/binop/cmp/select_zero/reduce_sum 체인 융합(단일 루프, 중간 벡터 없음; AArch64는 NEON)으로 같은 세션에서 vector 네이티브가 220.5 → 7.8 ms가 되었고 11개 언어 표에서 가장 빠른 7.5 ms를 기록했다. JSON은 네이티브 런타임에서 제로카피 문자열 슬라이스, 청크 stringify, 정수 빠른 경로, O(1) 저장 깊이를 얻었고 인터프리터에서는 Arc 공유 값과 죽은 소스 이동을 얻었다(JSON 인터프리터 같은 세션 575.8 → ~290 ms). 소스가 죽었음이 증명되면 배열을 제자리에서 set하고, 작은 비탈출 배열은 128바이트 스택 scratch를 쓴다(arrays 네이티브 같은 세션 12.2 → 7.1 ms). 단독 AVX2 cmp/select_zero는 아직 따로 발행되지 않는다. `.pd` 바이너리 형식 버전 1.2, 112 opcode, 16 MCP 도구는 변하지 않는다.

**Pmd 1.0.7 — Windows/macOS 백엔드, SQLite, WebSocket, TLS:** `pmd build --target windows-x86_64`는 PE32+ 콘솔 실행 파일(kernel32 임포트: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess)을, `--target macos-arm64`는 Mach-O arm64 실행 파일(libSystem `_mmap`/`_write`/`_exit`, ad-hoc 코드 서명)을 만듭니다. 둘 다 1.0.7에서는 59개 인라인 코어 opcode 부분집합만 지원하며, 호스트 연산 opcode(문자열, JSON, 파일 I/O, FFI, SQLite, `print_str`/`print_f`)는 이름과 함께 거부됩니다. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — 네이티브 성능:** x86_64 코드젠이 스텝 예산을 카운트다운하고, 이전 프레임 결과를 rax에 캐시하고, const_i64를 즉시값으로 접고, 작은 scratch 배열을 SSE로 채우며, const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len을 인라인합니다(오류 경로는 임베디드 런타임 유지). 같은 세션 best-of-9(시작 포함): fib(27) 5.14→3.57 ms, strings x200k 10.41→6.32 ms, JSON x200k 130.03→74.24 ms, 작은 배열 x200k 7.34→1.75 ms(공유 VM, 노이즈 있음). 바이너리 형식 1.2, 116 opcode, 16 MCP 도구 그대로입니다.

## 상태

버전 1.0.28(9단계). 전체 사양은 SPEC.md(영어)이며, 이 페이지는 요약입니다.

## 알려진 제한

내장 TLS 없음(리버스 프록시 사용), HTTP/2/WebSocket 없음, 클로저 시그니처는 fn(i64) -> i64 고정, 패키지 버전은 정확히 고정, 레지스트리는 디렉터리(호스팅 서비스 없음).

전체 문서: 저장소 루트의 SPEC.md와 README.md.

참고: 이 페이지는 기계 번역 요약이며 원어민 검토를 거치지 않았습니다.

## 포지셔닝

Pmd는 AI 네이티브 보안 실행 런타임을 지향합니다. 사람이 요구사항과 한계를 정하고, 에이전트가 프로그램을 만들며, 검증기가 실행 전에 확인하고, 케이퍼빌리티가 부작용을 제한합니다. WebAssembly/eBPF/LLVM IR/PCC와의 정직한 비교와 검증기 한계는 `docs/POSITIONING.md`를 보세요. 에이전트와 공정 벤치마크 하니스는 `benchmarks/agent_harness.py`와 `benchmarks/fair_vector.py`에 있으며, 시뮬레이션 에이전트 결과는 파이프라인 확인일 뿐 모델 증거가 아닙니다.

## 프루프 팩

`docs/PROOF_PACK.md`에 재현 가능한 엔드투엔드 검사를 기록했습니다: 클린 소스 빌드, Pmd가 제공하는 웹사이트, Pmd + SQLite API(`examples/proof_pack/`), 실제 HTTP 부하 테스트(`benchmarks/proof_pack.py`, 2000 요청, 동시성 16, 2026-12-12 공유 VM에서 오류 0).

## Windows 수정, `.well-known`, 성능

Windows PE 라이터는 이제 `write_all` 헬퍼의 `[rsp+disp]` 로컬에 SIB 바이트를 내보내고(없으면 변위가 잘못된 SIB로 디코딩됨), 코어 부분집합 팩토리얼 테스트는 점프 전에 `%one`을 정의하고 모든 호스트에서 인터프리터 출력을 단언하며, 인터프리터는 Windows에서 `LoadLibraryA`로 SQLite를 로드한다(`winsqlite3.dll`, 그다음 `sqlite3.dll`; 라이브러리가 없으면 여전히 이름 있는 오류 `libsqlite3 not found`). `pmd serve`는 첫 경로 세그먼트가 정확히 `.well-known`인 경우 제공하며(예: `/.well-known/mcp.json`), 다른 모든 점 세그먼트는 403으로 남는다. 인터프리터는 호출마다 세그먼트 이름/콜스택 항목이나 슬롯 버퍼를 할당하지 않고, dead-source 캐시를 세그먼트별로 인덱싱하며, 문자열/JSON/벡터 피연산자를 복제하지 않고 peek한다. x86_64 네이티브 코드는 모든 사용이 즉시값으로 접히는 `const_i64`의 실체화를 건너뛰고 `arg`/`arg_push`/`call`을 거쳐 인수 목록 포인터를 rax에 캐시한다. 바이너리 형식 1.2, 116 opcode, 16 MCP 도구는 그대로다. Windows 네이티브 실행은 여전히 windows-2025 CI 작업의 확인이 필요하다.

## 기술 리뷰 수정

Repair는 기본적으로 capability를 추가하지 않습니다. `--allow-capability-escalation` 또는 `--allow a,b`로 승인하고(`--deny`가 항상 우선), 모든 capability 결정은 감사 기록에 남습니다. Repair 패치는 타입을 인식하며 반환 전에 다시 어셈블해 검증합니다(i64+str의 `add_i`가 더 이상 `add_f`를 제안하지 않음). 정의되지 않은 변수는 후보가 유일하고 검증된 경우에만 자동 수정됩니다. Verifier는 정적으로 증명 가능한 배열 범위 초과 인덱스(상수 인덱스+알려진 길이, 음수 인덱스, 빈 배열)를 거부합니다. 동적 인덱스는 런타임 검사를 유지합니다. Proof certificate는 범위/TCB를 포함하며 오래된 버전, 수정된 바이트, 변경된 capability, 알 수 없는 필드, 일치하지 않는 프로그램을 거부합니다. SQLite 로더 실패는 시도한 모든 후보, OS 로더 오류, 누락된 `sqlite3_*` 심볼을 표시합니다(`PMD_SQLITE_LIBRARY`로 라이브러리 고정 가능). 시드 기반 차분/퍼즈 테스트가 인터프리터, oracle, 네이티브를 비교합니다. 정직한 한계(구문의 장황함, 대형 프로그램, 증명되지 않은 토큰 절약, 네이티브 HTTP, repair의 의도 이해)는 `docs/LIMITATIONS.md`에 문서화되어 있으며 토큰 절약 수치는 주장하지 않습니다. 바이너리 형식 1.2, 116 opcode, 16 MCP 도구는 변경 없습니다.

## 차등 테스트, 경계 증거, 텔레메트리

차등 테스트 엔진(`pmd difftest`, 시드 기반 10,000개 프로그램을 oracle + 네이티브 부분집합과 비교), 증명 인증서의 정적 경계 증거(상수 + 구간 분석), 옵트인 명령어 단위 텔레메트리(`pmd telemetry`); MCP 18개 도구로 확장.

## 버전 관리 메모리 소유권

메인 코드의 소유 `vec<f64>` 버퍼에 대한 버전 관리 메모리 소유권: `own NAME vec_f64 COUNT gen KIND [PARAM]`로 버퍼를 선언하고, `%s = own_snapshot NAME`으로 불변 스냅샷과 세대 토큰을 얻으며, `%n = own_mutate %token %vec`로 현재 토큰을 소비해 새 벡터를 설치하고 다음 세대를 반환합니다. 검증기는 버퍼별 현재 토큰을 추적해 오래된 토큰, 별칭 충돌, 이중 변경, 변경 후 스냅샷, 카운트 루프 내 변경, 조건부 변경 후 추가 변경, 함수 내 소유권을 거부합니다. 이전 스냅샷은 일반 벡터로 계속 읽을 수 있습니다. 런타임 세대 검사는 절대 비활성화되지 않습니다. 새 opcode 없음(116개 유지), 바이너리 형식 1.2 불변(소유 버퍼는 arena descriptor kind=1을 사용하며 구 검증기는 fail-closed로 거부하고, `load_arena` 프레임에 flags 바이트 추가). `pmd ownership <file> [--json]`와 MCP 도구 `ownership`이 증거를 보고하며 MCP는 20개 도구가 됩니다.

## 확장된 SIMD 연산자 융합

네이티브 x86_64 융합 벡터 체인은 이제 선택적 cmp/select_zero 필터를 갖춘 최대 세 개의 연결된 f64 binop를 reduce_sum 또는 저장되는 벡터로 끝나는 형태까지, 여기에 bare filter-reduce와 binop 하나짜리 map-reduce까지 지원합니다. 독립적인 vec cmp/select/select_zero는 AVX2를 생성하고, SSE2/스칼라 폴백은 불변이며, width cap은 여전히 SSE2를 강제하고, fusion=off는 체인 융합을 비활성화하며 결과는 동일합니다. 새 opcode는 없고(116), 바이너리 형식 1.2는 불변이며, MCP는 여전히 20개 도구이고 테스트는 246개입니다. AArch64 NEON 생성과 인터프리터는 불변이며, packed reduce_sum은 이전처럼 재결합합니다.

## 선형 스캔 레지스터 할당

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
