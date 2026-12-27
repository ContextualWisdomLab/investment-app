# investment_app

개인용 투자 앱. Rust 단일 바이너리 (`web` / `worker` 서브커맨드), 전용 PostgreSQL.
명세: `~/workspace/your_files/personal-investment-app-plan.md`,
화면 `investment-app-screen-spec.md`, 스키마 `investment-app-schema.md`,
어댑터 `investment-app-adapters.md`.

규약:
- 모든 컬럼·키·필드 snake_case, 직렬화 rename 금지
- 금액은 Decimal/numeric (f64 금지), 시각은 timestamptz UTC
- 주문 경로는 단계 승격 전까지 비활성화 (fail-closed)
- API 키는 s1 파일(권한 600)에만, 채팅·저장소 금지

개발 순서 (pstack: 검증 가능한 단위):
1. [x] 골격 + 도메인 타입 + 어댑터 trait + 테스트
2. [x] 마이그레이션 0001
3. [x] 설정 로딩 + 헬스체크 엔드포인트
4. [x] mock 어댑터 동기화 파이프라인 + 잔고 대조 + 멱등 dedupe (실어댑터는 API 키 발급 후)
5. [ ] 조회 화면 (개요·보유·손익·거래내역·배당)
6. [ ] 백업·복원 검증, 동기화 실패 알림
7. [~] 자동매매 제안 제약 검사 + 국면 판정 (제안 생성·측정 계층은 다음)
- 테스트 코드는 Rust로만 작성한다. Python 등 다른 언어로 테스트를 짜는 것 금지 (2026-12-25).

## Issue #1: 웹 조회·회원 기능

- 실행: `INVEST_DATABASE_URL`을 배포 환경에서 주고 `cargo run -- web`으로
  시작합니다. SQLx는 기존 0001/0002를 자동 적용하고 실패하면 HTTP 포트를
  열지 않습니다. `/healthz`는 연결도 확인하며 장애 시 503을 반환합니다.
- 빈 DB는 신뢰된 로컬 콘솔에서 `cargo run -- bootstrap-admin <email> <display_name>`
  으로 최초 관리자만 생성할 수 있습니다. 비밀번호는 가려진 프롬프트로 받습니다.
  초대 발급은 `cargo run -- invite <admin_email> <invitee_email>` (관리자 인증 필수).
  발급 토큰은 당사자에게 안전한 경로로 한 번 전달하고 기록하지 않습니다.
- 웹 로그인·초대 수락·로그아웃은 같은 출처 POST만 허용합니다. 프록시는
  HTTPS와 원래 Host 헤더를 유지해야 합니다. 세션 쿠키는 Secure, HttpOnly,
  SameSite=Strict, Path=/이며 데이터베이스에는 토큰 해시만 남깁니다.
- 개요 `/`와 보유 `/holdings`는 실제 계좌의 최신 동기화 스냅샷을 본인 세션
  ID로 조회합니다. 관리자도 다른 회원이나 미귀속 레코드를 조회하지 못합니다.
  수동 금융 입력·주문 라우트는 제공하지 않습니다.
- 테스트: 실제 데이터가 없는 일회용 PostgreSQL 17 이상에 테스트 DB 생성·삭제
  권한이 있는 테스트용 접속 URL을 `DATABASE_URL`로 설정한 뒤
  `cargo test --locked`를 실행합니다. 운영 URL을 사용하지 마세요. SQLx 테스트는
  독립 DB에서 마이그레이션을 실행하므로 미설정 또는 장애는 테스트 실패입니다.

인증 자원 보호: 공개 로그인·초대 POST는 한 웹 프로세스에서 120회/60초를
공유하며, 초과 시 429와 Retry-After를 반환합니다. 동시에 실행되는 Argon2
작업은 두 개로 제한하고 초과 작업은 대기열에 추가하지 않습니다. 이 예산은
서비스 자원 상한이지 개별 이용자 보호용 rate limit은 아닙니다. 프록시 뒤에서
임의 X-Forwarded-For를 신뢰하지 않으며 실제 운영에서는 신뢰할 수 있는
ingress 쪽의 IP/사용자별 요청 제한·접근 정책을 별도로 구성해야 합니다.
