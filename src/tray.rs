// 系统托盘图标、提示与右键菜单
use crate::winapi_glue as w;
use std::cell::Cell;

thread_local! {
    static ICON_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetProcAddress(hModule: *mut std::ffi::c_void, lpProcName: *const u8) -> *mut std::ffi::c_void;
}

fn notify_icon(op: w::UINT, hwnd: w::HWND) -> bool {
    unsafe {
        let mut nid: w::NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<w::NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        if op != w::NIM_DELETE {
            nid.uFlags = w::NIF_MESSAGE | w::NIF_ICON | w::NIF_TIP | w::NIF_SHOWTIP;
            nid.uCallbackMessage = w::WM_TRAYICON;
            nid.hIcon = load_app_icon();
            let tip: Vec<u16> = "便签 (单击显示主窗口，右键菜单)".encode_utf16().chain(std::iter::once(0)).collect();
            nid.szTip[..tip.len().min(128)].copy_from_slice(&tip[..tip.len().min(128)]);
        }
        w::Shell_NotifyIconW(op, &nid) != 0
    }
}

fn set_icon_version(hwnd: w::HWND) {
    unsafe {
        let mut nid: w::NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<w::NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uTimeoutOrVersion = w::NOTIFYICON_VERSION_4;
        let _ = w::Shell_NotifyIconW(w::NIM_SETVERSION, &nid);
    }
}

pub fn install(hwnd: w::HWND) {
    let ok = notify_icon(w::NIM_ADD, hwnd);
    ICON_INSTALLED.with(|c| c.set(ok));
    if ok {
        set_icon_version(hwnd);
        crate::app::with(|st| st.tray_on = st.prefs.close_to_tray);
    }
}

/// 资源管理器重启后系统会广播 TaskbarCreated：重新挂一次图标，避免图标永久消失
pub fn reinstall(hwnd: w::HWND) {
    let was = ICON_INSTALLED.with(|c| c.get());
    if !was {
        install(hwnd);
        return;
    }
    // 旧图标句柄已随 explorer 退出失效，NIM_MODIFY 不一定成功，直接重加更稳
    let ok = notify_icon(w::NIM_ADD, hwnd);
    ICON_INSTALLED.with(|c| c.set(ok));
    if ok {
        set_icon_version(hwnd);
    }
}

pub fn load_app_icon() -> w::HICON {
    unsafe {
        let hinst = w::GetModuleHandleW(std::ptr::null());
        let mut large: w::HICON = std::ptr::null_mut();
        let mut small: w::HICON = std::ptr::null_mut();
        // 从 exe 自身资源加载应用图标（若存在）；无则回退系统图标
        let exe_w = crate::util::w(&std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
        w::ExtractIconExW(exe_w.as_ptr(), 0, &mut large, &mut small, 1);
        if !large.is_null() {
            return large;
        }
        if !small.is_null() {
            return small;
        }
        let ico = w::LoadIconW(hinst, w::IDI_APPLICATION as *const u16);
        if ico.is_null() {
            w::LoadIconW(std::ptr::null_mut(), w::IDI_APPLICATION as *const u16)
        } else {
            ico
        }
    }
}

/// 深色弹出菜单：调用 uxtheme 的序号导出（135=SetPreferredAppMode, 136=FlushMenuThemes）。
/// 旧系统没有这两个导出，全部失败时静默降级为系统默认菜单。
pub fn apply_dark_menu(dark: bool) {
    unsafe {
        let dll = w::LoadLibraryW(crate::util::w("uxtheme.dll").as_ptr());
        if dll.is_null() {
            return;
        }
        let set_mode = GetProcAddress(dll, 135usize as *const u8);
        let flush = GetProcAddress(dll, 136usize as *const u8);
        if !set_mode.is_null() {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
            // 0=Default, 1=AllowDark, 2=ForceDark, 3=ForceLight
            let mode = if dark { 2 } else { 3 };
            let _ = f(mode);
        }
        if !flush.is_null() {
            let f: unsafe extern "system" fn() = std::mem::transmute(flush);
            f();
        }
    }
}

pub fn remove(hwnd: w::HWND) {
    if ICON_INSTALLED.with(|c| c.get()) {
        unsafe {
            let mut nid: w::NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<w::NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            w::Shell_NotifyIconW(w::NIM_DELETE, &nid);
        }
        ICON_INSTALLED.with(|c| c.set(false));
    }
}

/// 托盘右键菜单：显示 / 新建便签(md) / 新建记事(txt) / 退出
pub fn popup(hwnd: w::HWND) {
    unsafe {
        apply_dark_menu(crate::controls::is_dark());
        let menu = w::CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let close_to_tray = crate::app::peek(|st| st.prefs.close_to_tray);
        let s0 = w::w("显示主窗口 (Ctrl+Alt+B)");
        let s1 = w::w("新建便签 (md)");
        let s2 = w::w("新建记事 (txt)");
        let s3 = w::w(if close_to_tray { "关闭窗口到托盘：开启" } else { "关闭窗口到托盘：关闭" });
        let s4 = w::w("退出");

        w::AppendMenuW(menu, w::MF_STRING, 1, s0.as_ptr());
        w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
        w::AppendMenuW(menu, w::MF_STRING, 2, s1.as_ptr());
        w::AppendMenuW(menu, w::MF_STRING, 3, s2.as_ptr());
        w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
        w::AppendMenuW(menu, w::MF_STRING, 10, s3.as_ptr());
        w::AppendMenuW(menu, w::MF_STRING, 4, s4.as_ptr());

        let mut pt: w::POINT = std::mem::zeroed();
        w::GetCursorPos(&mut pt);
        w::SetForegroundWindow(hwnd);
        let cmd = w::TrackPopupMenu(
            menu,
            w::TPM_RIGHTBUTTON | w::TPM_RETURNCMD | w::TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        w::DestroyMenu(menu);
        // 发送 WM_NULL 确保托盘菜单正确收起
        w::PostMessageW(hwnd, w::WM_NULL, 0, 0);
        match cmd {
            1 => crate::wndproc::show_main(hwnd),
            2 => crate::wndproc::tray_new_note(hwnd, "md"),
            3 => crate::wndproc::tray_new_note(hwnd, "txt"),
            10 => {
                crate::app::with(|st| {
                    st.prefs.close_to_tray = !st.prefs.close_to_tray;
                    st.tray_on = st.prefs.close_to_tray;
                    st.save_prefs();
                });
            }
            4 => crate::wndproc::quit_app(hwnd),
            _ => {}
        }
    }
}
