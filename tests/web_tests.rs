use axum::{
    body::Body,
    http::{Request, StatusCode},
    response::Response,
};
use investment_app::web::health_router;
use tower::ServiceExt;

async fn get(path: &str) -> Response {
    health_router(None)
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn health_contract_and_exact_path() {
    let response = get("/healthz").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({"status": "ok", "database_configured": false})
    );
    assert_eq!(get("/healthz/extra").await.status(), StatusCode::NOT_FOUND);
}

#[test]
fn web_binary_refuses_to_bind_without_database_configuration() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_investment_app"))
        .arg("web")
        .env_remove("INVEST_DATABASE_URL")
        .env("INVEST_BIND_ADDR", "127.0.0.1:0")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("INVEST_DATABASE_URL is required"));
    assert!(!String::from_utf8(output.stdout)
        .unwrap()
        .contains("listening on"));
}
