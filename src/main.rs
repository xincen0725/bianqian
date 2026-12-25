// 便签 bianqian — Rust 原生 Win32 实现
// 便携：数据固定放在程序同目录 data\ 下；单实例唤醒已有窗口；纯手写界面。
#![windows_subsystem = "windows"]
#![allow(unused_unsafe)]

mod app;
mod controls;
mod draw;
mod gui;
mod io;
mod mdview;
mod quicknote;
mod storage_models;
mod tray;
mod util;
mod winapi_glue;
mod wndproc;

fn main() {
    if !winapi_glue::take_single_instance_mutex() {
        // 已有实例在运行：唤醒并激活主窗口，不静默消失
        unsafe {
            let cls = util::w("BIANQIAN_MAIN");
            let hwnd = winapi_glue::FindWindowW(cls.as_ptr(), std::ptr::null());
            if !hwnd.is_null() {
                if winapi_glue::IsIconic(hwnd) != 0 {
                    winapi_glue::ShowWindow(hwnd, winapi_glue::SW_RESTORE);
                }
                winapi_glue::ShowWindow(hwnd, winapi_glue::SW_SHOW);
                winapi_glue::PostMessageW(hwnd, controls::WM_SHOW_EXISTING, 0, 0);
                winapi_glue::SetForegroundWindow(hwnd);
            }
        }
        return;
    }
    match run() {
        Ok(()) => {}
        Err(e) => {
            let log = io::data_dir().join("crash.log");
            let _ = std::fs::create_dir_all(io::data_dir());
            let _ = std::fs::write(log, format!("{} init-error: {e}\n", util::now_ms()));
        }
    }
}

fn run() -> Result<(), String> {
    unsafe {
        winapi_glue::SetProcessDpiAwarenessContext(winapi_glue::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    io::boot_log();
    let index = io::load_index();
    let prefs = io::load_prefs();
    io::migrate_legacy_history(&index);
    app::install(app::State::new(index, prefs));
    let health_issues = io::health();
    if !health_issues.is_empty() {
        app::with(|st| st.status = health_issues.join("；"));
    }

    gui::MainUi::build()?;
    let hwnd = gui::global_hwnd().ok_or("主窗口未创建")?;

    // 按偏好应用窗口置顶
    let topmost = app::with(|st| st.prefs.window_topmost);
    wndproc::apply_window_topmost(hwnd, topmost);

    tray::install(hwnd);
    controls::register_hotkeys(hwnd);

    let result = wndproc::message_loop(&gui::ui().clone());

    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
        io::save_index(&st.index);
        st.save_prefs();
    });
    controls::unregister_hotkeys_for(hwnd);
    tray::remove(hwnd);

    result
}
