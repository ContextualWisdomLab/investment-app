//! 세션 쿠키 미들웨어. 로그인/로그아웃, 초대 수락, 본인 데이터만 접근.
//! src/auth.rs의 can_access(owner, requester) 규칙을 서버 전반에 강제한다
//! (admin도 남의 금융 데이터 접근 불가).
//! 세션/초대 토큰은 해시만 저장(auth.rs의 hash_token 재사용), 원문은 쿠키로만.
//! 비밀번호는 argon2(auth.rs 재사용).

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{StatusCode, request::Parts},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
};
use async_trait::async_trait;
use chrono::Utc;
use cookie::{Cookie, SameSite};
use serde::Deserialize;
use tower_cookies::Cookies;

use crate::auth::User;
use crate::store::{Store, StoreError};

// ── 앱 상태 ────────────────────────────────────────────────

/// 라우터 상태. DB 없는 환경(헬스체크 전용 실행)에서도 서버가 뜨도록
/// Store를 옵션으로 둔다.
#[derive(Clone)]
pub struct AppState {
    pub store: Option<Store>,
}

impl AppState {
    pub fn with_store(store: Store) -> Self {
        Self { store: Some(store) }
    }

    pub fn without_store() -> Self {
        Self { store: None }
    }
}

// ── 인증 상태 ──────────────────────────────────────────────

/// 요청에서 세션 쿠키를 읽어 인증된 사용자 정보를 꺼낸다.
/// 미들웨어가 성공적으로 검증한 경우에만 Extension으로 주입된다.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user: User,
    pub session_token: String, // 원문 토큰 (쿠키에만 존재, DB엔 해시만)
}

#[async_trait]
impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthUser>()
            .cloned()
            .ok_or_else(|| StatusCode::UNAUTHORIZED.into_response())
    }
}

/// 선택적 인증: 로그인하지 않아도 접근 가능한 경로에서 사용.
#[derive(Debug, Clone)]
pub struct OptionalAuthUser(pub Option<AuthUser>);

#[async_trait]
impl<S> FromRequestParts<S> for OptionalAuthUser
where
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let auth = parts.extensions.get::<AuthUser>().cloned();
        Ok(OptionalAuthUser(auth))
    }
}

// ── 세션 미들웨어 ──────────────────────────────────────────

/// 세션 쿠키 미들웨어. 쿠키의 원문 토큰을 해시해 Store에서 검증하고,
/// 유효하면 AuthUser를 Extension으로 주입한다.
pub async fn session_middleware(
    State(app): State<AppState>,
    cookies: Cookies,
    mut request: Request,
    next: Next,
) -> Response {
    let token = cookies.get("session").map(|c| c.value().to_string());

    if let (Some(token), Some(store)) = (token, &app.store) {
        let now = Utc::now();
        match store.find_session(&token, now).await {
            Ok(Some(session)) => {
                if let Ok(Some(user)) = store.find_user_by_id(session.user_id).await {
                    let auth_user = AuthUser {
                        user,
                        session_token: token,
                    };
                    request.extensions_mut().insert(auth_user);
                }
            }
            Ok(None) => {
                // 만료/없는 세션: 쿠키 삭제
                cookies.remove(Cookie::new("session", ""));
            }
            Err(_) => {
                // DB 오류: 인증 없이 진행 (각 핸들러가 인증을 요구한다)
            }
        }
    }

    next.run(request).await
}

// ── 인증 관련 폼 ──────────────────────────────────────────

#[derive(Deserialize)]
pub struct LoginForm {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct RegisterForm {
    pub email: String,
    pub display_name: String,
    pub password: String,
    pub invitation_token: String,
}

/// 세션 쿠키 생성 (HttpOnly, SameSite=Lax; 개발 기본 secure=false)
fn session_cookie(token: &str) -> Cookie<'static> {
    let mut cookie = Cookie::new("session", token.to_string());
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_path("/");
    cookie.set_secure(false);
    cookie
}

/// 세션 쿠키 삭제
fn clear_session_cookie() -> Cookie<'static> {
    let mut cookie = Cookie::new("session", "");
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_path("/");
    cookie.set_secure(false);
    cookie.set_max_age(cookie::time::Duration::seconds(0));
    cookie
}

fn store_unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "저장소가 구성되지 않았습니다 (INVEST_DATABASE_URL 확인)",
    )
        .into_response()
}

// ── 핸들러 ────────────────────────────────────────────────

/// GET /login - 로그인 폼
pub async fn get_login(OptionalAuthUser(auth_opt): OptionalAuthUser) -> Response {
    if auth_opt.is_some() {
        return Redirect::to("/").into_response();
    }
    Html(
        r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>로그인</title></head>
<body>
<h1>로그인</h1>
<form method="post" action="/login">
<label>이메일: <input type="email" name="email" required></label><br>
<label>비밀번호: <input type="password" name="password" required></label><br>
<button type="submit">로그인</button>
</form>
<p><a href="/register">초대 코드로 가입</a></p>
</body>
</html>
"#,
    )
    .into_response()
}

/// POST /login - 로그인 처리
pub async fn post_login(
    State(app): State<AppState>,
    cookies: Cookies,
    axum::Form(form): axum::Form<LoginForm>,
) -> Response {
    let Some(store) = app.store else {
        return store_unavailable();
    };
    match store.verify_login(&form.email, &form.password).await {
        Ok(user) => {
            let now = Utc::now();
            match store.create_session(user.id, now).await {
                Ok((token, _)) => {
                    cookies.add(session_cookie(&token));
                    Redirect::to("/").into_response()
                }
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "세션 생성 실패").into_response(),
            }
        }
        Err(_) => (
            StatusCode::UNAUTHORIZED,
            Html(
                r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>로그인 실패</title></head>
<body>
<h1>로그인 실패</h1>
<p>이메일 또는 비밀번호가 올바르지 않습니다.</p>
<a href="/login">다시 시도</a>
</body>
</html>
"#,
            ),
        )
            .into_response(),
    }
}

/// POST /logout - 로그아웃
pub async fn post_logout(
    State(app): State<AppState>,
    cookies: Cookies,
    AuthUser {
        user: _,
        session_token,
    }: AuthUser,
) -> Response {
    if let Some(store) = app.store {
        let _ = store.delete_session(&session_token).await;
    }
    cookies.add(clear_session_cookie());
    Redirect::to("/login").into_response()
}

/// GET /register - 초대 가입 폼 (토큰은 쿼리로 받아 hidden 필드로 전달)
pub async fn get_register(
    OptionalAuthUser(auth): OptionalAuthUser,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    if auth.is_some() {
        return Redirect::to("/").into_response();
    }
    let token = params.get("token").cloned().unwrap_or_default();
    Html(format!(
        r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>가입</title></head>
<body>
<h1>초대 코드로 가입</h1>
<form method="post" action="/register">
<input type="hidden" name="invitation_token" value="{}">
<label>이메일: <input type="email" name="email" required></label><br>
<label>표시 이름: <input type="text" name="display_name" required></label><br>
<label>비밀번호: <input type="password" name="password" required></label><br>
<button type="submit">가입</button>
</form>
</body>
</html>
"#,
        html_escape::encode_text(&token)
    ))
    .into_response()
}

/// POST /register - 초대 수락 및 회원 생성
pub async fn post_register(
    State(app): State<AppState>,
    cookies: Cookies,
    axum::Form(form): axum::Form<RegisterForm>,
) -> Response {
    let Some(store) = app.store else {
        return store_unavailable();
    };
    let now = Utc::now();
    match store
        .accept_invitation(
            &form.invitation_token,
            &form.display_name,
            &form.password,
            now,
        )
        .await
    {
        Ok(user) => match store.create_session(user.id, now).await {
            Ok((token, _)) => {
                cookies.add(session_cookie(&token));
                Redirect::to("/").into_response()
            }
            Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "세션 생성 실패").into_response(),
        },
        Err(StoreError::InvitationInvalid) => (
            StatusCode::BAD_REQUEST,
            Html(
                r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>초대 코드 오류</title></head>
<body>
<h1>초대 코드 오류</h1>
<p>초대 코드가 만료되었거나 이미 사용되었습니다.</p>
<a href="/register">다시 시도</a>
</body>
</html>
"#,
            ),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("가입 실패: {e}"),
        )
            .into_response(),
    }
}
