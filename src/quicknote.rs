// 全局速记小窗：Ctrl+Alt+N 弹出轻量速记输入框，Ctrl+Enter 保存为便签，Esc 收起，Enter 换行
use crate::controls as C;
use crate::draw;
use crate::winapi_glue as w;
use std::cell::Cell;

const CLS_QUICK: &str = "BIANQIAN_QUICKNOTE";

thread_local! {
    static QUICK_EDIT_HWND: Cell<w::HWND> = const { Cell::new(std::ptr::null_mut()) };
    static QUICK_TOP_HWND: Cell<w::HWND> = const { Cell::new(std::ptr::null_mut()) };
    static QUICK_STATUS_MSG: Cell<&'static str> = const { Cell::new("Ctrl+Enter 保存为 Markdown 便签 · Esc 收起") };
    /// 子类化 EDIT 时保存的原窗口过程（丢掉它会让 EDIT 控件完全失去文本处理能力）
    static QUICK_OLD_PROC: Cell<isize> = const { Cell::new(0) };
}

pub fn register_class(hinst: w::HINSTANCE) {
    unsafe {
        let mut cls: w::WNDCLASSW = std::mem::zeroed();
        cls.style = w::CS_DBLCLKS | w::CS_HREDRAW | w::CS_VREDRAW;
        cls.lpfnWndProc = Some(quick_raw);
        cls.hInstance = hinst;
        cls.hCursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        cls.hbrBackground = C::brush_bg();
        cls.lpszClassName = Box::leak(w::w(CLS_QUICK).into_boxed_slice()).as_ptr();
        w::RegisterClassW(&cls);
    }
}

fn quick_pos_size() -> (i32, i32, i32, i32) {
    unsafe {
        let mut mi: w::MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<w::MONITORINFO>() as u32;
        let mut mon_rc = w::RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let hm = w::MonitorFromRect(&mon_rc, 1); // MONITOR_DEFAULTTOPRIMARY
        if w::GetMonitorInfoW(hm, &mut mi) != 0 {
            mon_rc = mi.rcWork;
        }
        // 以主显示器 DPI 做缩放，避免高 DPI 下窗口与文字挤在一起
        let dpi = crate::gui::current_dpi().max(96);
        let w_px = w::MulDiv(520, dpi, 96);
        let h_px = w::MulDiv(190, dpi, 96);
        let x = mon_rc.left + ((mon_rc.right - mon_rc.left) - w_px) / 2;
        let y = mon_rc.top + (mon_rc.bottom - mon_rc.top) / 5;
        (x, y, w_px, h_px)
    }
}

/// 显示/隐藏速记窗。始终复用同一个窗口实例（隐藏后再次触发热键只是重新显示，草稿不会丢）。
pub fn toggle_or_show(_parent: w::HWND) {
    unsafe {
        let top = QUICK_TOP_HWND.with(|e| e.get());
        if !top.is_null() && w::IsWindow(top) != 0 {
            if w::IsWindowVisible(top) != 0 {
                w::ShowWindow(top, w::SW_HIDE);
                return;
            }
            crate::wndproc::set_titlebar_dark_pub(top, C::is_dark());
            let (x, y, cw, ch) = quick_pos_size();
            w::SetWindowPos(top, (-1isize) as w::HWND, x, y, cw, ch, w::SWP_SHOWWINDOW | w::SWP_NOACTIVATE);
            w::ShowWindow(top, w::SW_SHOW);
            w::SetForegroundWindow(top);
            let ed = QUICK_EDIT_HWND.with(|e| e.get());
            if !ed.is_null() {
                w::SetFocus(ed);
            }
            return;
        }
        let (x, y, w_px, h_px) = quick_pos_size();
        let hinst = w::GetModuleHandleW(std::ptr::null());
        let title = w::w("速记便签 · Ctrl+Enter 保存 / Esc 收起");
        // WS_EX_TOPMOST 让速记窗真正置顶；不设 owner 父窗口，主窗口最小化时不会跟着消失
        let hwnd = w::CreateWindowExW(
            w::WS_EX_TOPMOST | w::WS_EX_TOOLWINDOW,
            w::w(CLS_QUICK).as_ptr(),
            title.as_ptr(),
            w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU | w::WS_THICKFRAME,
            x, y, w_px, h_px,
            w::NULL_HWND, w::NULL_MENU, hinst, std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        QUICK_TOP_HWND.with(|e| e.set(hwnd));
        crate::wndproc::set_titlebar_dark_pub(hwnd, C::is_dark());
        w::ShowWindow(hwnd, w::SW_SHOW);
        w::SetForegroundWindow(hwnd);
        let ed = QUICK_EDIT_HWND.with(|e| e.get());
        if !ed.is_null() {
            w::SetFocus(ed);
        }
    }
}

/// 供外部（例如退出程序时）销毁速记窗，避免留下无人接管的顶层窗口
pub fn destroy_if_any() {
    unsafe {
        let top = QUICK_TOP_HWND.with(|e| e.get());
        if !top.is_null() && w::IsWindow(top) != 0 {
            w::DestroyWindow(top);
        }
        QUICK_TOP_HWND.with(|e| e.set(std::ptr::null_mut()));
        QUICK_EDIT_HWND.with(|e| e.set(std::ptr::null_mut()));
    }
}

unsafe extern "system" fn quick_edit_subclass(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { quick_edit_subclass_impl(hwnd, msg, wp, lp) }
}

fn quick_edit_subclass_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        match msg {
            w::WM_KEYDOWN => {
                let ctrl = (w::GetKeyState(w::VK_CONTROL as i32) & 0x8000u16 as i16) != 0;
                if wp == w::VK_RETURN as usize && ctrl {
                    save_quick_note();
                    return 0;
                }
                if wp == w::VK_ESCAPE as usize {
                    let top = QUICK_TOP_HWND.with(|e| e.get());
                    if !top.is_null() {
                        w::ShowWindow(top, w::SW_HIDE);
                    }
                    return 0;
                }
                if wp == w::VK_BACK as usize && ctrl {
                    crate::wndproc::delete_word_before_caret_pub(hwnd);
                    return 0;
                }
            }
            _ => {}
        }
        // 关键：必须转发给 EDIT 控件自身的原窗口过程，否则文本输入、退格、粘贴全部失效
        let old = QUICK_OLD_PROC.with(|p| p.get());
        if old != 0 {
            w::CallWindowProcW(old, hwnd, msg, wp, lp)
        } else {
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

fn save_quick_note() {
    unsafe { save_quick_note_inner() }
}

fn save_quick_note_inner() {
    unsafe {
        let ed = QUICK_EDIT_HWND.with(|e| e.get());
        if ed.is_null() {
            return;
        }
        let raw = w::get_window_text(ed);
        let body = crate::util::normalize_newlines(&raw);
        if body.trim().is_empty() {
            QUICK_STATUS_MSG.with(|m| m.set("内容为空，未保存（继续输入或 Esc 收起）"));
            let top = QUICK_TOP_HWND.with(|e| e.get());
            w::InvalidateRect(top, std::ptr::null(), 0);
            return;
        }
        let title = crate::util::derive_title(&body);
        match crate::io::create_note(&title, "md", &body) {
            Ok(n) => {
                app_insert_note(n);
                w::set_window_text(ed, "");
                QUICK_STATUS_MSG.with(|m| m.set("已保存！可继续写下一条，或按 Esc 收起"));
                let top = QUICK_TOP_HWND.with(|e| e.get());
                if !top.is_null() {
                    w::InvalidateRect(top, std::ptr::null(), 0);
                }
                // 通知主窗口刷新列表（若是从托盘热键唤起，主窗口可能正隐藏）
                if let Some(main_h) = crate::gui::global_hwnd() {
                    w::PostMessageW(main_h, w::WM_COMMAND, 9101, 0);
                }
            }
            Err(_) => {
                QUICK_STATUS_MSG.with(|m| m.set("保存失败：数据目录可能不可写"));
                let top = QUICK_TOP_HWND.with(|e| e.get());
                w::InvalidateRect(top, std::ptr::null(), 0);
            }
        }
    }
}

fn app_insert_note(n: crate::storage_models::Note) {
    crate::app::with(|st| {
        st.index.notes.push(n);
        st.rebuild_items();
        crate::io::save_index(&st.index);
    });
}

unsafe extern "system" fn quick_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { quick_raw_impl(hwnd, msg, wp, lp) }
}

fn quick_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        match msg {
            w::WM_CREATE => {
                let inst = w::GetModuleHandleW(std::ptr::null());
                let m = crate::gui::dpi_scale(14);
                let ed = w::CreateWindowExW(
                    w::WS_EX_CLIENTEDGE, w::w("EDIT").as_ptr(), std::ptr::null(),
                    w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::WS_VSCROLL | w::ES_MULTILINE | w::ES_WANTRETURN | w::ES_AUTOVSCROLL,
                    m, m, 10, 10,
                    hwnd, 30 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(ed, w::WM_SETFONT, C::font_edit() as usize, 1);
                w::send_msg(ed, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (10 & 0xFFFF) | ((10 & 0xFFFF) << 16));
                let old = w::SetWindowLongPtrW(ed, w::GWL_WNDPROC, quick_edit_subclass as *const () as isize);
                QUICK_OLD_PROC.with(|p| p.set(old));
                QUICK_EDIT_HWND.with(|e| e.set(ed));
                QUICK_TOP_HWND.with(|e| e.set(hwnd));
                w::SetFocus(ed);
                return 0;
            }
            w::WM_SIZE => {
                let rc = w::client_rect(hwnd);
                let ed = QUICK_EDIT_HWND.with(|e| e.get());
                if !ed.is_null() {
                    let pad = crate::gui::dpi_scale(14);
                    let bottom = crate::gui::dpi_scale(44);
                    w::MoveWindow(ed, pad, pad, (rc.w() - pad * 2).max(60), (rc.h() - pad - bottom).max(40), 1);
                }
                return 0;
            }
            w::WM_GETMINMAXINFO => {
                let mi: *mut w::MINMAXINFO = lp as _;
                if !mi.is_null() {
                    (*mi).ptMinTrackSize.x = crate::gui::dpi_scale(320);
                    (*mi).ptMinTrackSize.y = crate::gui::dpi_scale(140);
                }
                return 0;
            }
            w::WM_ERASEBKGND => return 1,
            w::WM_PAINT => {
                let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
                let hdc = w::BeginPaint(hwnd, &mut ps);
                let rc = w::client_rect(hwnd);
                draw::fill_color(hdc, &rc, C::c_bg());
                let pad = crate::gui::dpi_scale(14);
                let sr = w::RECT { left: pad, top: rc.bottom - crate::gui::dpi_scale(34), right: rc.right - pad, bottom: rc.bottom - crate::gui::dpi_scale(6) };
                draw::text_rect_font(hdc, C::font_small(), &sr, QUICK_STATUS_MSG.with(|m| m.get()), w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
                w::EndPaint(hwnd, &ps);
                return 0;
            }
            w::WM_CTLCOLOREDIT => {
                let hdc = wp as w::HDC;
                w::SetTextColor(hdc, C::c_text());
                w::SetBkColor(hdc, C::c_input_bg());
                return C::brush_input() as isize;
            }
            w::WM_CLOSE => {
                w::ShowWindow(hwnd, w::SW_HIDE);
                return 0;
            }
            w::WM_DESTROY => {
                QUICK_TOP_HWND.with(|e| e.set(std::ptr::null_mut()));
                QUICK_EDIT_HWND.with(|e| e.set(std::ptr::null_mut()));
                QUICK_OLD_PROC.with(|p| p.set(0));
                return 0;
            }
            _ => {}
        }
        w::DefWindowProcW(hwnd, msg, wp, lp)
    }
}
