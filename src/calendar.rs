//! 거래일·결제일·배당락 규칙.
//!
//! 연말 예외: 12월 말 기준 종목은 배당락일이 12월 29일, 마지막 매수일이
//! 12월 28일이다. 12월 31일은 결제일에서 제외되어 12월 29일 매수분
//! 결제가 새해로 넘어간다. 배당기준일을 이듬해로 옮긴 종목은 공시로
//! 확인한 뒤 제외하며, 확인 전에는 12월 29일을 배당락으로 표시하지 않는다.

use chrono::{Datelike, Duration, NaiveDate, Weekday};

/// 결제일에서 제외되는 날: 주말, 12월 31일, 1월 1일, 그리고 입력된 휴장일.
pub fn is_settlement_day(date: NaiveDate, holidays: &[NaiveDate]) -> bool {
    if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
        return false;
    }
    if (date.month() == 12 && date.day() == 31) || (date.month() == 1 && date.day() == 1) {
        return false;
    }
    !holidays.contains(&date)
}

/// T+2 결제일. 12월 31일은 건너뛴다.
pub fn settlement_date(trade_date: NaiveDate, holidays: &[NaiveDate]) -> NaiveDate {
    let mut date = trade_date;
    let mut remaining = 2;
    while remaining > 0 {
        date += Duration::days(1);
        if is_settlement_day(date, holidays) {
            remaining -= 1;
        }
    }
    date
}

/// 배당기준일 확인 상태. 공시 확인 전에는 배당락으로 표시하지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordDateDisclosure {
    /// 공시로 12월 말 기준이 확인됨
    ConfirmedYearEnd,
    /// 배당기준일을 이듬해로 옮긴 종목 (제외 대상)
    MovedToNextYear,
    /// 아직 공시를 확인하지 않음
    Unchecked,
}

/// 12월 말 기준 종목의 배당락일. 공시 확인이 끝난 종목만 12월 29일을 돌려준다.
pub fn year_end_ex_dividend_date(
    year: i32,
    disclosure: RecordDateDisclosure,
) -> Option<NaiveDate> {
    match disclosure {
        RecordDateDisclosure::ConfirmedYearEnd => NaiveDate::from_ymd_opt(year, 12, 29),
        RecordDateDisclosure::MovedToNextYear | RecordDateDisclosure::Unchecked => None,
    }
}

/// 배당을 받으려면 매수해야 하는 마지막 날 (배당락일 직전 거래일).
pub fn last_buy_date_for_dividend(
    year: i32,
    disclosure: RecordDateDisclosure,
) -> Option<NaiveDate> {
    year_end_ex_dividend_date(year, disclosure)
        .map(|ex_date| ex_date - Duration::days(1))
}
