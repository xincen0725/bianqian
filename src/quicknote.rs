// 全局速记小窗：Ctrl+Alt+N 弹出轻量速记输入框，Ctrl+Enter 保存为便签，Esc 收起，Enter 换行
use crate::controls as C;
use crate::draw;
use crate::winapi_glue as w;
use std::cell::Cell;

const CLS_QUICK: &str = "BIANQIAN_QUICKNOTE";

thread_local! {
    static QUICK_EDIT_HWND: Cell<w::HWND> = const { Cell::new(std::ptr::null_mut()) };
    static QUICK_STATUS_MSG: Cell<&'static str> = const { Cell::new("Ctrl+Enter 保存为 Markdown 便签 · Esc 收起") };
}

pub fn register_class(hinst: w::HINSTANCE) {
    unsafe {
        let mut cls: w::WNDCLASSW = std::mem::zeroed();
        cls.style = w::CS_DBLCLKS;
        cls.lpfnWndProc = Some(quick_raw);
        cls.hInstance = hinst;
        cls.hCursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        cls.hbrBackground = C::brush_bg();
        cls.lpszClassName = Box::leak(w::w(CLS_QUICK).into_boxed_slice()).as_ptr();
        w::RegisterClassW(&cls);
    }
}

pub fn toggle_or_show(parent: w::HWND) {
    unsafe {
        let cur = QUICK_EDIT_HWND.with(|e| e.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 {
            let top = w::GetParent(cur);
            if !top.is_null() && w::IsWindowVisible(top) != 0 {
                w::ShowWindow(top, w::SW_HIDE);
                return;
            }
        }
        let _ = parent;
        let hinst = w::GetModuleHandleW(std::ptr::null());
        let title = w::w("速记便签 · Ctrl+Enter 保存 / Esc 收起");
        let w_px = 520i32;
        let h_px = 190i32;
        // 放在屏幕上方居中位置（通过 SystemParametersInfo 主工作区近似）
        let mut mon_rc: w::RECT = w::RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut mi: w::MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<w::MONITORINFO>() as u32;
        let hm = w::MonitorFromRect(&mon_rc, 1); // MONITOR_DEFAULTTOPRIMARY = 1
        if w::GetMonitorInfoW(hm, &mut mi) != 0 {
            mon_rc = mi.rcWork;
        }
        let x = mon_rc.left + ((mon_rc.right - mon_rc.left) - w_px) / 2;
        let y = mon_rc.top + (mon_rc.bottom - mon_rc.top) / 5;

        let hwnd = w::CreateWindowExW(
            0,
            w::w(CLS_QUICK).as_ptr(),
            title.as_ptr(),
            w::WS_OVERLAPPEDWINDOW | w::WS_THICKFRAME | w::WS_MINIMIZEBOX,
            x, y, w_px, h_px,
            parent, w::NULL_MENU, hinst, std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        w::ShowWindow(hwnd, w::SW_SHOW);
        w::SetForegroundWindow(hwnd);
        w::SetFocus(QUICK_EDIT_HWND.with(|e| e.get()));
    }
}

unsafe extern "system" fn quick_edit_subclass(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { quick_edit_subclass_impl(hwnd, msg, wp, lp) }
}

fn quick_edit_subclass_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe {
        match msg {
            w::WM_KEYDOWN => {
                let ctrl = (w::GetKeyState(w::VK_CONTROL as i32) & 0x8000u16 as i16) != 0;
                if wp == w::VK_RETURN as usize && ctrl {
                    save_quick_note();
                    return 0;
                }
                if wp == w::VK_ESCAPE as usize {
                    let top = w::GetParent(hwnd);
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
            w::WM_CHAR => {
                if wp == 0x7F {
                    return 0;
                }
            }
            _ => {}
        }
        // 直接走默认 EDIT 过程（Ctrl+Enter 已由上面拦截，Enter 保留换行）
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
        w::InvalidateRect(w::GetParent(ed), std::ptr::null(), 0);
        return;
    }
    let title = crate::util::derive_title(&body);
    match crate::io::create_note(&title, "md", &body) {
        Ok(n) => {
            app_insert_note(n);
            // 清空小窗内容，给出已保存反馈
            w::set_window_text(ed, "");
            QUICK_STATUS_MSG.with(|m| m.set("已保存！可继续写下一条，或按 Esc 收起"));
            let top = w::GetParent(ed);
            if !top.is_null() {
                w::InvalidateRect(top, std::ptr::null(), 0);
                // 刷新主窗口列表（若主窗口存在）
                let main_cls = w::w("BIANQIAN_MAIN");
                let main_h = w::FindWindowW(main_cls.as_ptr(), std::ptr::null());
                if !main_h.is_null() {
                    w::PostMessageW(main_h, w::WM_COMMAND, 9101, 0); // 自定义刷新列表命令
                }
            }
        }
        Err(_) => {
            QUICK_STATUS_MSG.with(|m| m.set("保存失败：数据目录可能不可写"));
            w::InvalidateRect(w::GetParent(ed), std::ptr::null(), 0);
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
    unsafe {
        match msg {
            w::WM_CREATE => {
                let inst = w::GetModuleHandleW(std::ptr::null());
                let ed = w::CreateWindowExW(
                    0, w::w("EDIT").as_ptr(), std::ptr::null(),
                    w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::WS_VSCROLL | w::ES_MULTILINE | w::ES_WANTRETURN | w::ES_AUTOVSCROLL,
                    14, 14, 490, 112,
                    hwnd, 30 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(ed, 0x0030, C::font_edit() as usize, 1);
                w::send_msg(ed, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (10 & 0xFFFF) | ((10 & 0xFFFF) << 16));
                let _ = w::SetWindowLongPtrW(ed, w::GWL_WNDPROC, quick_edit_subclass as *const () as isize);
                QUICK_EDIT_HWND.with(|e| e.set(ed));
                w::SetFocus(ed);
                return 0;
            }
            w::WM_SIZE => {
                let rc = w::client_rect(hwnd);
                let ed = QUICK_EDIT_HWND.with(|e| e.get());
                if !ed.is_null() {
                    w::MoveWindow(ed, 14, 14, (rc.w() - 28).max(60), (rc.h() - 56).max(40), 1);
                }
                return 0;
            }
            w::WM_ERASEBKGND => return 1,
            w::WM_PAINT => {
                let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
                let hdc = w::BeginPaint(hwnd, &mut ps);
                let rc = w::client_rect(hwnd);
                draw::fill_color(hdc, &rc, C::c_bg());
                let sr = w::RECT { left: 14, top: rc.bottom - 38, right: rc.right - 14, bottom: rc.bottom - 8 };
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
            _ => {}
        }
        w::DefWindowProcW(hwnd, msg, wp, lp)
    }

    }
}
