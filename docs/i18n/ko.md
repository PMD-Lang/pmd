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
- AWS Lambda 커스텀 런타임

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**벤치마크와 AI 지원:** 네이티브와 인터프리터의 실측 비교(5회 중 최고, 시작 시간 포함; 전체 방법과 한계는 `benchmarks/RESULTS.md`, 재현은 `python3 benchmarks/bench.py`): fib(27) **22.4x**, 문자열 **10.7x**, JSON **2.1x**, 벡터 **1.8x**, 파일 I/O에서는 네이티브가 **패배**(**0.4x**); Pmd Web은 `/api/hello`에서 **2,948 req/s**를 기록했고 검증기는 100k 프레임 프로그램을 **246 ms**에 검사했습니다. MCP 서버는 이제 **16개 도구**(`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`)와 구조화된 진단(안정적인 오류 코드, 프레임/줄 위치, 수정 힌트)을 제공하며, AI 에이전트용 `llms.txt`, `llms-full.txt`, `AGENTS.md`, 실행 가능한 `examples/agent/`도 함께 제공합니다.

**Pmd 1.0.3 — 에이전트 분석 도구:** `pmd repair`는 깨진 프로그램을 구조화된 진단과 기계 판독 가능한 패치로 바꾸고, 안전한 수정(누락된 capability, 모호하지 않은 opcode/capability 오타)을 검증 통과까지 반복 적용합니다. `pmd audit`는 선언된 capability와 실제 사용, 모든 부작용 지점을 보고하고 CI용 allow/deny 정책 판정을 반환합니다. `pmd diff`는 정규화된 SHA-256 지문(주석과 SSA 이름 변경은 보이지 않음)으로 두 프로그램을 비교해 opcode/capability/시그니처 변경과 동작 위험 표시를 제공합니다. `pmd budget`은 실행 프레임 수(상수 루프 접기), 호출 깊이/횟수, arena 메모리를 예산과 비교합니다. 네 가지 모두 MCP 도구(총 12개)이기도 하며 `--json`과 CI 종료 코드를 지원하고, 분석 대상을 실행하지 않습니다.

**Pmd 1.0.4 — 증명 인증서와 결정적 재생:** `pmd certify`는 검증을 통과한 프로그램에 JSON 증명 인증서(`pmd-proof-certificate/1`)를 발급합니다. 의미 지문, 선언된 capability와 실제 사용, 부작용 지점, 호출 제한, 예산 요약을 담고 SHA-256 다이제스트로 봉인합니다. `pmd verify-cert`는 프로그램을 독립적으로 다시 검증하고 모든 필드를 재계산하므로(유효하지 않으면 종료 코드 1) 인증서가 다른 프로그램, 더 넓은 capability, 더 높은 제한을 정당화할 수 없습니다. 암호학적 서명은 아닙니다. 해당 capability로 실제로 검증을 통과하는 프로그램은 누구나 인증할 수 있습니다. `pmd record`는 인터프리터에서 프로그램을 실행하며 모든 capability 부작용(시계, 난수, 파일, FFI, 출력)을 순서대로 해시 체인으로 기록합니다. `pmd replay`는 기록된 출력을 다시 공급해 재실행하며 시계나 난수를 읽지 않고, 파일을 건드리지 않고, FFI를 호출하지 않으며, 어떤 차이든 있으면 종료 코드 1로 끝납니다. 기록에는 부작용이 반환한 데이터가 들어 있으므로 민감하게 취급하세요. 네 가지 모두 MCP 도구이기도 합니다(`certify`, `verify_cert`, `record`, `replay`; 총 16개).

## 상태

버전 1.0.4(9단계). 전체 사양은 SPEC.md(영어)이며, 이 페이지는 요약입니다.

## 알려진 제한

내장 TLS 없음(리버스 프록시 사용), HTTP/2/WebSocket 없음, 클로저 시그니처는 fn(i64) -> i64 고정, 패키지 버전은 정확히 고정, 레지스트리는 디렉터리(호스팅 서비스 없음).

전체 문서: 저장소 루트의 SPEC.md와 README.md.

참고: 이 페이지는 기계 번역 요약이며 원어민 검토를 거치지 않았습니다.
