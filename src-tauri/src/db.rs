use parking_lot::Mutex;
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Arc;

use crate::error::AppError;
use crate::models::{Quote, WatchItem};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: PathBuf) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Db(e.to_string()))?;
        }
        let conn = Connection::open(path).map_err(|e| AppError::Db(e.to_string()))?;
        Self::migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn migrate(conn: &Connection) -> Result<(), AppError> {
        conn.execute_batch(
            r#"
CREATE TABLE IF NOT EXISTS watchlist (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    market TEXT NOT NULL,
    symbol TEXT NOT NULL,
    display_name TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(market, symbol)
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS quotes_cache (
    cache_key TEXT PRIMARY KEY,
    market TEXT NOT NULL,
    symbol TEXT NOT NULL,
    payload TEXT NOT NULL,
    cached_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS holiday_cache (
    region TEXT NOT NULL,
    holiday_date TEXT NOT NULL,
    name TEXT,
    is_off_day INTEGER NOT NULL,
    fetched_at TEXT NOT NULL,
    PRIMARY KEY(region, holiday_date)
);
"#,
        )
        .map_err(|e| AppError::Db(e.to_string()))?;

        // 默认配置
        let defaults = [
            ("refresh_interval_seconds", "30"),
            ("quote_source", "tencent"),
            ("opacity", "0.85"),
            ("mouse_passthrough", "false"),
            ("autostart", "false"),
        ];
        for (k, v) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?, ?)",
                params![k, v],
            )
            .map_err(|e| AppError::Db(e.to_string()))?;
        }
        Ok(())
    }

    pub fn list_watch(&self) -> Result<Vec<WatchItem>, AppError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT id, market, symbol, display_name, sort_order, enabled FROM watchlist ORDER BY sort_order ASC, id ASC")
            .map_err(|e| AppError::Db(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(WatchItem {
                    id: row.get(0)?,
                    market: row.get(1)?,
                    symbol: row.get(2)?,
                    display_name: row.get(3)?,
                    sort_order: row.get(4)?,
                    enabled: row.get(5)?,
                })
            })
            .map_err(|e| AppError::Db(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| AppError::Db(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn add_watch(&self, market: &str, symbol: &str, display_name: Option<String>) -> Result<i64, AppError> {
        let conn = self.conn.lock();
        let now = chrono::Local::now().to_rfc3339();
        // next sort_order = max + 1
        let max_order: i64 = conn
            .query_row("SELECT COALESCE(MAX(sort_order), 0) FROM watchlist", [], |r| r.get(0))
            .map_err(|e| AppError::Db(e.to_string()))?;
        conn.execute(
            "INSERT INTO watchlist (market, symbol, display_name, sort_order, enabled, created_at, updated_at) VALUES (?, ?, ?, ?, 1, ?, ?)",
            params![market, symbol, display_name, max_order + 1, now, now],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn remove_watch(&self, id: i64) -> Result<(), AppError> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM watchlist WHERE id = ?", params![id])
            .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn update_watch_name(&self, id: i64, display_name: Option<String>) -> Result<(), AppError> {
        let conn = self.conn.lock();
        let now = chrono::Local::now().to_rfc3339();
        conn.execute(
            "UPDATE watchlist SET display_name = ?, updated_at = ? WHERE id = ?",
            params![display_name, now, id],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn reorder_watch(&self, ids_in_order: Vec<i64>) -> Result<(), AppError> {
        let conn = self.conn.lock();
        let now = chrono::Local::now().to_rfc3339();
        for (idx, id) in ids_in_order.iter().enumerate() {
            conn.execute(
                "UPDATE watchlist SET sort_order = ?, updated_at = ? WHERE id = ?",
                params![idx as i64, now, id],
            )
            .map_err(|e| AppError::Db(e.to_string()))?;
        }
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, AppError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT value FROM settings WHERE key = ?")
            .map_err(|e| AppError::Db(e.to_string()))?;
        let mut rows = stmt
            .query(params![key])
            .map_err(|e| AppError::Db(e.to_string()))?;
        if let Some(row) = rows.next().map_err(|e| AppError::Db(e.to_string()))? {
            let v: String = row.get(0).map_err(|e| AppError::Db(e.to_string()))?;
            return Ok(Some(v));
        }
        Ok(None)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn quote_cache_put(&self, market: &str, symbol: &str, payload_json: &str) -> Result<(), AppError> {
        let conn = self.conn.lock();
        let now = chrono::Local::now().to_rfc3339();
        conn.execute(
            "INSERT INTO quotes_cache (cache_key, market, symbol, payload, cached_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(cache_key) DO UPDATE SET payload = excluded.payload, cached_at = excluded.cached_at",
            params![format!("{}:{}", market, symbol), market, symbol, payload_json, now],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    /// 从缓存里读取上次成功拉取的 Quote(用于非开盘/拉取失败时的兑底)
    pub fn quote_cache_get(&self, market: &str, symbol: &str) -> Result<Option<Quote>, AppError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT payload FROM quotes_cache WHERE market = ?1 AND symbol = ?2 LIMIT 1")
            .map_err(|e| AppError::Db(e.to_string()))?;
        let mut rows = stmt
            .query(params![market, symbol])
            .map_err(|e| AppError::Db(e.to_string()))?;
        if let Some(row) = rows.next().map_err(|e| AppError::Db(e.to_string()))? {
            let payload: String = row.get(0).map_err(|e| AppError::Db(e.to_string()))?;
            match serde_json::from_str::<Quote>(&payload) {
                Ok(q) => Ok(Some(q)),
                Err(e) => {
                    eprintln!("[quote_cache_get] deserialize failed for {}/{}: {}", market, symbol, e);
                    Ok(None)
                }
            }
        } else {
            Ok(None)
        }
    }
    pub fn holiday_replace_region(&self, region: &str, items: &[(String, String, bool)]) -> Result<(), AppError> {
        let mut conn = self.conn.lock();
        let now = chrono::Local::now().to_rfc3339();
        let tx = conn.transaction().map_err(|e| AppError::Db(e.to_string()))?;
        tx.execute("DELETE FROM holiday_cache WHERE region = ?1", params![region])
            .map_err(|e| AppError::Db(e.to_string()))?;
        for (date, name, is_off) in items {
            tx.execute(
                "INSERT INTO holiday_cache (region, holiday_date, name, is_off_day, fetched_at) VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(region, holiday_date) DO UPDATE SET name = excluded.name, is_off_day = excluded.is_off_day, fetched_at = excluded.fetched_at",
                params![region, date, name, *is_off as i64, now],
            )
            .map_err(|e| AppError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn holiday_is_off(&self, region: &str, date: &str) -> Result<Option<bool>, AppError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT is_off_day FROM holiday_cache WHERE region = ?1 AND holiday_date = ?2")
            .map_err(|e| AppError::Db(e.to_string()))?;
        let mut rows = stmt
            .query(params![region, date])
            .map_err(|e| AppError::Db(e.to_string()))?;
        if let Some(row) = rows.next().map_err(|e| AppError::Db(e.to_string()))? {
            let v: i64 = row.get(0).map_err(|e| AppError::Db(e.to_string()))?;
            return Ok(Some(v != 0));
        }
        Ok(None)
    }

    pub fn holiday_count(&self, region: &str) -> Result<i64, AppError> {
        let conn = self.conn.lock();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM holiday_cache WHERE region = ?1", params![region], |r| r.get(0))
            .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Market;
    use std::path::PathBuf;

    fn temp_db_path(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("stock-widget-test-{}-{}.db", name, std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn always_on_top_setting_round_trip() {
        // 模拟用户点击订书针后,后端 toggle_always_on_top 会写入 settings(always_on_top=true)
        // 下次启动时 lib.rs::setup 会读取这个值用于 set_always_on_top
        let path = temp_db_path("aot-roundtrip");
        let db = Db::open(path.clone()).expect("open db");

        // 初始无值
        assert!(db.get_setting("always_on_top").unwrap().is_none());

        // 第一次 toggle:写 true
        db.set_setting("always_on_top", "true").unwrap();
        assert_eq!(db.get_setting("always_on_top").unwrap().as_deref(), Some("true"));

        // 第二次 toggle:覆盖写 false
        db.set_setting("always_on_top", "false").unwrap();
        assert_eq!(db.get_setting("always_on_top").unwrap().as_deref(), Some("false"));

        // 重新打开 DB(模拟重启),值应保留
        drop(db);
        let db2 = Db::open(path.clone()).expect("reopen db");
        assert_eq!(db2.get_setting("always_on_top").unwrap().as_deref(), Some("false"));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn quote_cache_put_get_round_trip() {
        // 验证 fetch 成功后能写入缓存,fetch 失败时能从缓存读回上一次成功的数据
        let path = temp_db_path("cache-roundtrip");
        let db = Db::open(path.clone()).expect("open db");

        assert!(db.quote_cache_get("SH", "688256").unwrap().is_none());

        let q_json = serde_json::json!({
            "market": "SH",
            "symbol": "688256",
            "name": "寒武纪",
            "price": 580.5,
            "price_text": "580.500",
            "change": 15.2,
            "change_pct": 2.69,
            "prev_close": 565.3,
            "currency": "CNY",
            "quote_time": "20260828094000",
            "fetched_at": "2026-08-28T01:40:00+08:00",
            "source": "tencent",
            "status": "fresh"
        }).to_string();
        db.quote_cache_put("SH", "688256", &q_json).unwrap();

        let cached = db.quote_cache_get("SH", "688256").unwrap().expect("must have cached quote");
        assert_eq!(cached.symbol, "688256");
        assert_eq!(cached.market, Market::SH);
        assert_eq!(cached.price, Some(580.5));
        assert_eq!(cached.price_text.as_deref(), Some("580.500"));
        assert_eq!(cached.change_pct, Some(2.69));
        assert_eq!(cached.source, "tencent");

        // 重启后仍可读(兑底要求)
        drop(db);
        let db2 = Db::open(path.clone()).expect("reopen");
        let again = db2.quote_cache_get("SH", "688256").unwrap().expect("persisted");
        assert_eq!(again.price, Some(580.5));
        assert_eq!(again.price_text.as_deref(), Some("580.500"));

        let _ = std::fs::remove_file(&path);
    }
}
