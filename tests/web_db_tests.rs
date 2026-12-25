use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    response::Response,
};
use investment_app::{
    auth::{hash_token, new_token},
    store, web,
};
use rust_decimal::Decimal;
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "synthetic fixture passphrase";

async fn request(
    pool: &PgPool,
    method: &str,
    path: &str,
    form: &str,
    cookie: Option<&str>,
    origin: Option<&str>,
) -> Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "invest.test");
    if let Some(origin) = origin {
        builder = builder.header(header::ORIGIN, origin);
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    if method == "POST" {
        builder = builder.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    }
    web::router(pool.clone())
        .oneshot(builder.body(Body::from(form.to_owned())).unwrap())
        .await
        .unwrap()
}

async fn body(response: Response) -> String {
    String::from_utf8(
        to_bytes(response.into_body(), 65536)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

fn session_cookie(response: &Response) -> String {
    let raw = response.headers()[header::SET_COOKIE].to_str().unwrap();
    for required in [
        "Secure",
        "HttpOnly",
        "SameSite=Strict",
        "Path=/",
        "Max-Age=2592000",
    ] {
        assert!(raw.contains(required));
    }
    assert!(!raw.contains("Domain="));
    let cookie = raw.split(';').next().unwrap();
    let token = cookie.split_once('=').unwrap().1;
    assert!(store::valid_token(token));
    cookie.to_owned()
}

async fn admin(pool: &PgPool) -> i64 {
    store::bootstrap_admin(
        pool,
        "admin@example.test",
        "<script>admin</script>",
        PASSWORD.into(),
    )
    .await
    .unwrap();
    sqlx::query_scalar("select id from users where email = 'admin@example.test'")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn member(pool: &PgPool, email: &str) -> (i64, String) {
    let invite = store::issue_invitation(pool, "admin@example.test".into(), PASSWORD.into(), email)
        .await
        .unwrap();
    let session = store::accept_invitation(
        pool,
        &store::PasswordWork::default(),
        &invite,
        "member",
        PASSWORD.into(),
    )
    .await
    .unwrap();
    let id = sqlx::query_scalar("select id from users where email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap();
    (id, format!("__Host-invest_session={session}"))
}

#[sqlx::test(migrations = "./migrations")]
async fn actual_migrations_invitation_atomicity_and_hash_only_sessions(pool: PgPool) {
    store::migrate(&pool).await.unwrap(); // SQLx test initially runs migration; second application must be a no-op.
    let ledger: Vec<i64> =
        sqlx::query_scalar("select version from _sqlx_migrations where success order by version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(ledger, vec![1, 2]);
    let types: Vec<String> = sqlx::query_scalar(
        "select data_type from information_schema.columns where table_schema='public'
         and ((table_name='balance_snapshots' and column_name in ('cash','taken_at'))
             or (table_name='sessions' and column_name='expires_at')) order by data_type",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        types,
        [
            "numeric",
            "timestamp with time zone",
            "timestamp with time zone"
        ]
    );

    let first_admin = admin(&pool).await;
    assert!(
        store::bootstrap_admin(&pool, "second@example.test", "other", PASSWORD.into())
            .await
            .is_err()
    );
    let invite = store::issue_invitation(
        &pool,
        "admin@example.test".into(),
        PASSWORD.into(),
        "member@example.test",
    )
    .await
    .unwrap();
    let stored_invite: String = sqlx::query_scalar("select token_hash from invitations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored_invite, hash_token(&invite));
    assert_ne!(stored_invite, invite);

    let work = store::PasswordWork::default();
    let (left, right) = tokio::join!(
        store::accept_invitation(&pool, &work, &invite, "member", PASSWORD.into()),
        store::accept_invitation(&pool, &work, &invite, "member", PASSWORD.into())
    );
    let token = match (left, right) {
        (Ok(a), Err(store::StoreError::InvalidCredentials))
        | (Err(store::StoreError::InvalidCredentials), Ok(a)) => a,
        _ => panic!("one and only one invitation claim must succeed"),
    };
    let user = store::session_user(&pool, &token).await.unwrap().unwrap();
    assert_ne!(user.id, first_admin);
    assert_eq!(serde_json::to_value(user.role).unwrap(), "member");
    let stored_session: String = sqlx::query_scalar("select token_hash from sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored_session, hash_token(&token));
    assert_ne!(stored_session, token);
    let sessions: i64 = sqlx::query_scalar("select count(*) from sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 1);
    assert!(store::issue_invitation(
        &pool,
        "member@example.test".into(),
        PASSWORD.into(),
        "forbidden@example.test"
    )
    .await
    .is_err());

    // Existing invitation address cannot create a second account; claim rolls back.
    let duplicate = store::issue_invitation(
        &pool,
        "admin@example.test".into(),
        PASSWORD.into(),
        "member@example.test",
    )
    .await
    .unwrap();
    assert!(
        store::accept_invitation(&pool, &work, &duplicate, "other", PASSWORD.into())
            .await
            .is_err()
    );
    let claimed: bool =
        sqlx::query_scalar("select accepted_at is not null from invitations where token_hash=$1")
            .bind(hash_token(&duplicate))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!claimed);

    let expired = new_token();
    sqlx::query("insert into invitations (email, token_hash, invited_by, expires_at) values ('expired@example.test', $1, $2, now() - interval '1 second')")
        .bind(hash_token(&expired)).bind(first_admin).execute(&pool).await.unwrap();
    assert!(
        store::accept_invitation(&pool, &work, &expired, "expired", PASSWORD.into())
            .await
            .is_err()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn actual_session_login_invite_logout_csrf_expiry_and_fail_closed(pool: PgPool) {
    let admin_id = admin(&pool).await;
    let health = request(&pool, "GET", "/healthz", "", None, None).await;
    assert_eq!(health.status(), StatusCode::OK);
    assert!(body(health).await.contains("\"database_configured\":true"));
    assert_eq!(
        request(&pool, "GET", "/", "", None, None).await.status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        request(&pool, "GET", "/holdings", "", None, None)
            .await
            .headers()[header::LOCATION],
        "/login"
    );

    const ORIGIN: Option<&str> = Some("https://invest.test");
    let bad = request(
        &pool,
        "POST",
        "/login",
        "email=admin%40example.test&password=wrong",
        None,
        ORIGIN,
    )
    .await;
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
    let login = "email=admin%40example.test&password=synthetic+fixture+passphrase";
    assert_eq!(
        request(&pool, "POST", "/login", login, None, None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(
            &pool,
            "POST",
            "/login",
            login,
            None,
            Some("https://evil.test")
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );

    let successful = request(&pool, "POST", "/login", login, None, ORIGIN).await;
    assert_eq!(successful.status(), StatusCode::SEE_OTHER);
    let cookie = session_cookie(&successful);
    let home = request(&pool, "GET", "/", "", Some(&cookie), None).await;
    assert_eq!(home.status(), StatusCode::OK);
    assert_eq!(home.headers()[header::CACHE_CONTROL], "no-store");
    assert!(home.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .contains("frame-ancestors 'none'"));
    let home_body = body(home).await;
    assert!(home_body.contains("&lt;script&gt;admin&lt;/script&gt;"));
    assert!(!home_body.contains("<script>"));
    assert_eq!(
        request(
            &pool,
            "GET",
            "/",
            "",
            Some(&format!("{cookie}; {cookie}")),
            None
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    assert_eq!(
        request(
            &pool,
            "POST",
            "/logout",
            "",
            Some(&cookie),
            Some("https://evil.test")
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(&pool, "GET", "/", "", Some(&cookie), None)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        request(&pool, "GET", "/logout", "", Some(&cookie), None)
            .await
            .status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        request(&pool, "GET", "/", "", Some(&cookie), None)
            .await
            .status(),
        StatusCode::OK
    );
    let logout = request(&pool, "POST", "/logout", "", Some(&cookie), ORIGIN).await;
    assert_eq!(logout.status(), StatusCode::SEE_OTHER);
    assert!(logout.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    assert_eq!(
        request(&pool, "GET", "/", "", Some(&cookie), None)
            .await
            .status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        request(&pool, "GET", "/logout", "", None, None)
            .await
            .status(),
        StatusCode::SEE_OTHER
    );

    let expired = new_token();
    sqlx::query("insert into sessions (user_id, token_hash, expires_at) values ($1, $2, now() - interval '1 second')")
        .bind(admin_id).bind(hash_token(&expired)).execute(&pool).await.unwrap();
    let expired_cookie = format!("__Host-invest_session={expired}");
    assert_eq!(
        request(&pool, "GET", "/", "", Some(&expired_cookie), None)
            .await
            .status(),
        StatusCode::SEE_OTHER
    );

    let invite = store::issue_invitation(
        &pool,
        "admin@example.test".into(),
        PASSWORD.into(),
        "invitee@example.test",
    )
    .await
    .unwrap();
    let form = format!(
        "invitation_token={invite}&display_name=Invitee&password=synthetic+fixture+passphrase"
    );
    let accepted = request(&pool, "POST", "/invite", &form, None, ORIGIN).await;
    assert_eq!(accepted.status(), StatusCode::SEE_OTHER);
    let accepted_cookie = session_cookie(&accepted);
    assert_eq!(
        request(&pool, "GET", "/holdings", "", Some(&accepted_cookie), None)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        request(&pool, "POST", "/invite", &form, None, ORIGIN)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // All order paths remain absent, including authenticated callers.
    for path in ["/orders", "/api/orders", "/order", "/transactions"] {
        assert_eq!(
            request(&pool, "POST", path, "", Some(&accepted_cookie), ORIGIN)
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    pool.close().await;
    assert_eq!(
        request(&pool, "GET", "/healthz", "", None, None)
            .await
            .status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        request(&pool, "GET", "/", "", Some(&accepted_cookie), None)
            .await
            .status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
}

async fn account(pool: &PgPool, owner: Option<i64>, label: &str, symbol: &str, total: Decimal) {
    let id: i64 = sqlx::query_scalar("insert into broker_accounts (broker, account_ref, account_mask, user_id) values ('toss',$1,$1,$2) returning id")
        .bind(label).bind(owner).fetch_one(pool).await.unwrap();
    for (day, ticker) in [(2, "HISTORY_ONLY"), (1, symbol)] {
        let snapshot: i64 = sqlx::query_scalar(
            "insert into balance_snapshots (account_id, taken_at, total_value, cash, currency, source)
             values ($1, now() - make_interval(days => $2), $3, 12.34, 'KRW', 'api') returning id"
        ).bind(id).bind(day).bind(total).fetch_one(pool).await.unwrap();
        sqlx::query("insert into holdings_snapshots (snapshot_id, symbol, quantity, avg_price, market_price, currency) values ($1,$2,1.250000,34.500000,36.123456,'USD')")
            .bind(snapshot).bind(ticker).execute(pool).await.unwrap();
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn own_latest_financial_data_only_even_admin_and_legacy_unowned(pool: PgPool) {
    let admin_id = admin(&pool).await;
    let (member_id, member_cookie) = member(&pool, "member@example.test").await;
    let admin_token = store::login(
        &pool,
        &store::PasswordWork::default(),
        "admin@example.test".into(),
        PASSWORD.into(),
    )
    .await
    .unwrap();
    let admin_cookie = format!("__Host-invest_session={admin_token}");
    account(
        &pool,
        Some(admin_id),
        "ADMIN_MASK",
        "OWN_ADMIN<&",
        Decimal::new(10001, 2),
    )
    .await;
    account(
        &pool,
        Some(member_id),
        "MEMBER_MASK",
        "OWN_MEMBER",
        Decimal::new(22222, 2),
    )
    .await;
    account(
        &pool,
        None,
        "UNOWNED_MASK",
        "UNOWNED_TICKER",
        Decimal::new(33333, 2),
    )
    .await;
    for (cookie, owner, foreign, own_amount, own_ticker, foreign_ticker) in [
        (
            &admin_cookie,
            "ADMIN_MASK",
            "MEMBER_MASK",
            "100.01",
            "OWN_ADMIN&lt;&amp;",
            "OWN_MEMBER",
        ),
        (
            &member_cookie,
            "MEMBER_MASK",
            "ADMIN_MASK",
            "222.22",
            "OWN_MEMBER",
            "OWN_ADMIN",
        ),
    ] {
        let overview =
            body(request(&pool, "GET", "/?user_id=999", "", Some(cookie), None).await).await;
        assert!(overview.contains(owner) && overview.contains(own_amount));
        assert!(!overview.contains(foreign) && !overview.contains("UNOWNED_MASK"));
        let holdings = body(
            request(
                &pool,
                "GET",
                "/holdings?user_id=999",
                "",
                Some(cookie),
                None,
            )
            .await,
        )
        .await;
        assert!(
            holdings.contains(owner)
                && holdings.contains(own_ticker)
                && holdings.contains("36.123456")
        );
        assert!(
            !holdings.contains(foreign_ticker)
                && !holdings.contains("HISTORY_ONLY")
                && !holdings.contains("UNOWNED_TICKER")
        );
    }
}

#[sqlx::test(migrations = false)]
async fn web_binary_migrates_fresh_database_before_serving_http(pool: PgPool) {
    use sqlx::ConnectOptions;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };

    struct RunningChild(Child);
    impl Drop for RunningChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let has_users: bool = sqlx::query_scalar("select to_regclass('public.users') is not null")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!has_users);
    let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reservation.local_addr().unwrap();
    drop(reservation);
    let mut child = RunningChild(
        Command::new(env!("CARGO_BIN_EXE_investment_app"))
            .arg("web")
            .env(
                "INVEST_DATABASE_URL",
                pool.connect_options().to_url_lossy().as_str(),
            )
            .env("INVEST_BIND_ADDR", address.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut stream = loop {
        if let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(100)) {
            break stream;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "web exited before bind"
        );
        assert!(Instant::now() < deadline, "web bind timed out");
        std::thread::sleep(Duration::from_millis(25));
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK"));
    assert!(response.contains("\"status\":\"ok\""));
    assert!(response.contains("\"database_configured\":true"));
    let versions: Vec<i64> =
        sqlx::query_scalar("select version from _sqlx_migrations where success order by version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(versions, [1, 2]);
}

#[sqlx::test(migrations = "./migrations")]
async fn auth_post_budget_shared_across_login_invite_and_router_clones(pool: PgPool) {
    let app = web::router(pool);
    // Invalid forms are cheap but still count against the same auth admission
    // budget: a malformed request must not bypass the limit.
    for i in 0..120 {
        let path = if i % 2 == 0 { "/login" } else { "/invite" };
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header(header::HOST, "invest.test")
                    .header(header::ORIGIN, "https://invest.test")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
    for path in ["/login", "/invite"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header(header::HOST, "invest.test")
                    .header(header::ORIGIN, "https://invest.test")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!((1..=60).contains(
            &response.headers()[header::RETRY_AFTER]
                .to_str()
                .unwrap()
                .parse::<u64>()
                .unwrap()
        ));
    }
    for path in ["/login", "/invite", "/healthz"] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
