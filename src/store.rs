//! sqlx 기반 저장소. 쿼리는 런타임 문자열로 작성해 DB 없는 환경에서도
//! 컴파일·테스트가 통과한다. 실제 DB 접근 테스트는 [ignore] 태그로
//! 분리하고, INVEST_DATABASE_URL이 설정된 CI에서만 실행한다.
//! 모든 컬럼·키는 snake_case, 금액은 numeric(Decimal), 시각은 timestamptz(UTC).

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

use crate::auth::{hash_password, hash_token, invitation_valid, new_token, Role, User};
use crate::domain::Holding;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("데이터베이스 오류: {0}")]
    Database(#[from] sqlx::Error),
    #[error("초대가 만료됐거나 이미 사용됨")]
    InvitationInvalid,
    #[error("인증 실패")]
    InvalidCredentials,
    #[error("찾을 수 없음")]
    NotFound,
}

#[derive(Debug, Clone)]
pub struct Store {
    pub pool: PgPool,
}

/// 마이그레이션 파일명에서 버전(선행 숫자)만 추출한다.
fn version_of(name: &str) -> i64 {
    name.split('_')
        .next()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Session {
    pub user_id: i64,
    pub token_hash: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Invitation {
    pub id: i64,
    pub email: String,
    pub token_hash: String,
    pub invited_by: i64,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub accepted_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AccountOverview {
    pub account_mask: String,
    pub broker: String,
    pub currency: String,
    pub total_value: rust_decimal::Decimal,
    pub cash: rust_decimal::Decimal,
    pub taken_at: chrono::DateTime<chrono::Utc>,
    pub holdings: Vec<Holding>,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self, StoreError> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    /// 마이그레이션 적용. 컴파일타임 매크로 대신 include_str! + raw_sql로
    /// 실행해 DB 없는 환경에서도 컴파일이 통과한다. 이미 적용된 문장은
    /// IF NOT EXISTS 계열이 아니므로, 스키마가 있으면 오류 대신 건너뛴다.
    pub async fn migrate(&self) -> Result<(), StoreError> {
        const MIGRATIONS: &[(&str, &str)] = &[
            ("0001_init.sql", include_str!("../migrations/0001_init.sql")),
            ("0002_users.sql", include_str!("../migrations/0002_users.sql")),
        ];
        let applied: Vec<i64> = sqlx::query_scalar(
            "select version from _sqlx_migrations order by version",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();
        for (name, sql) in MIGRATIONS {
            let version = version_of(name);
            if applied.iter().any(|v| v == &version) {
                continue;
            }
            sqlx::raw_sql(sql).execute(&self.pool).await?;
            sqlx::query(
                "insert into _sqlx_migrations (version, description, installed_on, success, checksum, execution_time)
                 values ($1, $2, now(), true, '', 0)",
            )
            .bind(version)
            .bind(name)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    // ── users ──────────────────────────────────────────────

    pub async fn create_user(
        &self,
        email: &str,
        display_name: &str,
        password: &str,
        role: Role,
    ) -> Result<User, StoreError> {
        let password_hash = hash_password(password).map_err(|_| StoreError::InvalidCredentials)?;
        let role_str = match role {
            Role::Admin => "admin",
            Role::Member => "member",
        };
        let row = sqlx::query_as::<_, (i64, String, String, String)>(
            "insert into users (email, display_name, password_hash, role)
             values ($1, $2, $3, $4)
             returning id, email, display_name, role",
        )
        .bind(email)
        .bind(display_name)
        .bind(&password_hash)
        .bind(role_str)
        .fetch_one(&self.pool)
        .await?;
        Ok(User {
            id: row.0,
            email: row.1,
            display_name: row.2,
            role: match row.3.as_str() {
                "admin" => Role::Admin,
                _ => Role::Member,
            },
        })
    }

    pub async fn find_user_by_id(&self, id: i64) -> Result<Option<User>, StoreError> {
        let row = sqlx::query_as::<_, (i64, String, String, String)>(
            "select id, email, display_name, role from users where id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| User {
            id: r.0,
            email: r.1,
            display_name: r.2,
            role: match r.3.as_str() {
                "admin" => Role::Admin,
                _ => Role::Member,
            },
        }))
    }

    pub async fn find_user_by_email(&self, email: &str) -> Result<Option<User>, StoreError> {
        let row = sqlx::query_as::<_, (i64, String, String, String)>(
            "select id, email, display_name, role from users where email = $1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| User {
            id: r.0,
            email: r.1,
            display_name: r.2,
            role: match r.3.as_str() {
                "admin" => Role::Admin,
                _ => Role::Member,
            },
        }))
    }

    pub async fn verify_login(&self, email: &str, password: &str) -> Result<User, StoreError> {
        let row = sqlx::query_as::<_, (i64, String, String, String, String)>(
            "select id, email, display_name, role, password_hash from users where email = $1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::InvalidCredentials)?;
        let user = User {
            id: row.0,
            email: row.1,
            display_name: row.2,
            role: match row.3.as_str() {
                "admin" => Role::Admin,
                _ => Role::Member,
            },
        };
        if !crate::auth::verify_password(password, &row.4) {
            return Err(StoreError::InvalidCredentials);
        }
        Ok(user)
    }

    // ── sessions ───────────────────────────────────────────

    /// 새 세션 발급: 원문 토큰은 반환값으로만 쿠키에 넣고, DB에는 해시만 저장.
    pub async fn create_session(
        &self,
        user_id: i64,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<(String, Session), StoreError> {
        let token = new_token();
        let token_hash = hash_token(&token);
        let expires_at = crate::auth::session_expiry(now);
        sqlx::query(
            "insert into sessions (user_id, token_hash, expires_at) values ($1, $2, $3)",
        )
        .bind(user_id)
        .bind(&token_hash)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;
        Ok((
            token,
            Session { user_id, token_hash, expires_at },
        ))
    }

    /// 쿠키의 원문 토큰을 해시해 세션을 조회. 만료 세션은 무시한다.
    pub async fn find_session(
        &self,
        token: &str,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Option<Session>, StoreError> {
        let token_hash = hash_token(token);
        let row = sqlx::query_as::<_, (i64, String, chrono::DateTime<chrono::Utc>)>(
            "select user_id, token_hash, expires_at from sessions
             where token_hash = $1 and expires_at > $2",
        )
        .bind(&token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Session {
            user_id: r.0,
            token_hash: r.1,
            expires_at: r.2,
        }))
    }

    pub async fn delete_session(&self, token: &str) -> Result<(), StoreError> {
        let token_hash = hash_token(token);
        sqlx::query("delete from sessions where token_hash = $1")
            .bind(&token_hash)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ── invitations ────────────────────────────────────────

    pub async fn create_invitation(
        &self,
        email: &str,
        invited_by: i64,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<(String, Invitation), StoreError> {
        let token = new_token();
        let token_hash = hash_token(&token);
        let expires_at = crate::auth::invitation_expiry(now);
        let row = sqlx::query_as::<_, (i64, String, chrono::DateTime<chrono::Utc>)>(
            "insert into invitations (email, token_hash, invited_by, expires_at)
             values ($1, $2, $3, $4) returning id, email, expires_at",
        )
        .bind(email)
        .bind(&token_hash)
        .bind(invited_by)
        .bind(expires_at)
        .fetch_one(&self.pool)
        .await?;
        Ok((
            token,
            Invitation {
                id: row.0,
                email: row.1,
                token_hash,
                invited_by,
                expires_at: row.2,
                accepted_at: None,
            },
        ))
    }

    /// 초대 토큰(원문)을 해시해 검증하고, 회원을 만들어 초대를 소진한다.
    pub async fn accept_invitation(
        &self,
        token: &str,
        display_name: &str,
        password: &str,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<User, StoreError> {
        let token_hash = hash_token(token);
        let row = sqlx::query_as::<_, (i64, String, i64, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>)>(
            "select id, email, invited_by, expires_at, accepted_at from invitations
             where token_hash = $1",
        )
        .bind(&token_hash)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::InvitationInvalid)?;
        if !invitation_valid(row.3, row.4, now) {
            return Err(StoreError::InvitationInvalid);
        }
        let user = self
            .create_user(&row.1, display_name, password, Role::Member)
            .await?;
        sqlx::query("update invitations set accepted_at = $1 where id = $2")
            .bind(now)
            .bind(row.0)
            .execute(&self.pool)
            .await?;
        Ok(user)
    }

    // ── 계좌 조회 (본인 데이터만) ──────────────────────────

    /// user_id가 소유한 계좌의 최신 잔고 + 보유 종목.
    /// can_access 규칙(owner_user_id == requester.id)을 SQL 조건으로 강제한다.
    pub async fn account_overview(
        &self,
        user_id: i64,
    ) -> Result<Vec<AccountOverview>, StoreError> {
        let balances = sqlx::query_as::<_, (i64, String, String, String, rust_decimal::Decimal, rust_decimal::Decimal, chrono::DateTime<chrono::Utc>)>(
            "select ba.id, ba.account_mask, ba.broker, ba.currency,
                    bs.total_value, bs.cash, bs.taken_at
             from broker_accounts ba
             join lateral (
                 select total_value, cash, taken_at
                 from balance_snapshots
                 where account_id = ba.id
                 order by taken_at desc limit 1
             ) bs on true
             where ba.user_id = $1
             order by ba.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::new();
        for (account_id, account_mask, broker, currency, total_value, cash, taken_at) in balances {
            let holdings = sqlx::query_as::<_, (String, rust_decimal::Decimal, Option<rust_decimal::Decimal>, Option<rust_decimal::Decimal>, String)>(
                "select hs.symbol, hs.quantity, hs.avg_price, hs.market_price, hs.currency
                 from holdings_snapshots hs
                 join balance_snapshots bs on bs.id = hs.snapshot_id
                 join broker_accounts ba on ba.id = bs.account_id
                 where ba.id = $1 and ba.user_id = $2
                   and bs.taken_at = (
                       select taken_at from balance_snapshots
                       where account_id = $1 order by taken_at desc limit 1
                   )
                 order by hs.symbol",
            )
            .bind(account_id)
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?;
            out.push(AccountOverview {
                account_mask,
                broker,
                currency,
                total_value,
                cash,
                taken_at,
                holdings: holdings
                    .into_iter()
                    .map(|(symbol, quantity, avg_price, market_price, h_currency)| Holding {
                        symbol,
                        quantity,
                        avg_price,
                        market_price,
                        currency: h_currency,
                    })
                    .collect(),
            });
        }
        Ok(out)
    }
}
