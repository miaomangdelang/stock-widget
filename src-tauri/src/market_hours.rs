use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};

use crate::models::Market;

fn trading_windows(market: Market) -> &'static [(u32, u32, u32, u32)] {
    match market {
        Market::SH | Market::SZ => &[(9, 30, 11, 30), (13, 0, 15, 0)],
        Market::HK => &[(9, 30, 12, 0), (13, 0, 16, 0)],
        Market::US => &[(21, 30, 23, 59), (0, 0, 4, 30)],
    }
}

fn in_window(now: NaiveTime, w: (u32, u32, u32, u32)) -> bool {
    let start = NaiveTime::from_hms_opt(w.0, w.1, 0).unwrap();
    let end = NaiveTime::from_hms_opt(w.2, w.3, 0).unwrap();
    now >= start && now <= end
}

fn holiday_region(market: Market) -> &'static str {
    match market {
        Market::SH | Market::SZ => "CN",
        Market::HK => "HK",
        Market::US => "US",
    }
}

pub fn holiday_region_of(market: Market) -> &'static str {
    holiday_region(market)
}

pub fn is_market_open(
    market: Market,
    now_local_date: NaiveDate,
    now_local_time: NaiveTime,
    is_off_day: Option<bool>,
) -> bool {
    match market {
        Market::US => {
            match now_local_date.weekday() {
                Weekday::Sat => return false,
                Weekday::Sun => {
                    let start = NaiveTime::from_hms_opt(21, 30, 0).unwrap();
                    if now_local_time < start {
                        return false;
                    }
                    return in_window(now_local_time, (21, 30, 23, 59))
                        || in_window(now_local_time, (0, 0, 4, 30));
                }
                _ => {}
            }
            return in_window(now_local_time, (21, 30, 23, 59))
                || in_window(now_local_time, (0, 0, 4, 30));
        }
        _ => {
            match now_local_date.weekday() {
                Weekday::Sat | Weekday::Sun => return false,
                _ => {}
            }
            if is_off_day == Some(true) {
                return false;
            }
            for &w in trading_windows(market) {
                if in_window(now_local_time, w) {
                    return true;
                }
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ashare_open_at_1030_weekday() {
        let d = NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
        let t = NaiveTime::from_hms_opt(10, 30, 0).unwrap();
        assert!(is_market_open(Market::SH, d, t, None));
    }
    #[test]
    fn ashare_closed_at_noon() {
        let d = NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
        let t = NaiveTime::from_hms_opt(12, 0, 0).unwrap();
        assert!(!is_market_open(Market::SH, d, t, None));
    }

    #[test]
    fn ashare_closed_on_weekend() {
        let d = NaiveDate::from_ymd_opt(2026, 8, 29).unwrap(); // 周六
        let t = NaiveTime::from_hms_opt(10, 30, 0).unwrap();
        assert!(!is_market_open(Market::SH, d, t, None));
    }

    #[test]
    fn ashare_open_during_afternoon_session() {
        let d = NaiveDate::from_ymd_opt(2026, 8, 27).unwrap();
        let t = NaiveTime::from_hms_opt(14, 0, 0).unwrap();
        assert!(is_market_open(Market::SH, d, t, None));
    }

    #[test]
    fn ashare_closed_on_holiday_even_during_session() {
        // 2026-10-01 国庆节
        let d = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let t = NaiveTime::from_hms_opt(10, 30, 0).unwrap();
        assert!(!is_market_open(Market::SH, d, t, Some(true)));
    }

    #[test]
    fn ashare_open_on_compensatory_workday() {
        // 2026-02-16 春节调休上班 (is_off_day=false)
        let d = NaiveDate::from_ymd_opt(2026, 2, 16).unwrap();
        let t = NaiveTime::from_hms_opt(10, 30, 0).unwrap();
        assert!(is_market_open(Market::SH, d, t, Some(false)));
    }
}
