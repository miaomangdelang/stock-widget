mod commands;
mod db;
mod holiday_data;
mod error;
mod models;
mod market_hours;
mod provider;

use commands::{
    close_window, fetch_quotes, minimize_window, open_settings_window, setting_get, setting_set,
    toggle_always_on_top, toggle_maximize_window, watch_add, watch_list, watch_remove,
    watch_rename, watch_reorder, get_always_on_top, show_and_bring_to_front,
};
use tauri::Manager;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::tray::MouseButton;
use tauri::tray::MouseButtonState;
use tauri::WindowEvent;
use chrono::Datelike;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
       .setup(|app| {
         let state = commands::make_state(&app);
         let state_clone = state.db.clone();
         app.manage(state);

          // 启动时还原 always_on_top 设置
          if let Some(main) = app.get_webview_window("main") {
              if let Some(state) = app.try_state::<commands::AppState>() {
                  if let Ok(Some(v)) = state.db.get_setting("always_on_top") {
                      let _ = main.set_always_on_top(v == "true");
                  }
              }
          }

          // 启动时还原上次的窗口位置 + 大小
          if let Some(main) = app.get_webview_window("main") {
              if let Some(state) = app.try_state::<commands::AppState>() {
                  let x = state.db.get_setting("window_x").ok().flatten();
                  let y = state.db.get_setting("window_y").ok().flatten();
                  let w = state.db.get_setting("window_width").ok().flatten();
                  let h = state.db.get_setting("window_height").ok().flatten();
                  if let (Some(w), Some(h)) = (w.as_deref(), h.as_deref()) {
                      if let (Ok(ww), Ok(hh)) = (w.parse::<u32>(), h.parse::<u32>()) {
                          let _ = main.set_size(tauri::PhysicalSize::new(ww, hh));
                      }
                  }
                  if let (Some(x), Some(y)) = (x.as_deref(), y.as_deref()) {
                      if let (Ok(xx), Ok(yy)) = (x.parse::<i32>(), y.parse::<i32>()) {
                          let _ = main.set_position(tauri::PhysicalPosition::new(xx, yy));
                      }
                  }
              }
          }

          // 监听窗口移动 + 调整大小,持久化到 settings(防抖 300ms,避免拖动期间每帧写 DB)
          if let Some(main) = app.get_webview_window("main") {
              let app_handle_for_event = app.handle().clone();
              let last_write = std::sync::Arc::new(std::sync::Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(60)));
              main.on_window_event(move |event| {
                  if !matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) { return; }
                  let now = std::time::Instant::now();
                  {
                      let mut last = last_write.lock().unwrap();
                      if now.duration_since(*last) < std::time::Duration::from_millis(300) { return; }
                      *last = now;
                  }
                  let app_handle2 = app_handle_for_event.clone();
                  tauri::async_runtime::spawn(async move {
                      // 再等 300ms 让拖动结束,期间如果再有事件会重置 last_write 但仍会进到这里 — 用 Arc 引用计数取消旧任务不必要
                      tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                      let main_w = match app_handle2.get_webview_window("main") { Some(w) => w, None => return };
                      let db = match app_handle2.try_state::<commands::AppState>() { Some(s) => s.db.clone(), None => return };
                      let scale = main_w.scale_factor().unwrap_or(1.0);
                      if let Ok(size) = main_w.outer_size() {
                          let phys_w = (size.width as f64 / scale) as u32;
                          let phys_h = (size.height as f64 / scale) as u32;
                          let _ = db.set_setting("window_width", &phys_w.to_string());
                          let _ = db.set_setting("window_height", &phys_h.to_string());
                      }
                      if let Ok(pos) = main_w.outer_position() {
                          let _ = db.set_setting("window_x", &pos.x.to_string());
                          let _ = db.set_setting("window_y", &pos.y.to_string());
                      }
                  });
              });
          }

          // 后台异步：拉取 CN/HK/US 节假日（用于判断开盘时间）
            tauri::async_runtime::spawn(async move {
                use crate::holiday_data::*;
                let now = chrono::Local::now();
                let year_now = now.year();
                for year in [year_now - 1, year_now, year_now + 1] {
                    // 1) CN 远端拉取：成功则覆盖；失败则保留 DB 里已有的旧数据
                    match fetch_cn_holidays_remote(year).await {
                        Some(items) => {
                            let _ = state_clone.holiday_replace_region("CN", &items);
                        }
                        None => {
                            // 拉取失败：DB 已有数据则保留；首次安装（DB 空）才用内置 fallback
                            let existing = state_clone.holiday_count("CN").unwrap_or(0);
                            if existing == 0 {
                                let builtin = builtin_holidays(year);
                                if !builtin.is_empty() {
                                    let _ = state_clone.holiday_replace_region("CN", &builtin);
                                }
                            }
                        }
                    }
                    // HK / US：内置数据稳定。DB 已有则保留（避免覆盖已校对的版本），
                    // 仅首次安装（DB 空）才写入。
                    for (region_name, items) in [("HK", builtin_hk_holidays(year)), ("US", builtin_us_holidays(year))] {
                        if items.is_empty() { continue; }
                        let existing = state_clone.holiday_count(region_name).unwrap_or(0);
                        if existing == 0 {
                            let _ = state_clone.holiday_replace_region(region_name, &items);
                        }
                    }
                }
            });

            // 托盘
            let show_settings = MenuItem::with_id(app, "show_settings", "设置 / 管理自选股", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_settings, &sep, &quit])?;

            let _tray = TrayIconBuilder::with_id("main-tray")
                .tooltip("Stock Widget")
                .icon({
                    let from_bundle = app.default_window_icon().cloned();
                    let icon = match from_bundle {
                        Some(i) => i,
                        None => {
                            // bundle.icon 为空时,从源码目录直接加载 icon.ico
                            let candidates = [
                                std::path::Path::new("icons/icon.ico"),
                                std::path::Path::new("icons/icon.png"),
                            ];
                            let mut loaded: Option<tauri::image::Image<'static>> = None;
                            for p in candidates.iter() {
                                if let Ok(bytes) = std::fs::read(p) {
                                    if let Ok(img) = tauri::image::Image::from_bytes(&bytes) {
                                        loaded = Some(img);
                                        break;
                                    }
                                }
                            }
                            loaded.unwrap_or_else(|| tauri::image::Image::new_owned(vec![0u8; 4], 1, 1))
                        }
                    };
                    icon
                })
                .menu(&menu)
                .on_tray_icon_event(|tray, event| {
                    use tauri::tray::TrayIconEvent;
                    if let TrayIconEvent::Click { button, button_state: MouseButtonState::Up, .. } = event {
                        if button == MouseButton::Left {
                            // 左键单击托盘:显示 + 置顶 + 聚焦窗口(找不到窗口时的兑底)
                            let _ = commands::show_and_bring_to_front(tray.app_handle().clone());
                        }
                    }
                })
                .on_menu_event(|app, event| {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        match event.id().as_ref() {
                            "show_settings" => {
                                let _ = commands::open_settings_window(app_handle).await;
                            }
                            "quit" => {
                                app_handle.exit(0);
                            }
                            _ => {}
                        }
                    });
                })
                .build(app)?;

            // 自检：传 --test-open-settings 启动时直接调用一次 open_settings_window 看是否成功
            if std::env::args().any(|a| a == "--test-open-settings") {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    match commands::open_settings_window(app_handle).await {
                        Ok(()) => {
                            println!("[TEST] open_settings_window ok");
                            std::process::exit(0);
                        }
                        Err(e) => {
                            eprintln!("[TEST] open_settings_window failed: {}", e);
                            std::process::exit(2);
                        }
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            watch_list,
            watch_add,
            watch_remove,
            watch_rename,
            watch_reorder,
            setting_get,
            setting_set,
            fetch_quotes,
            open_settings_window,
            minimize_window,
            toggle_maximize_window,
            toggle_always_on_top,
            get_always_on_top,
            show_and_bring_to_front,
            close_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
