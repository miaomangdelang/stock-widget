use std::path::PathBuf;

use parking_lot::Mutex;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

use crate::db::Db;
use crate::error::AppError;
use crate::models::{Instrument, Market, Quote, WatchItem};
use crate::models::QuoteStatus;
use crate::provider::sina::SinaProvider;
use crate::provider::tencent::TencentProvider;
use crate::provider::QuoteProvider;

pub struct AppState {
    pub db: Db,
    pub music: Mutex<Option<String>>, // 占位：保留扩展位置
}

pub fn make_state(app: &tauri::App) -> AppState {
    let dir: PathBuf = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let primary = dir.join("stock-widget.db");
    let db = Db::open(primary.clone()).unwrap_or_else(|_| {
        eprintln!("[db] primary path {:?} failed, falling back to workspace", primary);
        Db::open(PathBuf::from("D:/workspace/stock-widget/data.db")).expect("fallback db open failed")
    });
    AppState {
        db,
        music: Mutex::new(None),
    }
}

#[tauri::command]
pub fn watch_list(state: tauri::State<'_, AppState>) -> Result<Vec<WatchItem>, AppError> {
    state.db.list_watch()
}

#[tauri::command]
pub fn watch_add(
    state: tauri::State<'_, AppState>,
    market: String,
    symbol: String,
    display_name: Option<String>,
) -> Result<i64, AppError> {
    if Market::from_str(&market).is_none() {
        return Err(AppError::InvalidInput(format!("unknown market: {}", market)));
    }
    let s = symbol.trim();
    if s.is_empty() || s.len() > 12 {
        return Err(AppError::InvalidInput("symbol invalid".into()));
    }
    let count = state.db.list_watch()?.len();
    if count >= 50 {
        return Err(AppError::InvalidInput(
            "自选股已达上限 50 只，请先删除部分".into(),
        ));
    }
    state.db.add_watch(&market, s, display_name)
}

#[tauri::command]
pub fn watch_remove(state: tauri::State<'_, AppState>, id: i64) -> Result<(), AppError> {
    state.db.remove_watch(id)
}

#[tauri::command]
pub fn watch_rename(
    state: tauri::State<'_, AppState>,
    id: i64,
    display_name: Option<String>,
) -> Result<(), AppError> {
    state.db.update_watch_name(id, display_name)
}

#[tauri::command]
pub fn watch_reorder(state: tauri::State<'_, AppState>, ids: Vec<i64>) -> Result<(), AppError> {
    state.db.reorder_watch(ids)
}

#[tauri::command]
pub fn setting_get(state: tauri::State<'_, AppState>, key: String) -> Result<Option<String>, AppError> {
    state.db.get_setting(&key)
}

#[tauri::command]
pub fn setting_set(state: tauri::State<'_, AppState>, key: String, value: String) -> Result<(), AppError> {
    state.db.set_setting(&key, &value)
}

#[tauri::command]
pub async fn open_settings_window(app: tauri::AppHandle) -> Result<(), AppError> {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let _w = WebviewWindowBuilder::new(
        &app,
        "settings",
        WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("Stock Widget Settings")
    .inner_size(560.0, 640.0)
    .resizable(true)
    .decorations(true)
    .transparent(false)
    .always_on_top(false)
    .skip_taskbar(false)
    .visible(true)
    .focused(true)
    .build()
    .map_err(|e| AppError::Parse(e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub fn minimize_window(app: tauri::AppHandle) -> Result<(), AppError> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
    Ok(())
}

#[tauri::command]
pub async fn toggle_maximize_window(app: tauri::AppHandle) -> Result<(), AppError> {
    if let Some(w) = app.get_webview_window("main") {
        let is_max = w.is_maximized().unwrap_or(false);
        if is_max {
            let _ = w.unmaximize();
        } else {
            let _ = w.maximize();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn get_always_on_top(app: tauri::AppHandle) -> Result<bool, AppError> {
    if let Some(w) = app.get_webview_window("main") {
        return Ok(w.is_always_on_top().unwrap_or(false));
    }
    Ok(false)
}

#[tauri::command]
pub fn toggle_always_on_top(app: tauri::AppHandle) -> Result<bool, AppError> {
    if let Some(w) = app.get_webview_window("main") {
        let cur = w.is_always_on_top().unwrap_or(false);
        let next = !cur;
        let _ = w.set_always_on_top(next);
        // 同步持久化,重启后保持
        if let Some(state) = app.try_state::<AppState>() {
            let _ = state.db.set_setting("always_on_top", if next { "true" } else { "false" });
        }
        return Ok(next);
    }
    Ok(false)
}

/// 托盘左键点击 / 任何「找不到窗口」场景的兜底:
/// 显示 + 取消最小化 + 临时置顶一下再还原 + 聚焦。
/// 不持久化,不修改 always_on_top 设置,不向前端发事件。
#[tauri::command]
pub fn show_and_bring_to_front(app: tauri::AppHandle) -> Result<bool, AppError> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        // 临时置顶,绕过 Windows 焦点保护(DWM 会拦截普通的 set_focus),
        // 然后立刻还原成原有状态,这样不会留下副作用。
        let _ = w.set_always_on_top(true);
        let was_pinned = app
            .try_state::<AppState>()
            .and_then(|s| s.db.get_setting("always_on_top").ok().flatten())
            .map(|v| v == "true")
            .unwrap_or(false);
        let _ = w.set_always_on_top(was_pinned);
        let _ = w.set_focus();
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
pub fn close_window(app: tauri::AppHandle) -> Result<(), AppError> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.close();
    }
    Ok(())
}

#[tauri::command]
pub async fn fetch_quotes(
    state: tauri::State<'_, AppState>,
    force: Option<bool>,
) -> Result<Vec<Quote>, AppError> {
    let force = force.unwrap_or(false);
    fetch_quotes_with_retry(state.inner(), 3, force).await
}

async fn fetch_quotes_with_retry(
    state: &AppState,
    retries: u32,
    force: bool,
) -> Result<Vec<Quote>, AppError> {
    let items = state.db.list_watch()?;
    let instruments: Vec<Instrument> = items
        .iter()
        .filter_map(|w| {
            Market::from_str(&w.market).map(|m| Instrument {
                market: m,
                symbol: w.symbol.clone(),
                display_name: w.display_name.clone(),
            })
        })
        .collect();
    if instruments.is_empty() {
        return Ok(vec![]);
    }
    // 非开盘时间跳过拉取(force=true 绕过);不返回空 Closed 报价,而是回退到缓存里的上一次成功数据
    if !force {
        let now = chrono::Local::now();
        let today = now.date_naive();
        let now_time = now.time();
        let mut any_open = false;
        let mut seen: std::collections::HashSet<Market> = std::collections::HashSet::new();
        for inst in &instruments {
            if !seen.insert(inst.market) { continue; }
            let region = crate::market_hours::holiday_region_of(inst.market);
            let date_str = today.format("%Y-%m-%d").to_string();
            let off_opt = state.db.holiday_is_off(region, &date_str).ok().flatten();
            let is_open = crate::market_hours::is_market_open(inst.market, today, now_time, off_opt);
            if is_open { any_open = true; break; }
        }
        if !any_open {
            eprintln!("[fetch_quotes] all markets closed (force={}), falling back to cache for {} instruments", force, instruments.len());
            return Ok(fallback_or_empty(state, &instruments, "<closed>", QuoteStatus::Closed));
        }
    }
    let provider = current_provider_state(state);
    let mut last_err: Option<AppError> = None;
    for attempt in 0..retries {
        match provider.fetch_quotes(&instruments).await {
            Ok(quotes) => {
                // 行情源有时会返回 HTTP 200,但某只股票解析失败。
                // 不能把这种 price=null 的结果写入缓存,否则下一轮会把正常价格覆盖成空。
                return Ok(merge_live_quotes_with_cache(state, &instruments, quotes));
            }
            Err(e) => {
                last_err = Some(e);
                if attempt + 1 < retries {
                    let backoff = std::time::Duration::from_millis(500 * (1 << attempt));
                    tokio::time::sleep(backoff).await;
                }
            }
        }
    }
    // 拉取失败:回退到缓存里上一次成功的数据,而不是返回 Err 让前端丢失显示
    eprintln!("[fetch_quotes] provider failed after {} retries: {:?}, falling back to cache", retries, last_err);
    Ok(fallback_or_empty(state, &instruments, "<error>", QuoteStatus::Error))
}

fn is_valid_live_quote(q: &Quote) -> bool {
    q.status == QuoteStatus::Fresh
        && q.price.map(|price| price.is_finite()).unwrap_or(false)
}

/// 合并行情源返回结果和上一次有效缓存:
/// - 有效实时行情:返回并写入缓存
/// - 单只股票解析失败:保留该股票上一次有效缓存
/// - 从未成功过:才返回空占位
fn merge_live_quotes_with_cache(
    state: &AppState,
    instruments: &[Instrument],
    quotes: Vec<Quote>,
) -> Vec<Quote> {
    let mut by_key: std::collections::HashMap<String, Quote> = quotes
        .into_iter()
        .map(|q| (q.market.as_str().to_string() + ":" + &q.symbol, q))
        .collect();
    let mut out = Vec::with_capacity(instruments.len());

    for inst in instruments {
        let key = inst.key();
        if let Some(q) = by_key.remove(&key) {
            if is_valid_live_quote(&q) {
                if let Ok(payload) = serde_json::to_string(&q) {
                    let _ = state.db.quote_cache_put(q.market.as_str(), &q.symbol, &payload);
                }
                out.push(q);
                continue;
            }
        }

        if let Ok(Some(mut cached)) = state.db.quote_cache_get(inst.market.as_str(), &inst.symbol) {
            cached.status = QuoteStatus::Error;
            cached.source = "<cache>".to_string();
            out.push(cached);
        } else {
            out.push(Quote::error(inst, "<error>", QuoteStatus::Error));
        }
    }
    out
}

/// 兑底逻辑:每个 instrument 先尝试从 quotes_cache 读最后一次成功的数据;
/// 读不到才返回 placeholder(用于首次运行还没缓存的股票)
fn fallback_or_empty(state: &AppState, instruments: &[Instrument], src: &str, status: QuoteStatus) -> Vec<Quote> {
    let mut out = Vec::with_capacity(instruments.len());
    for inst in instruments {
        match state.db.quote_cache_get(inst.market.as_str(), &inst.symbol) {
            Ok(Some(mut q)) => {
                q.source = src.to_string();
                q.status = status;
                out.push(q);
            }
            _ => {
                let mut q = Quote::error(inst, src, status);
                q.quote_time = None;
                out.push(q);
            }
        }
    }
    out
}

fn current_provider_state(state: &AppState) -> Box<dyn QuoteProvider> {
    let src = state
        .db
        .get_setting("quote_source")
        .ok()
        .flatten()
        .unwrap_or_else(|| "tencent".to_string());
    match src.as_str() {
        "sina" => Box::new(SinaProvider::new()),
        _ => Box::new(TencentProvider::new()),
    }
}
