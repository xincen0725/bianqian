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
mod outline;
mod quicknote;
mod remind;
mod remindui;
mod sticker;
mod storage_models;
mod tray;
mod util;
mod winapi_glue;
mod wndproc;

fn main() {
    // 单实例锁名绑定 exe 所在目录：不同文件夹的便携副本可以同时运行，互不顶掉
    if !winapi_glue::take_single_instance_mutex(&io::instance_key()) {
        // 本目录已有实例在运行：唤醒并激活**同目录**那个主窗口
        unsafe {
            if let Some(hwnd) = find_own_main_window() {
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

struct FindCtx {
    class: Vec<u16>,
    found: winapi_glue::HWND,
}

unsafe extern "system" fn enum_main_cb(h: winapi_glue::HWND, lp: isize) -> winapi_glue::BOOL {
    unsafe {
        let ctx = &mut *(lp as *mut FindCtx);
        let mut buf = [0u16; 64];
        let n = winapi_glue::GetClassNameW(h, buf.as_mut_ptr(), 64);
        if n <= 0 {
            return 1;
        }
        let cls = String::from_utf16_lossy(&buf[..n as usize]);
        if cls != String::from_utf16_lossy(&ctx.class[..ctx.class.len().saturating_sub(1)]) {
            return 1;
        }
        if winapi_glue::IsWindowVisible(h) == 0 {
            return 1;
        }
        // 只认「exe 目录与自己相同」的实例，绝不把别人目录里的窗口提到前台
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(other) = winapi_glue::window_exe_path(h) {
            if winapi_glue::same_dir(&other, &exe) {
                ctx.found = h;
                return 0;
            }
        }
        1
    }
}

fn find_own_main_window() -> Option<winapi_glue::HWND> {
    unsafe {
        let mut ctx = FindCtx { class: util::w("BIANQIAN_MAIN"), found: std::ptr::null_mut() };
        winapi_glue::EnumWindows(Some(enum_main_cb), &mut ctx as *mut FindCtx as isize);
        if ctx.found.is_null() {
            None
        } else {
            Some(ctx.found)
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

    // 恢复上次的分栏比例
    wndproc::init_split_ratio_from_prefs();
    // 应用「自动换行」偏好
    wndproc::apply_wrap_pref();
    // 接受从资源管理器拖入的 .md/.txt 文件
    unsafe {
        winapi_glue::DragAcceptFiles(hwnd, 1);
    }

    // 按偏好应用窗口置顶
    let topmost = app::peek(|st| st.prefs.window_topmost);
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
    quicknote::destroy_if_any();
    controls::unregister_hotkeys_for(hwnd);
    tray::remove(hwnd);

    result
}
