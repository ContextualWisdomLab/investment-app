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
5. [x] axum 웹 골격 + sqlx 연동 + 세션 미들웨어 + 조회 화면 골격 (개요·보유 종목 서버 렌더링)
6. [ ] 백업·복원 검증, 동기화 실패 알림
7. [~] 자동매매 제안 제약 검사 + 국면 판정 (제안 생성·측정 계층은 다음)
- 테스트 코드는 Rust로만 작성한다. Python 등 다른 언어로 테스트를 짜는 것 금지 (2026-12-25).

---

## 개발 완료 후 반영

- **1월 4일 관리종목 15곳 해제 대상 규정 변경**: 현재 구현된 스크리닝/제안 로직에 반영 예정. 코드 변경은 이번 단위에 포함하지 않음.
