import { Fragment, useEffect, useState } from "react";
import { api, formatQuotePrice, Quote } from "../api";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

const MARKETS = [
  { value: "SH", label: "上海" },
  { value: "SZ", label: "深圳" },
  { value: "HK", label: "香港" },
  { value: "US", label: "美国" },
];

export default function SettingsWindow() {
  const [items, setItems] = useState<any[]>([]);
  const [market, setMarket] = useState<string>("SH");
  const [symbol, setSymbol] = useState<string>("");
  const [displayName, setDisplayName] = useState<string>("");
  const [quoteSource, setQuoteSource] = useState<string>("tencent");
  const [refreshInterval, setRefreshInterval] = useState<string>("30");
  const [opacity, setOpacity] = useState<string>("0.85");
  const [mousePassthrough, setMousePassthrough] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const [saving, setSaving] = useState<boolean>(false);
  const [message, setMessage] = useState<string | null>(null);
  const [testingId, setTestingId] = useState<number | null>(null);
  const [testResults, setTestResults] = useState<Record<number, Quote>>({});

  const reload = async () => {
    const list = await api.watchList();
    setItems(list);
    const qs = await api.settingGet("quote_source");
    const ri = await api.settingGet("refresh_interval_seconds");
    const op = await api.settingGet("opacity");
    const mp = await api.settingGet("mouse_passthrough");
    const as = await api.settingGet("autostart");
    if (qs) setQuoteSource(qs);
    if (ri) setRefreshInterval(ri);
    if (op) setOpacity(op);
    if (mp) setMousePassthrough(mp === "true");
    if (as) setAutostart(as === "true");
  };

  useEffect(() => {
    reload();
  }, []);

  const showMsg = (txt: string) => {
    setMessage(txt);
    window.setTimeout(() => setMessage(null), 2500);
  };

  const add = async () => {
    if (!symbol.trim()) {
      showMsg("请输入代码");
      return;
    }
    try {
      await api.watchAdd(market, symbol.trim().toUpperCase(), displayName.trim() || undefined);
      setSymbol("");
      setDisplayName("");
      await reload();
      showMsg("已添加");
    } catch (e) {
      showMsg(String(e && e.toString ? e.toString() : e));
    }
  };

  const remove = async (id: number) => {
    if (!window.confirm("确定删除吗？")) return;
    await api.watchRemove(id);
    await reload();
  };

  const moveUp = async (id: number) => {
    const idx = items.findIndex((i) => i.id === id);
    if (idx <= 0) return;
    const next = items.slice();
    const a = next[idx - 1]; next[idx - 1] = next[idx]; next[idx] = a;
    await api.watchReorder(next.map((i) => i.id));
    await reload();
  };

  const moveDown = async (id: number) => {
    const idx = items.findIndex((i) => i.id === id);
    if (idx < 0 || idx >= items.length - 1) return;
    const next = items.slice();
    const a = next[idx]; next[idx] = next[idx + 1]; next[idx + 1] = a;
    await api.watchReorder(next.map((i) => i.id));
    await reload();
  };

  const save = async () => {
    setSaving(true);
    try {
      const ri = parseInt(refreshInterval, 10);
      const safeRi = Number.isFinite(ri) ? Math.max(5, Math.min(300, ri)) : 30;
      const op = parseFloat(opacity);
      const safeOp = Number.isFinite(op) ? Math.max(0.3, Math.min(1, op)) : 0.85;
      await api.settingSet("quote_source", quoteSource);
      await api.settingSet("refresh_interval_seconds", String(safeRi));
      await api.settingSet("opacity", String(safeOp));
      await api.settingSet("mouse_passthrough", mousePassthrough ? "true" : "false");
      await api.settingSet("autostart", autostart ? "true" : "false");
      showMsg("已保存");
    } finally {
      setSaving(false);
    }
  };

  const close = async () => {
    const w = getCurrentWebviewWindow();
    await w.hide();
  };

  const testOne = async (it: any) => {
    setTestingId(it.id);
    try {
      const all = await api.fetchQuotes();
      const found = all.find((q) => q.market === it.market && q.symbol === it.symbol);
      if (found) {
        setTestResults((prev) => Object.assign({}, prev, { [it.id]: found }));
        showMsg(it.market + ":" + it.symbol + " → " + found.status + " | " + (found.name || "—") + " | " + formatQuotePrice(found, "—") + " | " + (found.change_pct || "—") + "%");
      } else {
        showMsg("未返回数据，可能代码格式不支持");
      }
    } catch (e) {
      showMsg("测试失败: " + String(e && e.toString ? e.toString() : e));
    } finally {
      setTestingId(null);
    }
  };

  const testCurrentSource = async () => {
    try {
      const all = await api.fetchQuotes();
      if (all.length === 0) {
        showMsg("没有自选股，先添加几只再测试");
        return;
      }
      const ok = all.filter((q) => q.status === "fresh");
      const fail = all.filter((q) => q.status !== "fresh");
      showMsg(quoteSource + ": " + ok.length + " 只成功 / " + fail.length + " 只失败（" + (fail.map((f) => f.market + ":" + f.symbol + "=" + f.status).join(", ") || "无") + "）");
    } catch (e) {
      showMsg("测试失败: " + String(e && e.toString ? e.toString() : e));
    }
  };

  return (
    <div className="settings-window">
      <header className="settings-header">
        <h1>Stock Widget 设置</h1>
        <button onClick={close}>关闭</button>
    </header>

      <section className="card">
        <h2>添加自选股</h2>
        <div className="form-row">
          <select value={market} onChange={(e) => setMarket(e.target.value)}>
            {MARKETS.map((m) => (
             <option key={m.value} value={m.value}>{m.label}</option>
            ))}
        </select>
          <input
            placeholder="代码，如 600519"
            value={symbol}
            onChange={(e) => setSymbol(e.target.value)}
          />
          <input
            placeholder="备注名（可选）"
            value={displayName}
            onChange={(e) => setDisplayName(e.target.value)}
          />
          <button onClick={add}>添加</button>
      </div>
    </section>

      <section className="card">
        <h2>自选股列表</h2>
        <div className="form-row">
          <button onClick={testCurrentSource}>测试当前数据源</button>
          <span className="hint">立即拉一次所有自选股验证网络/代码</span>
      </div>
        <table className="watch-table">
          <thead>
            <tr>
              <th>市场</th>
              <th>代码</th>
              <th>备注</th>
              <th>操作</th>
          </tr>
        </thead>
          <tbody>
            {items.map((it) => {
              const tr = testResults[it.id];
              const isTesting = testingId === it.id;
              const idx = items.findIndex((x) => x.id === it.id);
              return (
                <Fragment key={it.id}>
                  <tr>
                    <td>{it.market}</td>
                    <td>{it.symbol}</td>
                    <td>{it.display_name || "—"}</td>
                    <td>
                      <button onClick={() => testOne(it)} disabled={isTesting}>
                        {isTesting ? "测试中..." : "测试"}
                    </button>
                      <button onClick={() => moveUp(it.id)} disabled={idx <= 0}>↑</button>
                      <button onClick={() => moveDown(it.id)} disabled={idx >= items.length - 1}>↓</button>
                      <button onClick={() => remove(it.id)}>删除</button>
                  </td>
                </tr>
                  {tr && (
                    <tr className="test-result-row">
                      <td colSpan={4} className="test-result">
                       <span className={"status-tag status-" + tr.status}>{tr.status}</span>
                        {" 名称 "}{tr.name || "—"}
                        {" · 现价 "}{formatQuotePrice(tr, "—")}
                        {" · 涨跌 "}{tr.change != null ? (tr.change >= 0 ? "+" : "") + tr.change.toFixed(2) : "—"}
                        {" · 涨跌幅 "}{tr.change_pct != null ? (tr.change_pct >= 0 ? "+" : "") + tr.change_pct.toFixed(2) + "%" : "—"}
                        {" · 时间 "}{tr.quote_time || "—"}
                        {" · 源 "}{tr.source}
                    </td>
                  </tr>
                  )}
              </Fragment>
              );
            })}
        </tbody>
      </table>
        {items.length === 0 && <p className="empty">暂无自选股</p>}
    </section>

      <section className="card">
        <h2>数据源与刷新</h2>
        <div className="form-row">
          <label>
            <input
              type="radio"
              name="quote_source"
              value="tencent"
              checked={quoteSource === "tencent"}
              onChange={() => setQuoteSource("tencent")}
            />
            腾讯财经
        </label>
          <label>
            <input
              type="radio"
              name="quote_source"
              value="sina"
              checked={quoteSource === "sina"}
              onChange={() => setQuoteSource("sina")}
            />
            新浪财经
        </label>
      </div>
        <div className="form-row">
          <label>
            刷新间隔（秒）：
            <input
              type="number"
              min={5}
              max={300}
              value={refreshInterval}
              onChange={(e) => setRefreshInterval(e.target.value)}
            />
        </label>
      </div>
        <div className="form-row">
          <label>
            透明度：
            <input
              type="range"
              min={0.3}
              max={1}
              step={0.05}
              value={opacity}
              onChange={(e) => setOpacity(e.target.value)}
            />
            <span>{Math.round(parseFloat(opacity || "0.85") * 100)}%</span>
        </label>
      </div>
        <div className="form-row">
          <label>
            <input
              type="checkbox"
              checked={mousePassthrough}
              onChange={(e) => setMousePassthrough(e.target.checked)}
            />
            鼠标穿透（锁定）
        </label>
      </div>
        <div className="form-row">
          <label>
            <input
              type="checkbox"
              checked={autostart}
              onChange={(e) => setAutostart(e.target.checked)}
            />
            开机自启动
        </label>
      </div>
    </section>

      <footer className="settings-footer">
        {message && <span className="msg">{message}</span>}
        <button onClick={save} disabled={saving}>
          {saving ? "保存中..." : "保存"}
      </button>
    </footer>
  </div>
  );
}
