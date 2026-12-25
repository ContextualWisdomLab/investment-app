//! 설정 로딩. 환경 변수 키도 snake_case를 대문자로 쓴 형태만 허용한다.
//! 비밀값(API 키)은 여기서 읽지 않는다. s1 파일에서 어댑터가 직접 읽는다.

use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub database_url: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            bind_addr: env::var("INVEST_BIND_ADDR")
                .unwrap_or_else(|_| "127.0.0.1:18888".to_string()),
            database_url: env::var("INVEST_DATABASE_URL").ok(),
        }
    }
}

/// 헬스체크 응답 본문. 키는 snake_case.
pub fn health_body(database_configured: bool) -> String {
    format!(
        "{{\"status\":\"ok\",\"database_configured\":{}}}",
        database_configured
    )
}
