import FloatingWindow from "./pages/FloatingWindow";
import SettingsWindow from "./pages/SettingsWindow";

export default function App() {
  // 用 URL 查询参数判断，因为在懒创建模式下 settings 窗口的 label
  // 由 new WebviewWindow 时传入，但 React 挂载稳定，直接用 query 更可靠
  const params = new URLSearchParams(window.location.search);
  if (params.get("window") === "settings") {
    return <SettingsWindow />;
  }
  return <FloatingWindow />;
}
