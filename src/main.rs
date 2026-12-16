// 便签 bianqian — Rust 原生 Win32 实现
// 便携：数据固定放在程序同目录 data\ 下；单实例；纯手写 UI。
#![windows_subsystem = "windows"]

mod app;
mod controls;
mod draw;
mod gui;
mod io;
mod mdview;
mod storage_models;
mod tray;
mod util;
mod winapi_glue;
mod wndproc;

fn main() {
    if !winapi_glue::take_single_instance_mutex() {
        return;
    }
    match run() {
        Ok(()) => {}
        Err(e) => {
            let log = io::data_dir().join("crash.log");
            let _ = std::fs::write(log, format!("{} init-error: {e}\n", util::now_ms()));
        }
    }
}

fn run() -> Result<(), String> {
    unsafe {
        winapi_glue::SetProcessDpiAwarenessContext(winapi_glue::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    io::boot_log();

    let (index, prefs) = io::load_all();
    app::install(app::State::new(index, prefs));

    gui::MainUi::build()?;
    let hwnd = gui::global_hwnd().ok_or("主窗口未创建")?;
    tray::install(hwnd);
    controls::register_hotkeys(hwnd);

    let result = wndproc::message_loop(&gui::ui().clone());

    // 收尾：提交最后脏内容 + 保存全部
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
        io::save_index(&st.index);
        st.save_prefs();
    });
    tray::remove(hwnd);

    result
}