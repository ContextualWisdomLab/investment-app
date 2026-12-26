//! PostgreSQL boundary. All financial reads are scoped to the session's user.

use crate::auth::{
    hash_password, hash_token, invitation_expiry, new_token, session_expiry, Role, User,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("invalid credentials or invitation")]
    InvalidCredentials,
    #[error("invalid role in database")]
    InvalidRole,
    #[error("password operation failed")]
    Password,
    #[error("authentication capacity exhausted")]
    AuthBusy,
}

// A public, synthetic verifier, not a credential. Its PHC parameters, salt
// length, and output length match the Argon2id defaults used by hash_password.
const DUMMY_PASSWORD_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const MAX_PASSWORD_WORK: usize = 2;

/// Shared by login and invitation acceptance for one running web application.
/// No blocking work is queued after saturation; cancellation cannot release a
/// permit until the blocking operation itself returns.
#[derive(Clone)]
pub struct PasswordWork {
    slots: Arc<Semaphore>,
}

impl Default for PasswordWork {
    fn default() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MAX_PASSWORD_WORK)),
        }
    }
}

impl PasswordWork {
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StoreError> {
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| StoreError::AuthBusy)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|_| StoreError::Password)
    }
}

type UserRow = (i64, String, String, String);

fn user((id, email, display_name, role): UserRow) -> Result<User, StoreError> {
    let role = match role.as_str() {
        "admin" => Role::admin,
        "member" => Role::member,
        _ => return Err(StoreError::InvalidRole),
    };
    Ok(User {
        id,
        email,
        display_name,
        role,
    })
}

pub async fn migrate(pool: &PgPool) -> Result<(), StoreError> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}

pub async fn connect(database_url: &str) -> Result<PgPool, StoreError> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query("set time zone 'UTC'")
                    .execute(connection)
                    .await?;
                Ok(())
            })
        })
        .connect(database_url)
        .await?;
    migrate(&pool).await?;
    Ok(pool)
}

pub async fn login(
    pool: &PgPool,
    work: &PasswordWork,
    email: String,
    password: String,
) -> Result<String, StoreError> {
    if email.is_empty() || email.len() > 254 || password.is_empty() || password.len() > 1024 {
        return Err(StoreError::InvalidCredentials);
    }

    let row: Option<(i64, String)> =
        sqlx::query_as("select id, password_hash from users where email = $1")
            .bind(email)
            .fetch_optional(pool)
            .await?;
    let (id, hash) = row.map_or_else(
        || (None, DUMMY_PASSWORD_HASH.to_owned()),
        |(id, hash)| (Some(id), hash),
    );
    let valid = work
        .run(move || crate::auth::verify_password(&password, &hash))
        .await?;
    // Even a successful dummy verification must never establish a session.
    let id = id.filter(|_| valid).ok_or(StoreError::InvalidCredentials)?;
    let token = new_token();
    sqlx::query("insert into sessions (user_id, token_hash, expires_at) values ($1, $2, $3)")
        .bind(id)
        .bind(hash_token(&token))
        .bind(session_expiry(Utc::now()))
        .execute(pool)
        .await?;
    Ok(token)
}

/// First administrator provisioning is deliberately a CLI-only operation.
/// The advisory lock serializes simultaneous bootstrap commands.
pub async fn bootstrap_admin(
    pool: &PgPool,
    email: &str,
    display_name: &str,
    password: String,
) -> Result<(), StoreError> {
    validate_new_user(email, display_name, &password)?;
    let hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|_| StoreError::Password)?
        .map_err(|_| StoreError::Password)?;
    let mut tx = pool.begin().await?;
    sqlx::query("select pg_advisory_xact_lock(71390001)")
        .execute(&mut *tx)
        .await?;
    let exists: bool = sqlx::query_scalar("select exists(select 1 from users)")
        .fetch_one(&mut *tx)
        .await?;
    if exists {
        return Err(StoreError::InvalidCredentials);
    }
    sqlx::query(
        "insert into users (email, display_name, password_hash, role) values ($1, $2, $3, 'admin')",
    )
    .bind(email)
    .bind(display_name)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Only a locally authenticated operator may issue invitations, and the
/// inviter must be an existing administrator. The raw token is returned once.
pub async fn issue_invitation(
    pool: &PgPool,
    admin_email: String,
    admin_password: String,
    email: &str,
) -> Result<String, StoreError> {
    if email.trim() != email
        || email.is_empty()
        || email.len() > 254
        || !email.contains('@')
        || admin_password.len() > 1024
    {
        return Err(StoreError::InvalidCredentials);
    }
    let admin: Option<(i64, String)> =
        sqlx::query_as("select id, password_hash from users where email = $1 and role = 'admin'")
            .bind(admin_email)
            .fetch_optional(pool)
            .await?;
    let Some((admin_id, hash)) = admin else {
        return Err(StoreError::InvalidCredentials);
    };
    let valid =
        tokio::task::spawn_blocking(move || crate::auth::verify_password(&admin_password, &hash))
            .await
            .map_err(|_| StoreError::Password)?;
    if !valid {
        return Err(StoreError::InvalidCredentials);
    }
    let token = new_token();
    let inserted = sqlx::query(
        "insert into invitations (email, token_hash, invited_by, expires_at)
         select $1, $2, id, $3 from users where id = $4 and role = 'admin'",
    )
    .bind(email)
    .bind(hash_token(&token))
    .bind(invitation_expiry(Utc::now()))
    .bind(admin_id)
    .execute(pool)
    .await?;
    if inserted.rows_affected() != 1 {
        return Err(StoreError::InvalidCredentials);
    }
    Ok(token)
}

fn validate_new_user(email: &str, display_name: &str, password: &str) -> Result<(), StoreError> {
    if email.trim() != email
        || email.len() > 254
        || !email.contains('@')
        || display_name.trim().is_empty()
        || display_name.len() > 200
        || password.len() < 12
        || password.len() > 1024
    {
        return Err(StoreError::InvalidCredentials);
    }
    Ok(())
}

pub fn valid_token(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Atomically claim an unused invitation and create a member + session.
/// A duplicate email or failed session insert rolls back the invitation claim.
pub async fn accept_invitation(
    pool: &PgPool,
    work: &PasswordWork,
    token: &str,
    display_name: &str,
    password: String,
) -> Result<String, StoreError> {
    if !valid_token(token)
        || display_name.trim().is_empty()
        || display_name.len() > 200
        || password.len() < 12
        || password.len() > 1024
    {
        return Err(StoreError::InvalidCredentials);
    }
    let token_hash = hash_token(token);
    // The inexpensive precheck avoids Argon2 for an unissued, used, or expired
    // invitation. It does not claim anything; the UPDATE below rechecks after
    // hashing and remains the sole atomic claim.
    let exists: bool = sqlx::query_scalar(
        "select exists(select 1 from invitations
         where token_hash = $1 and accepted_at is null and expires_at > clock_timestamp())",
    )
    .bind(&token_hash)
    .fetch_one(pool)
    .await?;
    if !exists {
        return Err(StoreError::InvalidCredentials);
    }
    let hash = work
        .run(move || hash_password(&password))
        .await?
        .map_err(|_| StoreError::Password)?;
    let mut tx = pool.begin().await?;
    let email: Option<String> = sqlx::query_scalar(
        "update invitations set accepted_at = clock_timestamp()
         where token_hash = $1 and accepted_at is null and expires_at > clock_timestamp()
         returning email",
    )
    .bind(token_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let email = email.ok_or(StoreError::InvalidCredentials)?;
    let id: i64 = match sqlx::query_scalar(
        "insert into users (email, display_name, password_hash, role)
         values ($1, $2, $3, 'member') returning id",
    )
    .bind(email)
    .bind(display_name)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await
    {
        Err(sqlx::Error::Database(err)) if err.is_unique_violation() => {
            return Err(StoreError::InvalidCredentials);
        }
        other => other?,
    };
    let session = new_token();
    sqlx::query("insert into sessions (user_id, token_hash, expires_at) values ($1, $2, $3)")
        .bind(id)
        .bind(hash_token(&session))
        .bind(session_expiry(Utc::now()))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(session)
}

pub async fn session_user(pool: &PgPool, token: &str) -> Result<Option<User>, StoreError> {
    if !valid_token(token) {
        return Ok(None);
    }
    let row: Option<UserRow> = sqlx::query_as(
        "update sessions s set last_seen_at = clock_timestamp()
         from users u
         where s.user_id = u.id and s.token_hash = $1 and s.expires_at > clock_timestamp()
         returning u.id, u.email, u.display_name, u.role",
    )
    .bind(hash_token(token))
    .fetch_optional(pool)
    .await?;
    row.map(user).transpose()
}

pub async fn revoke_session(pool: &PgPool, token: &str) -> Result<(), StoreError> {
    if valid_token(token) {
        sqlx::query("delete from sessions where token_hash = $1")
            .bind(hash_token(token))
            .execute(pool)
            .await?;
    }
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
pub struct AccountOverview {
    pub account_mask: String,
    pub broker: String,
    pub currency: String,
    pub total_value: Option<Decimal>,
    pub cash: Option<Decimal>,
    pub taken_at: Option<DateTime<Utc>>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct HoldingView {
    pub broker: String,
    pub account_mask: String,
    pub symbol: String,
    pub quantity: Decimal,
    pub avg_price: Option<Decimal>,
    pub market_price: Option<Decimal>,
    pub currency: String,
    pub taken_at: DateTime<Utc>,
}

pub async fn overview(pool: &PgPool, requester: &User) -> Result<Vec<AccountOverview>, StoreError> {
    Ok(sqlx::query_as(
        "select a.account_mask, a.broker, coalesce(s.currency, a.currency) as currency,
                s.total_value, s.cash, s.taken_at
         from broker_accounts a
         left join lateral (
             select total_value, cash, currency, taken_at
             from balance_snapshots where account_id = a.id
             order by taken_at desc, id desc limit 1
         ) s on true
         where a.user_id = $1
         order by a.broker, a.account_mask, a.id",
    )
    .bind(requester.id)
    .fetch_all(pool)
    .await?)
}

pub async fn holdings(pool: &PgPool, requester: &User) -> Result<Vec<HoldingView>, StoreError> {
    Ok(sqlx::query_as(
        "select a.broker, a.account_mask, h.symbol, h.quantity, h.avg_price,
                h.market_price, h.currency, s.taken_at
         from broker_accounts a
         join lateral (
             select id, taken_at from balance_snapshots where account_id = a.id
             order by taken_at desc, id desc limit 1
         ) s on true
         join holdings_snapshots h on h.snapshot_id = s.id
         where a.user_id = $1
         order by a.broker, a.account_mask, a.id, h.symbol",
    )
    .bind(requester.id)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod password_work_tests {
    use super::*;
    use argon2::{
        password_hash::{Error, PasswordHash, PasswordVerifier},
        Argon2,
    };

    #[test]
    fn synthetic_verifier_has_same_algorithm_parameters_and_lengths_as_real_hash() {
        let real = hash_password("synthetic test passphrase").unwrap();
        let real = PasswordHash::new(&real).unwrap();
        let dummy = PasswordHash::new(DUMMY_PASSWORD_HASH).unwrap();
        assert_eq!(dummy.algorithm, real.algorithm);
        assert_eq!(dummy.version, real.version);
        assert_eq!(dummy.params, real.params);
        assert_eq!(
            dummy.salt.unwrap().as_str().len(),
            real.salt.unwrap().as_str().len()
        );
        assert_eq!(dummy.hash.unwrap().len(), real.hash.unwrap().len());
        // Error::Password is the completed verification mismatch, not a
        // malformed PHC or an unsupported-parameter early return.
        assert_eq!(
            Argon2::default().verify_password(b"synthetic test passphrase", &dummy),
            Err(Error::Password)
        );
    }

    #[tokio::test]
    async fn cancelled_request_keeps_slot_until_blocking_work_finishes() {
        let gate = PasswordWork {
            slots: Arc::new(Semaphore::new(1)),
        };
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let request_gate = gate.clone();
        let request = tokio::spawn(async move {
            request_gate
                .run(move || {
                    entered_tx.send(()).unwrap();
                    // Timeout prevents a failed assertion from hanging the test.
                    release_rx
                        .recv_timeout(std::time::Duration::from_secs(5))
                        .unwrap();
                })
                .await
        });
        entered_rx.await.unwrap();
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled());
        assert!(matches!(gate.run(|| ()).await, Err(StoreError::AuthBusy)));
        release_tx.send(()).unwrap();
        let permit = tokio::time::timeout(std::time::Duration::from_secs(5), gate.slots.acquire())
            .await
            .unwrap()
            .unwrap();
        drop(permit);
        assert_eq!(gate.run(|| 42).await.unwrap(), 42);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_valid_invites_reach_shared_hash_gate_and_missing_login_uses_it(pool: PgPool) {
        const PASSWORD: &str = "synthetic fixture passphrase";
        bootstrap_admin(&pool, "admin@example.test", "admin", PASSWORD.to_owned())
            .await
            .unwrap();
        let admin: i64 =
            sqlx::query_scalar("select id from users where email='admin@example.test'")
                .fetch_one(&pool)
                .await
                .unwrap();

        let missing = new_token();
        let expired = new_token();
        let used = new_token();
        let valid = new_token();
        for (token, email, interval, claimed) in [
            (&expired, "expired@example.test", "-1 second", false),
            (&used, "used@example.test", "1 day", true),
            (&valid, "valid@example.test", "1 day", false),
        ] {
            sqlx::query(
                "insert into invitations (email, token_hash, invited_by, expires_at, accepted_at)
                 values ($1, $2, $3, now() + $4::text::interval, case when $5 then now() end)",
            )
            .bind(email)
            .bind(hash_token(token))
            .bind(admin)
            .bind(interval)
            .bind(claimed)
            .execute(&pool)
            .await
            .unwrap();
        }
        let work = PasswordWork::default();
        assert_eq!(work.slots.available_permits(), 2);
        let first = work.slots.clone().try_acquire_owned().unwrap();
        let second = work.slots.clone().try_acquire_owned().unwrap();
        for email in ["admin@example.test", "absent@example.test"] {
            // Both known and unknown accounts must attempt the same bounded
            // work, even for incorrect passwords.
            assert!(matches!(
                login(&pool, &work, email.into(), "wrong".into()).await,
                Err(StoreError::AuthBusy)
            ));
        }
        for token in [&missing, &expired, &used] {
            // If the precheck moved after hashing, these would return Busy.
            assert!(matches!(
                accept_invitation(&pool, &work, token, "member", PASSWORD.into()).await,
                Err(StoreError::InvalidCredentials)
            ));
        }
        assert!(matches!(
            accept_invitation(&pool, &work, &valid, "member", PASSWORD.into()).await,
            Err(StoreError::AuthBusy)
        ));
        let pending: bool =
            sqlx::query_scalar("select accepted_at is null from invitations where token_hash=$1")
                .bind(hash_token(&valid))
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(pending);
        drop(first);
        drop(second);

        for email in ["admin@example.test", "absent@example.test"] {
            assert!(matches!(
                login(&pool, &work, email.into(), "wrong".into()).await,
                Err(StoreError::InvalidCredentials)
            ));
        }
        assert!(
            accept_invitation(&pool, &work, &valid, "member", PASSWORD.into())
                .await
                .is_ok()
        );
        assert!(matches!(
            accept_invitation(&pool, &work, &valid, "member", PASSWORD.into()).await,
            Err(StoreError::InvalidCredentials)
        ));
    }
}
