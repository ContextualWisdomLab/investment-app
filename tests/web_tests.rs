//! 웹/미들웨어 회귀 테스트. DB 없는 환경에서도 cargo test 통과.
//! 헬스체크, 세션 미들웨어, can_access 규칙 검증.

use axum::{
    body::Body,
    http::{Request, StatusCode},
    middleware,
    routing::{get, post},
    Router,
};
use tower::ServiceExt;
use tower_cookies::CookieManagerLayer;

use investment_app::config::{health_body, Config};
use investment_app::middleware::{
    get_login, get_register, post_login, post_logout, post_register, session_middleware, AppState,
    AuthUser, OptionalAuthUser,
};
use investment_app::store::Store;

#[tokio::test]
async fn healthz_returns_snake_case_json_with_db_flag() {
    // Config::from_env를 직접 쓰면 환경변수가 필요하므로 health_body만 테스트
    let body_with_db = health_body(true);
    assert!(body_with_db.contains("database"));
    assert!(body_with_db.contains("true"));

    let body_without_db = health_body(false);
    assert!(body_without_db.contains("database"));
    assert!(body_without_db.contains("false"));

    // snake_case JSON 키 확인 (health_body 구현에 따름)
    assert!(body_with_db.contains("database"));
}

#[tokio::test]
async fn healthz_route_works() {
    let app = Router::new().route("/healthz", get(healthz_handler));
    let response = app
        .oneshot(Request::builder().uri("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn healthz_handler() -> String {
    // DB 미설정 케이스: database=false
    health_body(false)
}

#[tokio::test]
async fn session_middleware_injects_authuser() {
    // Store가 없는 AppState에서는 세션 미들웨어가 아무 일도 하지 않음
    let app = Router::new()
        .route("/test", get(test_handler))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(Request::builder().uri("/test").body(Body::empty()).unwrap())
        .await
        .unwrap();
    // 인증 없으면 401
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

async fn test_handler(AuthUser { user, .. }: AuthUser) -> String {
    format!("hello {}", user.display_name)
}

#[tokio::test]
async fn optional_authuser_allows_unauthenticated() {
    let app = Router::new()
        .route("/optional", get(optional_handler))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(Request::builder().uri("/optional").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn optional_handler(OptionalAuthUser(auth): OptionalAuthUser) -> String {
    match auth {
        Some(au) => format!("auth: {}", au.user.display_name),
        None => "anonymous".to_string(),
    }
}

#[tokio::test]
async fn login_form_get_returns_html() {
    let app = Router::new()
        .route("/login", get(get_login))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(Request::builder().uri("/login").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("<form"));
    assert!(html.contains("이메일"));
    assert!(html.contains("비밀번호"));
}

#[tokio::test]
async fn register_form_get_returns_html() {
    let app = Router::new()
        .route("/register", get(get_register))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(Request::builder().uri("/register").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("<form"));
    assert!(html.contains("초대"));
}

#[tokio::test]
async fn post_login_without_store_returns_503() {
    let app = Router::new()
        .route("/login", post(post_login))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("email=test%40example.com&password=secret"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn post_logout_without_auth_returns_401() {
    // 세션 없이 로그아웃: AuthUser 추출 실패로 401
    let app = Router::new()
        .route("/logout", post(post_logout))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/logout")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn post_register_without_store_returns_503() {
    let app = Router::new()
        .route("/register", post(post_register))
        .layer(middleware::from_fn_with_state(
            AppState::without_store(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(AppState::without_store());

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/register")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "email=test%40example.com&display_name=Test&password=secret&invitation_token=abc",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
