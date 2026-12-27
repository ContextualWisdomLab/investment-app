//! Server-rendered views; authenticated owner comes only from the session.

use crate::{auth, config, store};
use axum::{
    extract::{DefaultBodyLimit, Extension, Form, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode, Uri},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Router,
};
use serde::Deserialize;
use sqlx::PgPool;
use std::{
    fmt::Write,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const COOKIE: &str = "__Host-invest_session";
const SESSION_MAX_AGE: i64 = 30 * 24 * 60 * 60;

pub fn health_router(pool: Option<PgPool>) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .with_state(pool)
}

async fn health(State(pool): State<Option<PgPool>>) -> Response {
    if let Some(pool) = &pool {
        if sqlx::query_scalar::<_, i32>("select 1")
            .fetch_one(pool)
            .await
            .is_err()
        {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                [(header::CONTENT_TYPE, "application/json")],
                "{\"status\":\"unavailable\",\"database_configured\":true}",
            )
                .into_response();
        }
    }
    (
        [(header::CONTENT_TYPE, "application/json")],
        config::health_body(pool.is_some()),
    )
        .into_response()
}

pub fn router(pool: PgPool) -> Router {
    let private = Router::new()
        .route("/", get(overview))
        .route("/holdings", get(holdings))
        .route("/logout", post(logout))
        .route_layer(middleware::from_fn_with_state(pool.clone(), authenticate));
    let auth_routes = Router::new()
        .route("/login", get(login_page).post(login))
        .route("/invite", get(invite_page).post(accept_invite))
        .route_layer(middleware::from_fn_with_state(
            Arc::new(Mutex::new(AuthWindow::new(Instant::now()))),
            auth_request_boundary,
        ))
        .with_state(AuthState {
            pool: pool.clone(),
            work: store::PasswordWork::default(),
        });
    Router::new()
        .merge(private.with_state(pool.clone()))
        .merge(auth_routes)
        .merge(health_router(Some(pool)))
        .layer(DefaultBodyLimit::max(8192))
        .layer(middleware::from_fn(browser_boundary))
}

#[derive(Clone)]
struct AuthState {
    pool: PgPool,
    work: store::PasswordWork,
}

// An instance-wide resource budget, not a per-client rate limit. The web
// server may sit behind a shared reverse proxy; no forwarded IP is trusted.
// The 120/minute budget is independent of the two running Argon2 work slots.
const AUTH_POST_BUDGET: usize = 120;
const AUTH_WINDOW: Duration = Duration::from_secs(60);

struct AuthWindow {
    start: Instant,
    count: usize,
}

impl AuthWindow {
    fn new(now: Instant) -> Self {
        Self {
            start: now,
            count: 0,
        }
    }

    fn admit(&mut self, now: Instant) -> Result<(), u64> {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= AUTH_WINDOW {
            *self = Self::new(now);
        }
        if self.count >= AUTH_POST_BUDGET {
            // Round up and do not extend the window on rejected requests.
            let remaining = AUTH_WINDOW.saturating_sub(now.saturating_duration_since(self.start));
            return Err(remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0));
        }
        self.count += 1;
        Ok(())
    }
}

fn too_many_requests(retry_after: u64) -> Response {
    let mut response = StatusCode::TOO_MANY_REQUESTS.into_response();
    response.headers_mut().insert(
        header::RETRY_AFTER,
        HeaderValue::from_str(&retry_after.max(1).to_string()).expect("numeric header"),
    );
    response
}

async fn auth_request_boundary(
    State(window): State<Arc<Mutex<AuthWindow>>>,
    request: Request,
    next: Next,
) -> Response {
    if request.method() == axum::http::Method::POST {
        // Release the mutex before any downstream async operation.
        let admission = match window.lock() {
            Ok(mut window) => window.admit(Instant::now()),
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if let Err(retry_after) = admission {
            return too_many_requests(retry_after);
        }
    }
    next.run(request).await
}

/// Browser forms require a same-origin POST. The reverse proxy must preserve
/// Host; we do not trust arbitrary forwarded headers or cross-site origins.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if headers.get_all(header::HOST).iter().count() != 1
        || headers.get_all(header::ORIGIN).iter().count() != 1
    {
        return false;
    }
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Ok(uri) = origin.parse::<Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    let loopback = matches!(authority.host(), "localhost" | "127.0.0.1" | "[::1]");
    let secure =
        uri.scheme_str() == Some("https") || (loopback && uri.scheme_str() == Some("http"));
    secure
        && authority.as_str().eq_ignore_ascii_case(host)
        && uri.path_and_query().is_none_or(|p| p.as_str() == "/")
}

async fn browser_boundary(request: Request, next: Next) -> Response {
    let mut response =
        if request.method() == axum::http::Method::POST && !same_origin(request.headers()) {
            StatusCode::FORBIDDEN.into_response()
        } else {
            next.run(request).await
        };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    let mut token = None;
    for cookie_header in headers.get_all(header::COOKIE) {
        for cookie in cookie_header.to_str().ok()?.split(';') {
            let Some((name, value)) = cookie.trim().split_once('=') else {
                continue;
            };
            if name == COOKIE {
                if token.is_some() || !store::valid_token(value) {
                    return None;
                }
                token = Some(value.to_owned());
            }
        }
    }
    token
}

async fn authenticate(State(pool): State<PgPool>, mut request: Request, next: Next) -> Response {
    let Some(token) = cookie_token(request.headers()) else {
        return Redirect::to("/login").into_response();
    };
    match store::session_user(&pool, &token).await {
        Ok(Some(user)) => {
            request.extensions_mut().insert(user);
            request.extensions_mut().insert(SessionToken(token));
            next.run(request).await
        }
        Ok(None) => Redirect::to("/login").into_response(),
        Err(error) => failure(error),
    }
}

#[derive(Clone)]
struct SessionToken(String);

fn failure(error: store::StoreError) -> Response {
    match error {
        store::StoreError::InvalidCredentials => (
            StatusCode::UNAUTHORIZED,
            Html(page(
                "인증 실패",
                "<p>인증에 실패했습니다.</p><a href=\"/login\">로그인</a>",
            )),
        )
            .into_response(),
        store::StoreError::AuthBusy => too_many_requests(1),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

fn session_redirect(token: &str) -> Response {
    let mut response = Redirect::to("/").into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
        "{COOKIE}={token}; Path=/; Max-Age={SESSION_MAX_AGE}; Secure; HttpOnly; SameSite=Strict"
    ))
        .expect("generated token contains only hex"),
    );
    response
}

fn clear_session() -> Response {
    let mut response = Redirect::to("/login").into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "__Host-invest_session=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Strict",
        ),
    );
    response
}

#[derive(Deserialize)]
struct Login {
    email: String,
    password: String,
}

async fn login(State(state): State<AuthState>, Form(input): Form<Login>) -> Response {
    match store::login(&state.pool, &state.work, input.email, input.password).await {
        Ok(token) => session_redirect(&token),
        Err(error) => failure(error),
    }
}

#[derive(Deserialize)]
struct Invite {
    invitation_token: String,
    display_name: String,
    password: String,
}

async fn accept_invite(State(state): State<AuthState>, Form(input): Form<Invite>) -> Response {
    match store::accept_invitation(
        &state.pool,
        &state.work,
        &input.invitation_token,
        &input.display_name,
        input.password,
    )
    .await
    {
        Ok(token) => session_redirect(&token),
        Err(error) => failure(error),
    }
}

async fn logout(State(pool): State<PgPool>, Extension(token): Extension<SessionToken>) -> Response {
    match store::revoke_session(&pool, &token.0).await {
        Ok(()) => clear_session(),
        Err(error) => failure(error),
    }
}

async fn login_page() -> Html<String> {
    Html(page(
        "로그인",
        r#"<form method="post" action="/login">
<label>이메일 <input name="email" type="email" autocomplete="username" required></label>
<label>비밀번호 <input name="password" type="password" autocomplete="current-password" required></label>
<button>로그인</button></form><p><a href="/invite">초대 수락</a></p>"#,
    ))
}

async fn invite_page() -> Html<String> {
    Html(page(
        "초대 수락",
        r#"<form method="post" action="/invite">
<label>초대 토큰 <input name="invitation_token" autocomplete="off" required></label>
<label>이름 <input name="display_name" autocomplete="name" required></label>
<label>비밀번호 <input name="password" type="password" autocomplete="new-password" minlength="12" required></label>
<button>가입</button></form>"#,
    ))
}

fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

fn page(title: &str, content: &str) -> String {
    format!(
        r#"<!doctype html><html lang="ko"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title></head><body><main><h1>{}</h1>{content}</main></body></html>"#,
        escape(title),
        escape(title)
    )
}

fn private_header(user: &auth::User) -> String {
    format!(
        r#"<p>{}</p><nav><a href="/">개요</a> · <a href="/holdings">보유 종목</a></nav>
<form method="post" action="/logout"><button>로그아웃</button></form>"#,
        escape(&user.display_name)
    )
}

async fn overview(State(pool): State<PgPool>, Extension(user): Extension<auth::User>) -> Response {
    let rows = match store::overview(&pool, &user).await {
        Ok(rows) => rows,
        Err(error) => return failure(error),
    };
    let mut content = private_header(&user);
    if rows.is_empty() {
        content.push_str("<p>자동 동기화된 계좌가 없습니다.</p>");
    } else {
        content.push_str("<table><thead><tr><th>증권사</th><th>계좌</th><th>통화</th><th>평가액</th><th>현금</th><th>동기화 (UTC)</th></tr></thead><tbody>");
        for row in rows {
            let total = row
                .total_value
                .map(|x| x.to_string())
                .unwrap_or_else(|| "미동기화".into());
            let cash = row
                .cash
                .map(|x| x.to_string())
                .unwrap_or_else(|| "미동기화".into());
            let time = row
                .taken_at
                .map(|x| x.to_rfc3339())
                .unwrap_or_else(|| "미동기화".into());
            write!(
                content,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape(&row.broker),
                escape(&row.account_mask),
                escape(&row.currency),
                escape(&total),
                escape(&cash),
                escape(&time)
            )
            .expect("write String");
        }
        content.push_str("</tbody></table>");
    }
    Html(page("개요", &content)).into_response()
}

async fn holdings(State(pool): State<PgPool>, Extension(user): Extension<auth::User>) -> Response {
    let rows = match store::holdings(&pool, &user).await {
        Ok(rows) => rows,
        Err(error) => return failure(error),
    };
    let mut content = private_header(&user);
    if rows.is_empty() {
        content.push_str("<p>자동 동기화된 보유 종목이 없습니다.</p>");
    } else {
        content.push_str("<table><thead><tr><th>증권사</th><th>계좌</th><th>종목</th><th>수량</th><th>평균 단가</th><th>현재가</th><th>통화</th><th>동기화 (UTC)</th></tr></thead><tbody>");
        for row in rows {
            let average = row
                .avg_price
                .map(|x| x.to_string())
                .unwrap_or_else(|| "-".into());
            let market = row
                .market_price
                .map(|x| x.to_string())
                .unwrap_or_else(|| "-".into());
            write!(content, "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape(&row.broker), escape(&row.account_mask), escape(&row.symbol), row.quantity,
                escape(&average), escape(&market), escape(&row.currency), escape(&row.taken_at.to_rfc3339())).expect("write String");
        }
        content.push_str("</tbody></table>");
    }
    Html(page("보유 종목", &content)).into_response()
}

#[cfg(test)]
mod auth_budget_tests {
    use super::*;

    #[test]
    fn auth_window_enforces_exact_boundary_and_resets_without_extending() {
        let start = Instant::now();
        let mut window = AuthWindow::new(start);
        for _ in 0..120 {
            assert_eq!(window.admit(start), Ok(()));
        }
        assert_eq!(window.admit(start), Err(60));
        assert_eq!(window.admit(start + Duration::from_millis(59_999)), Err(1));
        assert_eq!(window.admit(start + Duration::from_secs(60)), Ok(()));
        assert_eq!(window.count, 1);
    }
}
