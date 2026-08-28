import { useEffect, useState, useRef } from "react";
import { api, Quote, WatchItem } from "../api";

function isClosed(q: any) {
  if (!q || !q.quote_time) return false;
  const t = q.quote_time.trim();
  if (t.length < 14) return false;
  const y = +t.slice(0, 4);
  const mo = +t.slice(4, 6) - 1;
  const d = +t.slice(6, 8);
  const h = +t.slice(8, 10);
  const mi = +t.slice(10, 12);
  const s = +t.slice(12, 14);
  const quoteDt = new Date(y, mo, d, h, mi, s);
  return Date.now() - quoteDt.getTime() > 10 * 60 * 1000;
}

function pad(n: number) { return n < 10 ? "0" + n : String(n); }
function hhmmss(d: Date) {
  return pad(d.getHours()) + ":" + pad(d.getMinutes()) + ":" + pad(d.getSeconds());
}

// 前端版本的"任一市场是否开盘"判断,避免定时器在闭市时段盲调后端拉取
// 注:节假日需后端判断,这里只做时段的快速过滤;有自选股时一律允许拉(后端会做完整判断)
type Market = "SH" | "SZ" | "HK" | "US";
const TRADING_WINDOWS: Record<Market, Array<[number, number, number, number]>> = {
  SH: [[9, 30, 11, 30], [13, 0, 15, 0]],
  SZ: [[9, 30, 11, 30], [13, 0, 15, 0]],
  HK: [[9, 30, 12, 0], [13, 0, 16, 0]],
  US: [[21, 30, 23, 59], [0, 0, 4, 30]],
};
function marketOpenAt(m: Market, t: Date): boolean {
  const wd = t.getDay();
  if (m === "US") {
    if (wd === 6) return false; // Sat
    if (wd === 0) {
      // Sun: 21:30 起算到周一凌晨 4:30
      const start = 21 * 60 + 30;
      const cur = t.getHours() * 60 + t.getMinutes();
      const endMon = 4 * 60 + 30;
      return cur >= start || cur <= endMon;
    }
  } else {
    if (wd === 0 || wd === 6) return false;
  }
  const cur = t.getHours() * 60 + t.getMinutes();
  for (const [sh, sm, eh, em] of TRADING_WINDOWS[m]) {
    const s = sh * 60 + sm, e = eh * 60 + em;
    if (cur >= s && cur <= e) return true;
  }
  return false;
}
function isAnyWatchedMarketOpen(items: WatchItem[], t: Date): boolean {
  const markets = new Set<Market>();
  for (const item of items) {
    if (item.market in TRADING_WINDOWS) {
      markets.add(item.market as Market);
    }
  }
  return Array.from(markets).some((m) => marketOpenAt(m, t));
}

function isFreshQuote(q: Quote): boolean {
  return q.status === "fresh" && typeof q.price === "number" && Number.isFinite(q.price);
}

export default function FloatingWindow() {
  const [items, setItems] = useState<WatchItem[]>([]);
  const [quotes, setQuotes] = useState<Map<string, any>>(new Map());
  const [refreshSec, setRefreshSec] = useState<number>(30);
  const [opacity, setOpacity] = useState<number>(0.85);
  const [source, setSource] = useState<string>("tencent");
  const [lastFetchedAt, setLastFetchedAt] = useState<Date | null>(null);
  const [now, setNow] = useState<Date>(new Date());
  const [pinned, setPinned] = useState<boolean>(false);
  const timerRef = useRef<number | null>(null);
  const tickRef = useRef<number | null>(null);

  const load = async () => {
    try {
      const list = await api.watchList();
      setItems(list);
      // 闭市时段跳过拉取:定时器调到了也不调后端,只在 footer 显示「非开盘」。
      // force=true 路径仍然能拉(强制刷新按钮 / F5)。
      // 必须只检查实际自选股所属市场,避免港股/美股开盘误触发 A 股午休刷新。
      if (list.length > 0 && !isAnyWatchedMarketOpen(list, new Date())) {
        return;
      }
      const qs = await api.fetchQuotes();
      const m = new Map<string, Quote>();
      qs.forEach((q) => m.set(q.market + ":" + q.symbol, q));
      setQuotes(m);
      // 只有真实的、带有效价格的实时行情才更新 updated。
      // 闭市/网络失败时返回的缓存或错误占位不会把时间伪装成刚刚更新。
      const live = qs
        .filter(isFreshQuote)
        .map((q) => new Date(q.fetched_at))
        .filter((d) => !Number.isNaN(d.getTime()));
      if (live.length > 0) {
        setLastFetchedAt(new Date(Math.max(...live.map((d) => d.getTime()))));
      }
    } catch (e: any) {
      console.error("load error", e);
    }
  };

  useEffect(() => {
    (async () => {
      const ri = await api.settingGet("refresh_interval_seconds");
      const op = await api.settingGet("opacity");
      const src = await api.settingGet("quote_source");
      if (ri) setRefreshSec(Math.max(5, Math.min(300, parseInt(ri, 10) || 30)));
      if (op) setOpacity(Math.max(0.3, Math.min(1, parseFloat(op) || 0.85)));
      if (src) setSource(src);
      try {
        const aot = await api.getAlwaysOnTop();
        setPinned(aot);
      } catch (_) { /* ignore */ }
      await load();
    })();

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "F2") openSettings();
      if (e.key === "F5") { e.preventDefault(); forceRefresh(); }
    };
    window.addEventListener("keydown", onKeyDown);

    tickRef.current = window.setInterval(() => setNow(new Date()), 1000);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      if (timerRef.current) window.clearInterval(timerRef.current);
      if (tickRef.current) window.clearInterval(tickRef.current);
    };
  }, []);

  useEffect(() => {
    if (timerRef.current) window.clearInterval(timerRef.current);
    timerRef.current = window.setInterval(load, refreshSec * 1000);
    return () => {
      if (timerRef.current) window.clearInterval(timerRef.current);
    };
  }, [refreshSec]);

  const openSettings = async () => {
    try {
      await api.openSettingsWindow();
    } catch (err) {
      console.error("openSettings failed:", err);
      window.alert("打开设置窗口失败：" + String(err));
    }
  };

  const forceRefresh = async () => {
    try {
      const qs = await api.fetchQuotes(true);
      const m = new Map<string, Quote>();
      qs.forEach((q) => m.set(q.market + ":" + q.symbol, q));
      setQuotes(m);
      const live = qs
        .filter(isFreshQuote)
        .map((q) => new Date(q.fetched_at))
        .filter((d) => !Number.isNaN(d.getTime()));
      if (live.length > 0) {
        setLastFetchedAt(new Date(Math.max(...live.map((d) => d.getTime()))));
      }
    } catch (e) { console.error("force refresh failed", e); }
  };

  const allClosed = items.length > 0 && Array.from(quotes.values()).every((q) => q && q.status === "closed");

  const togglePin = async () => {
    try {
      const next = await api.toggleAlwaysOnTop();
      setPinned(next);
    } catch (e) {
      console.error("toggleAlwaysOnTop failed", e);
    }
  };

  return (
    <div
      className="float-window"
      data-tauri-drag-region
      style={{ ["--panel-bg" as any]: "rgba(20, 20, 24, " + opacity + ")" }}
    >
      <div className="float-header" data-tauri-drag-region>
        <span>Stock Widget</span>
        <div className="float-actions" data-tauri-drag-region="false">
          <button onClick={openSettings} title="设置">⚙</button>
          <button
            onClick={togglePin}
            title={pinned ? "取消置顶" : "窗口置顶"}
            className={pinned ? "pin-btn active" : "pin-btn"}
          >
            {pinned ? "📌" : "📍"}
         </button>
          <button onClick={() => api.minimizeWindow()} title="最小化">─</button>
          <button onClick={() => api.toggleMaximizeWindow()} title="最大化/还原">□</button>
          <button onClick={() => api.closeWindow()} title="关闭" className="close-btn">✕</button>
      </div>
    </div>
      <div className="quote-list" data-tauri-drag-region="false">
        {items.length === 0 && <div className="empty">请在设置中添加自选股</div>}
        {items.map((w) => {
          const key = w.market + ":" + w.symbol;
          const q = quotes.get(key);
          const pct = q && q.change_pct != null ? q.change_pct : 0;
          const status = q ? q.status : "loading";
          let cls = "quote-row";
          if (status === "error" || status === "invalid_symbol") cls += " error";
          else if (status === "unsupported") cls += " error";
          else if (pct > 0) cls += " up";
          else if (pct < 0) cls += " down";
          const name = (w.display_name || (q && q.name) || w.symbol);
          const price = q && q.price != null ? q.price.toFixed(2) : "--";
          const pctStr = q && q.change_pct != null ? (q.change_pct >= 0 ? "+" : "") + q.change_pct.toFixed(2) + "%" : "--";
          const closed = isClosed(q);
          return (
            <div key={key} className={cls}>
              <span className="name">
                {name}
                {closed && <span className="closed-tag">已收盘</span>}
            </span>
              <span className="price">{price}</span>
              <span className="pct">{pctStr}</span>
          </div>
          );
        })}
    </div>
      <div className="float-footer" data-tauri-drag-region>
        <small>
          src: {source} | refresh: {refreshSec}s
          {lastFetchedAt && (<> | updated: {hhmmss(lastFetchedAt)}</>)}
          {" | now: " + hhmmss(now)}
     </small>
        {allClosed && (
          <button className="force-btn" onClick={forceRefresh} title="强制刷新 (F5)">
            🔄 非开盘 · 强制刷新
       </button>
        )}
  </div>
  </div>
  );
}
