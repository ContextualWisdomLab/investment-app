use std::env;

use axum::{
    middleware as axum_mw,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Router,
};
use tower_cookies::CookieManagerLayer;

use investment_app::config::{health_body, Config};
use investment_app::middleware::{
    get_login, get_register, post_login, post_logout, post_register, session_middleware, AuthUser,
    OptionalAuthUser, AppState,
};
use investment_app::store::Store;

#[tokio::main]
async fn main() {
    let command = env::args().nth(1).unwrap_or_else(|| "web".to_string());
    match command.as_str() {
        "web" => {
            if let Err(e) = run_web().await {
                eprintln!("web 서버 에러: {e}");
                std::process::exit(1);
            }
        }
        "worker" => println!("worker: 아직 구현 전 (골격)"),
        other => {
            eprintln!("알 수 없는 서브커맨드: {other} (web|worker)");
            std::process::exit(2);
        }
    }
}

async fn run_web() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env();

    // DB가 설정된 경우에만 Store를 구성한다. DB 없는 환경에서도
    // 헬스체크는 뜬다(회귀 테스트로 보호).
    let app_state = match &config.database_url {
        Some(url) => {
            let store = Store::connect(url).await?;
            store.migrate().await?;
            AppState::with_store(store)
        }
        None => {
            eprintln!("INVEST_DATABASE_URL 미설정: 저장소 기능 비활성화 (헬스체크만 동작)");
            AppState::without_store()
        }
    };

    let app: Router<()> = Router::new()
        .route("/healthz", get(healthz))
        .route("/login", get(get_login).post(post_login))
        .route("/logout", post(post_logout))
        .route("/register", get(get_register).post(post_register))
        .route("/overview", get(investment_app::views::overview))
        .route("/holdings", get(investment_app::views::holdings))
        .route("/", get(index))
        .layer(axum_mw::from_fn_with_state(
            app_state.clone(),
            session_middleware,
        ))
        .layer(CookieManagerLayer::new())
        .with_state(app_state);

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    println!("listening on {}", config.bind_addr);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn healthz() -> String {
    let config = Config::from_env();
    health_body(config.database_url.is_some())
}

/// 인증 상태에 따라 개요 화면 또는 로그인 안내를 렌더링한다.
/// 본인 데이터만 접근한다(can_access 규칙: owner_user_id == requester.id,
/// admin도 남의 금융 데이터는 접근 불가).
async fn index(OptionalAuthUser(auth): OptionalAuthUser) -> Response {
    match auth {
        Some(AuthUser {
            user,
            session_token: _,
        }) => Html(format!(
            r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>개요</title></head>
<body>
<h1>개요 — {}</h1>
<p>이메일: {} / 권한: {:?}</p>
<p>계좌·보유 데이터는 본인 계정에 연결된 것만 표시됩니다.</p>
<form method="post" action="/logout"><button type="submit">로그아웃</button></form>
</body>
</html>
"#,
            html_escape::encode_text(&user.display_name),
            html_escape::encode_text(&user.email),
            user.role
        ))
        .into_response(),
        None => Redirect::to("/login").into_response(),
    }
}
