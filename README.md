# Stock Widget

Windows 桌面股票行情悬浮窗，Tauri 2 + React + TypeScript + SQLite。

## 功能

- 半透明置顶悬浮窗，拖动改变位置
- 自选股实时行情（价格 / 涨跌幅，红涨绿跌）
- 支持腾讯 / 新浪两个行情源，运行时切换
- 自选股增删改查 + 排序
- 刷新间隔、透明度、鼠标穿透、开机自启动可配置
- 系统托盘右键菜单
- 数据存于 SQLite（Tauri 应用数据目录）

## 构建

前置：Node 22+、Rust 1.75+、Windows 上装 Visual Studio Build Tools 的 Desktop C++ 工作负载。

```powershell
npm install
npx tauri build --no-bundle
```

产物：`src-tauri/target/release/stock-widget.exe`（约 6.2 MB）。

如要打包 MSI：去掉 `--no-bundle`，会自动下载 WiX 工具。

## 开发

```powershell
npm run tauri dev
```

## 数据源

| 源 | 接口 | 备注 |
|---|---|---|
| 腾讯 | `https://qt.gtimg.cn/q=` | GBK 编码 |
| 新浪 | `https://hq.sinajs.cn/list=` | 需要 Referer: `https://finance.sina.com.cn`；GBK 编码 |

股票代码内部用 `(market, symbol)` 二元组存储，由各数据源适配器把内部代码翻译成子源期望的格式（例：US/AAPL → 腾讯 `usAAPL`，新浪 `gb_aapl`）。

## 数据库

`watchlist` （自选股）+ `settings` （配置）+ `quotes_cache` （行情缓存）。

数据库路径：Tauri 应用数据目录（`%APPDATA%/com.stockwidget.app/stock-widget.db`）。

## 需求文档

见 [docs/requirements.md](docs/requirements.md)。
