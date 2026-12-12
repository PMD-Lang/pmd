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

## 상태

버전 1.0.1(9단계). 전체 사양은 SPEC.md(영어)이며, 이 페이지는 요약입니다.

## 알려진 제한

내장 TLS 없음(리버스 프록시 사용), HTTP/2/WebSocket 없음, 클로저 시그니처는 fn(i64) -> i64 고정, 패키지 버전은 정확히 고정, 레지스트리는 디렉터리(호스팅 서비스 없음).

전체 문서: 저장소 루트의 SPEC.md와 README.md.

참고: 이 페이지는 기계 번역 요약이며 원어민 검토를 거치지 않았습니다.
