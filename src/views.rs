//! 서버 렌더링 HTML 뷰. 개요·보유 종목 화면.
//! mock 어댑터 데이터를 허용해 DB 없이도 화면 골격을 확인할 수 있다.

use axum::{
    extract::State,
    response::{Html, IntoResponse, Response},
};
use rust_decimal::Decimal;

use crate::adapter::BrokerAdapter;
use crate::middleware::{AppState, AuthUser, OptionalAuthUser};
use crate::mock_adapter::MockAdapter;

/// GET /overview — 계좌 개요 + 보유 종목 서버 렌더링 HTML.
/// 로그인 필요. 본인 데이터만 표시(can_access 강제).
/// DB(store)가 있으면 DB 데이터를, 없으면 mock 어댑터 데이터를 쓴다.
pub async fn overview(
    OptionalAuthUser(auth_opt): OptionalAuthUser,
    State(app): State<AppState>,
) -> Response {
    let Some(AuthUser { user, session_token: _ }) = auth_opt else {
        return axum::response::Redirect::to("/login").into_response();
    };

    // 계좌 + 보유 데이터 준비
    let (accounts_html, holdings_html) = if let Some(store) = app.store {
        // DB에서 본인 계좌/보유 조회 (can_access: owner_user_id == user.id)
        match store.account_overview(user.id).await {
            Ok(accounts) => {
                let accounts_html = accounts
                    .iter()
                    .map(|acc| {
                        format!(
                            r#"<tr>
                                <td>{}</td><td>{}</td><td>{}</td>
                                <td>{}</td><td>{}</td><td>{}</td>
                            </tr>"#,
                            html_escape::encode_text(&acc.account_mask),
                            html_escape::encode_text(&acc.broker),
                            html_escape::encode_text(&acc.currency),
                            format_decimal(acc.total_value),
                            format_decimal(acc.cash),
                            acc.taken_at.format("%Y-%m-%d %H:%M:%S UTC")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");

                let holdings_html = accounts
                    .iter()
                    .flat_map(|acc| &acc.holdings)
                    .map(|h| {
                        format!(
                            r#"<tr>
                                <td>{}</td><td>{}</td><td>{}</td>
                                <td>{}</td><td>{}</td>
                            </tr>"#,
                            html_escape::encode_text(&h.symbol),
                            format_decimal(h.quantity),
                            h.avg_price
                                .map(format_decimal)
                                .unwrap_or_else(|| "—".into()),
                            h.market_price
                                .map(format_decimal)
                                .unwrap_or_else(|| "—".into()),
                            html_escape::encode_text(&h.currency)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");

                (accounts_html, holdings_html)
            }
            Err(e) => (format!("<tr><td colspan=\"6\">DB 조회 오류: {e}</td></tr>"), String::new()),
        }
    } else {
        // Mock 어댑터 데이터 사용
        let mock = MockAdapter;
        let accounts = mock
            .list_accounts()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|acc| {
                format!(
                    r#"<tr>
                        <td>{}</td><td>{:?}</td><td>{}</td>
                        <td>—</td><td>—</td><td>—</td>
                    </tr>"#,
                    html_escape::encode_text(&acc.account_mask),
                    acc.broker,
                    html_escape::encode_text(&acc.currency)
                )
            })
            .collect::<Vec<_>>()
            .join("");

        let holdings = mock
            .fetch_holdings("mock-1")
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|h| {
                format!(
                    r#"<tr>
                        <td>{}</td><td>{}</td><td>{}</td>
                        <td>{}</td><td>{}</td>
                    </tr>"#,
                    html_escape::encode_text(&h.symbol),
                    format_decimal(h.quantity),
                    h.avg_price.map(format_decimal).unwrap_or_else(|| "—".into()),
                    h.market_price
                        .map(format_decimal)
                        .unwrap_or_else(|| "—".into()),
                    html_escape::encode_text(&h.currency)
                )
            })
            .collect::<Vec<_>>()
            .join("");

        (accounts, holdings)
    };

    Html(format!(
        r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>개요 — {}</title></head>
<body>
<h1>개요 — {}</h1>
<p>이메일: {} | <a href="/logout">로그아웃</a> | <a href="/holdings">보유 종목</a></p>

<h2>계좌 잔고</h2>
<table border="1" cellpadding="5">
<tr><th>계좌 마스크</th><th>증권사</th><th>통화</th><th>총 평가액</th><th>현금</th><th>기준시각</th></tr>
{}
</table>

<h2>보유 종목</h2>
<table border="1" cellpadding="5">
<tr><th>심볼</th><th>수량</th><th>평균단가</th><th>현재가</th><th>통화</th></tr>
{}
</table>
</body>
</html>
"#,
        html_escape::encode_text(&user.display_name),
        html_escape::encode_text(&user.display_name),
        html_escape::encode_text(&user.email),
        accounts_html,
        holdings_html
    ))
    .into_response()
}

/// GET /holdings — 보유 종목 상세 뷰 (개요와 유사하지만 보유 중심)
pub async fn holdings(
    OptionalAuthUser(auth_opt): OptionalAuthUser,
    State(app): State<AppState>,
) -> Response {
    let Some(AuthUser { user, session_token: _ }) = auth_opt else {
        return axum::response::Redirect::to("/login").into_response();
    };

    let holdings_html = if let Some(store) = app.store {
        match store.account_overview(user.id).await {
            Ok(accounts) => accounts
                .iter()
                .flat_map(|acc| &acc.holdings)
                .map(|h| {
                    format!(
                        r#"<tr>
                            <td>{}</td><td>{}</td><td>{}</td>
                            <td>{}</td><td>{}</td>
                        </tr>"#,
                        html_escape::encode_text(&h.symbol),
                        format_decimal(h.quantity),
                        h.avg_price
                            .map(format_decimal)
                            .unwrap_or_else(|| "—".into()),
                        h.market_price
                            .map(format_decimal)
                            .unwrap_or_else(|| "—".into()),
                        html_escape::encode_text(&h.currency)
                    )
                })
                .collect::<Vec<_>>()
                .join(""),
            Err(e) => format!("<tr><td colspan=\"5\">DB 조회 오류: {e}</td></tr>"),
        }
    } else {
        let mock = MockAdapter;
        mock.fetch_holdings("mock-1")
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|h| {
                format!(
                    r#"<tr>
                        <td>{}</td><td>{}</td><td>{}</td>
                        <td>{}</td><td>{}</td>
                    </tr>"#,
                    html_escape::encode_text(&h.symbol),
                    format_decimal(h.quantity),
                    h.avg_price.map(format_decimal).unwrap_or_else(|| "—".into()),
                    h.market_price
                        .map(format_decimal)
                        .unwrap_or_else(|| "—".into()),
                    html_escape::encode_text(&h.currency)
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };

    Html(format!(
        r#"<!DOCTYPE html>
<html lang="ko">
<head><meta charset="UTF-8"><title>보유 종목 — {}</title></head>
<body>
<h1>보유 종목 — {}</h1>
<p>이메일: {} | <a href="/logout">로그아웃</a> | <a href="/overview">개요</a></p>
<table border="1" cellpadding="5">
<tr><th>심볼</th><th>수량</th><th>평균단가</th><th>현재가</th><th>통화</th></tr>
{}
</table>
</body>
</html>
"#,
        html_escape::encode_text(&user.display_name),
        html_escape::encode_text(&user.display_name),
        html_escape::encode_text(&user.email),
        holdings_html
    ))
    .into_response()
}

fn format_decimal(d: Decimal) -> String {
    d.to_string()
}
