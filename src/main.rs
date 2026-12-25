use std::env;
use std::io::{Read, Write};
use std::net::TcpListener;

use investment_app::config::{health_body, Config};

fn main() {
    let command = env::args().nth(1).unwrap_or_else(|| "web".to_string());
    match command.as_str() {
        "web" => run_web(),
        "worker" => println!("worker: 아직 구현 전 (골격)"),
        other => {
            eprintln!("알 수 없는 서브커맨드: {other} (web|worker)");
            std::process::exit(2);
        }
    }
}

/// 최소 헬스체크 서버. 실제 화면은 axum 도입 단위에서 교체한다.
fn run_web() {
    let config = Config::from_env();
    let listener = TcpListener::bind(&config.bind_addr)
        .unwrap_or_else(|e| panic!("bind {} 실패: {e}", config.bind_addr));
    println!("listening on {}", config.bind_addr);
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        let request = String::from_utf8_lossy(&buf);
        let (status, body) = if request.starts_with("GET /healthz") {
            ("200 OK", health_body(config.database_url.is_some()))
        } else {
            ("404 Not Found", "{\"status\":\"not_found\"}".to_string())
        };
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
    }
}
