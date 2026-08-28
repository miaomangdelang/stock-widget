use chrono::Datelike;
use serde::Deserialize;

/// 内置中国节假日 fallback。年份 -> [(date, name, is_off_day)]。
/// 离线时使用；启动后若能联网拉 holiday-cn 会覆盖。
pub fn builtin_holidays(year: i32) -> Vec<(String, String, bool)> {
    let mut out: Vec<(String, String, bool)> = Vec::new();
    if year == 2025 {
        // 2025 国务院放假安排 (来自国务院办公厅公告)
        let days: &[(&str, &str, bool)] = &[
            ("2025-01-01", "元旦", true),
            ("2025-01-28", "春节", true),
            ("2025-01-29", "春节", true),
            ("2025-01-30", "春节", true),
            ("2025-01-31", "春节", true),
            ("2025-02-03", "春节调休上班", false),
            ("2025-02-04", "春节调休上班", false),
            ("2025-04-04", "清明节", true),
            ("2025-05-01", "劳动节", true),
            ("2025-05-02", "劳动节", true),
            ("2025-05-05", "劳动节调休上班", false),
            ("2025-05-31", "端午节", true),
            ("2025-06-02", "端午节调休上班", false),
            ("2025-10-01", "国庆节", true),
            ("2025-10-02", "国庆节", true),
            ("2025-10-03", "国庆节", true),
            ("2025-10-06", "国庆节", true),
            ("2025-10-07", "国庆节", true),
            ("2025-10-08", "国庆节", true),
            ("2025-09-29", "国庆调休上班", false),
            ("2025-10-11", "国庆调休上班", false),
        ];
        for d in days { out.push((d.0.to_string(), d.1.to_string(), d.2)); }
    } else if year == 2026 {
        // 2026 预估（按往年规律 + 周末延伸，**仅作离线 fallback**）
        // 春节 2/17
        let days: &[(&str, &str, bool)] = &[
            ("2026-01-01", "元旦", true),
            ("2026-01-02", "元旦", true),
            ("2026-02-16", "春节调休上班", false),
            ("2026-02-17", "春节", true),
            ("2026-02-18", "春节", true),
            ("2026-02-19", "春节", true),
            ("2026-02-20", "春节", true),
            ("2026-02-23", "春节", true),
            ("2026-02-24", "春节", true),
            ("2026-04-04", "清明节", true),
            ("2026-04-06", "清明节", true),
            ("2026-05-01", "劳动节", true),
            ("2026-05-04", "劳动节", true),
            ("2026-05-05", "劳动节", true),
            ("2026-06-19", "端午节", true),
            ("2026-09-25", "中秋节", true),
            ("2026-10-01", "国庆节", true),
            ("2026-10-02", "国庆节", true),
            ("2026-10-05", "国庆节", true),
            ("2026-10-06", "国庆节", true),
            ("2026-10-07", "国庆节", true),
            ("2026-10-08", "国庆节", true),
        ];
        for d in days { out.push((d.0.to_string(), d.1.to_string(), d.2)); }
    }
    out
}

/// 内置港股节假日 fallback（HKEX 公布的休市日，简化版）
pub fn builtin_hk_holidays(year: i32) -> Vec<(String, String, bool)> {
    // 港股休市 = 周末 + 节假日（含圣诞节、农历春节、佛诞等）
    // 这里只列非周末的节日
    if year == 2026 {
        return vec![
            ("2026-01-01".into(), "元旦".into(), true),
            ("2026-02-17".into(), "农历年初一".into(), true),
            ("2026-02-18".into(), "农历年初二".into(), true),
            ("2026-02-19".into(), "农历年初三".into(), true),
            ("2026-04-03".into(), "耶稣受难日".into(), true),
            ("2026-04-07".into(), "复活节星期一".into(), true),
            ("2026-05-01".into(), "劳动节".into(), true),
            ("2026-05-25".into(), "佛诞".into(), true),
            ("2026-07-01".into(), "回归纪念日".into(), true),
            ("2026-10-01".into(), "国庆日".into(), true),
            ("2026-12-25".into(), "圣诞节".into(), true),
        ];
    }
    vec![]
}

/// 内置美股节假日（NYSE 公布的休市日，简化版）
pub fn builtin_us_holidays(year: i32) -> Vec<(String, String, bool)> {
    if year == 2026 {
        return vec![
            ("2026-01-01".into(), "New Year".into(), true),
            ("2026-01-19".into(), "MLK Day".into(), true),
            ("2026-02-16".into(), "Presidents Day".into(), true),
            ("2026-04-03".into(), "Good Friday".into(), true),
            ("2026-05-25".into(), "Memorial Day".into(), true),
            ("2026-06-19".into(), "Juneteenth".into(), true),
            ("2026-07-03".into(), "Independence Day".into(), true),
            ("2026-09-07".into(), "Labor Day".into(), true),
            ("2026-11-26".into(), "Thanksgiving".into(), true),
            ("2026-12-25".into(), "Christmas".into(), true),
        ];
    }
    vec![]
}

/// 从 holiday-cn (NateScarlet) GitHub raw 拉取指定年份的中国节假日。
/// 数据格式：{ days: [{date, name, isOffDay}, ...] }
/// 失败返回 None。
pub async fn fetch_cn_holidays_remote(year: i32) -> Option<Vec<(String, String, bool)>> {
    let url = format!("https://raw.githubusercontent.com/NateScarlet/holiday-cn/master/{}.json", year);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()?;
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() { return None; }
    let text = resp.text().await.ok()?;
    let parsed: HolidayCnResponse = serde_json::from_str(&text).ok()?;
    let mut out = Vec::new();
    for d in parsed.days {
        out.push((d.date, d.name, d.is_off_day));
    }
    Some(out)
}

#[derive(Debug, Deserialize)]
struct HolidayCnDay {
    date: String,
    name: String,
    #[serde(rename = "isOffDay")]
    is_off_day: bool,
}

#[derive(Debug, Deserialize)]
struct HolidayCnResponse {
    days: Vec<HolidayCnDay>,
}


/// 获取本地日期的 YYYY-MM-DD 字符串
pub fn today_local_date_string() -> String {
    let now = chrono::Local::now();
    format!("{:04}-{:02}-{:02}", now.year(), now.month() as u32, now.day())
}
