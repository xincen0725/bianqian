// 系统托盘图标与提示（不打气球通知）
use crate::winapi_glue as w;

static mut ICON_INSTALLED: bool = false;

pub fn install(hwnd: w::HWND) {
    unsafe {
        let mut nid: w::NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<w::NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = w::NIF_MESSAGE | w::NIF_ICON | w::NIF_TIP;
        nid.uCallbackMessage = w::WM_TRAYICON;
        nid.hIcon = w::LoadIconW(std::ptr::null_mut(), w::IDI_APPLICATION as *const u16);
        let tip: Vec<u16> = "便签".encode_utf16().chain(std::iter::once(0)).collect();
        nid.szTip[..tip.len().min(128)].copy_from_slice(&tip[..tip.len().min(128)]);
        ICON_INSTALLED = w::Shell_NotifyIconW(w::NIM_ADD, &nid) != 0;
    }
}

pub fn remove(hwnd: w::HWND) {
    unsafe {
        if ICON_INSTALLED {
            let mut nid: w::NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<w::NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            w::Shell_NotifyIconW(w::NIM_DELETE, &nid);
            ICON_INSTALLED = false;
        }
    }
}

/// 托盘右键菜单：显示 / 新建便签(md) / 新建记事(txt) / 退出
pub fn popup(hwnd: w::HWND) {
    unsafe {
        let menu = w::CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let items: Vec<(usize, String)> = vec![
            (1, "显示主窗口".to_string()),
            (2, "新建便签 (md)".to_string()),
            (3, "新建记事 (txt)".to_string()),
            (4, "退出".to_string()),
        ];
        let strings: Vec<Vec<u16>> = items
            .iter()
            .map(|(_, s)| s.encode_utf16().chain(std::iter::once(0)).collect())
            .collect();
        w::AppendMenuW(menu, w::MF_STRING, 1, strings[0].as_ptr());
        w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
        w::AppendMenuW(menu, w::MF_STRING, 2, strings[1].as_ptr());
        w::AppendMenuW(menu, w::MF_STRING, 3, strings[2].as_ptr());
        w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
        w::AppendMenuW(menu, w::MF_STRING, 4, strings[3].as_ptr());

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
        match cmd as usize {
            1 => crate::wndproc::show_main(hwnd),
            2 => crate::wndproc::tray_new_note(hwnd, "md"),
            3 => crate::wndproc::tray_new_note(hwnd, "txt"),
            4 => {
                // 走正规退出：保存全部状态后销毁窗口
                crate::wndproc::quit_app(hwnd);
            }
            _ => {}
        }
    }
}