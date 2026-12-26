# Issue #1: web, PostgreSQL and session implementation

Goal: the invited user may log in and read only their own latest account snapshots, with zero order or manual transaction routes.

1. Replace the std listener by axum: preserve `GET /healthz` JSON, reject other methods/paths; exercise router with Rust request tests.
2. Apply embedded existing migrations on PostgreSQL before binding the server. Use typed SQLx rows and one user-scoped read repository. Database errors fail closed. Verify a fresh database, migration idempotence, typed decimal and UTC values.
3. Store only token hashes; random 32-byte session tokens, strict/secure/HTTP-only cookie, expiry and revocation in SQL. Accept invitation atomically with user creation and a session; concurrent acceptance must allow one winner. POST requests require same-origin header; no arbitrary owner parameter. Test unauthorized, expired, duplicate cookie, CSRF, and logout paths.
4. Render escaped SSR overview/holdings using only authenticated user ID, latest snapshot for each account and explicit empty/pending states. No cross-currency aggregation or personal data for an administrator except their own. Test foreign and unowned accounts, historical snapshot exclusion, malicious HTML, and no order path.

All stored keys/fields snake_case, no serde renames, Decimal/numeric, UTC timestamptz. Rust tests only. No secrets or manual financial data entry. Existing migrations remain unchanged because deployed SQLx checksums are immutable.

Review focus: identity from cookie only (even admin); legacy nullable owner must not be displayed; duplicated token or concurrent invitation fails; expired or revoked session denied; DB unavailable or invalid role fails closed; dynamic HTML escaped; orders remain unreachable. Evidence: `cargo fmt --check`, `cargo test --locked` using disposable PostgreSQL, and `cargo clippy --all-targets` if installed.
