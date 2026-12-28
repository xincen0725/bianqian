// 到点提醒弹窗：屏幕右下角置顶、不抢焦点的小窗；多条到点提醒按队列逐条显示。
use crate::controls as C;
use crate::draw;
use crate::remind::Due;
use crate::winapi_glue as w;
use std::cell::RefCell;
use std::collections::VecDeque;

const CLS_REMINDER: &str = "BIANQIAN_REMINDER";
const ID_OPEN: i32 = 101;
const ID_SNOOZE: i32 = 102;
const ID_DISMISS: i32 = 103;
const WS_EX_NOACTIVATE: w::DWORD = 0x08000000;
const SNOOZE_MS: i64 = 5 * 60 * 1000;

thread_local! {
    static QUEUE: RefCell<VecDeque<Due>> = const { RefCell::new(VecDeque::new()) };
    static CURRENT: RefCell<Option<Due>> = const { RefCell::new(None) };
    static POPUP_HWND: std::cell::Cell<w::HWND> = const { std::cell::Cell::new(std::ptr::null_mut()) };
}

pub fn register_class(hinst: w::HINSTANCE) {
    unsafe {
        let mut cls: w::WNDCLASSW = std::mem::zeroed();
        cls.style = w::CS_DBLCLKS | w::CS_HREDRAW | w::CS_VREDRAW;
        cls.lpfnWndProc = Some(reminder_raw);
        cls.hInstance = hinst;
        cls.hCursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        cls.lpszClassName = Box::leak(w::w(CLS_REMINDER).into_boxed_slice()).as_ptr();
        w::RegisterClassW(&cls);
    }
}

/// 提醒音效：0 系统提示音（默认），1 双音蜂鸣，2 静音或未知值不发声。
/// 进线程池播放，不阻塞 UI 线程，也不抢焦点。
pub fn play_alert(sound: u8) {
    match sound {
        0 => unsafe {
            w::MessageBeep(0x00000040);
        },
        1 => {
            std::thread::spawn(|| unsafe {
                w::Beep(880, 140);
                w::Beep(1174, 200);
            });
        }
        _ => {}
    }
}

/// 待显示的到点提醒入队；当前没有弹窗时立即弹出第一条。
pub fn enqueue(due: Due) {
    let was_idle = CURRENT.with(|c| c.borrow().is_none());
    QUEUE.with(|q| q.borrow_mut().push_back(due));
    if was_idle {
        show_next();
    }
}

fn popup_size() -> (i32, i32) {
    let dpi = crate::gui::current_dpi().max(96);
    unsafe { (w::MulDiv(380, dpi, 96), w::MulDiv(150, dpi, 96)) }
}

fn popup_pos(w_px: i32, h_px: i32) -> (i32, i32) {
    unsafe {
        let mut rc = w::RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        const SPI_GETWORKAREA: w::UINT = 0x0030;
        if w::SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut w::RECT as *mut std::ffi::c_void, 0) == 0 {
            return (100, 100);
        }
        let margin = crate::gui::dpi_scale(20);
        ((rc.right - w_px - margin).max(rc.left), (rc.bottom - h_px - margin).max(rc.top))
    }
}

fn ensure_window() -> w::HWND {
    unsafe {
        let cur = POPUP_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 {
            return cur;
        }
        let inst = w::GetModuleHandleW(std::ptr::null());
        let (w_px, h_px) = popup_size();
        let (x, y) = popup_pos(w_px, h_px);
        let title = w::w("便签提醒");
        let hwnd = w::CreateWindowExW(
            w::WS_EX_TOPMOST | w::WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w::w(CLS_REMINDER).as_ptr(),
            title.as_ptr(),
            w::WS_POPUP,
            x, y, w_px, h_px,
            w::NULL_HWND, w::NULL_MENU, inst, std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return hwnd;
        }
        POPUP_HWND.with(|h| h.set(hwnd));
        hwnd
    }
}

fn show_next() {
    unsafe {
        let next = QUEUE.with(|q| q.borrow_mut().pop_front());
        let Some(due) = next else {
            let cur = POPUP_HWND.with(|h| h.get());
            if !cur.is_null() && w::IsWindow(cur) != 0 {
                w::ShowWindow(cur, w::SW_HIDE);
            }
            return;
        };
        let hwnd = ensure_window();
        if hwnd.is_null() {
            return;
        }
        CURRENT.with(|c| *c.borrow_mut() = Some(due));
        let (w_px, h_px) = popup_size();
        let (x, y) = popup_pos(w_px, h_px);
        w::SetWindowPos(hwnd, (-1isize) as w::HWND, x, y, w_px, h_px, w::SWP_NOACTIVATE | w::SWP_SHOWWINDOW);
        w::ShowWindow(hwnd, w::SW_SHOWNOACTIVATE);
        w::InvalidateRect(hwnd, std::ptr::null(), 1);
        w::UpdateWindow(hwnd);
    }
}

/// 退出程序或销毁主窗口时调用：丢弃未显示队列并关闭弹窗。
pub fn destroy() {
    QUEUE.with(|q| q.borrow_mut().clear());
    CURRENT.with(|c| *c.borrow_mut() = None);
    unsafe {
        let cur = POPUP_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 {
            w::DestroyWindow(cur);
        }
        POPUP_HWND.with(|h| h.set(std::ptr::null_mut()));
    }
}

fn layout_buttons(hwnd: w::HWND) {
    unsafe {
        let rc = w::client_rect(hwnd);
        let sc = crate::gui::dpi_scale;
        let bh = sc(32);
        let y = rc.h() - sc(14) - bh;
        let mut x = rc.w() - sc(16);
        let memdc = w::GetDC(hwnd);
        for (id, label) in [(ID_DISMISS, "知道了"), (ID_SNOOZE, "稍后 5 分钟"), (ID_OPEN, "打开便签")] {
            let b = w::GetDlgItem(hwnd, id);
            if b.is_null() {
                continue;
            }
            w::set_window_text(b, label);
            let tw = draw::measure(memdc, C::font_ui(), label);
            let bw = (tw + sc(28)).max(sc(72));
            x -= bw;
            w::MoveWindow(b, x, y, bw, bh, 1);
            x -= sc(8);
        }
        w::ReleaseDC(hwnd, memdc);
    }
}

fn paint(hwnd: w::HWND, hdc: w::HDC) {
    unsafe {
        let rc = w::client_rect(hwnd);
        let sc = crate::gui::dpi_scale;
        draw::fill_color(hdc, &rc, C::c_card());
        let accent = w::RECT { left: 0, top: 0, right: sc(5), bottom: rc.bottom };
        draw::fill_color(hdc, &accent, C::c_accent());
        draw::line(hdc, 0, rc.bottom - 1, rc.right, rc.bottom - 1, C::c_border(), 1);
        draw::line(hdc, 0, 0, rc.right, 0, C::c_border(), 1);
        draw::line(hdc, rc.right - 1, 0, rc.right - 1, rc.bottom, C::c_border(), 1);

        let cur = CURRENT.with(|c| c.borrow().clone());
        let Some(due) = cur else { return };
        let left = sc(20);
        let right = rc.right - sc(16);
        let head = format!("便签提醒 · 计划于 {}", crate::util::format_when(due.occ_ms));
        let hr = w::RECT { left, top: sc(12), right, bottom: sc(32) };
        draw::text_rect_font(hdc, C::font_small(), &hr, &head, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_accent_dark());

        let from = format!("来自便签：{}", due.title);
        let fr = w::RECT { left, top: sc(34), right, bottom: sc(56) };
        draw::text_rect_font(hdc, C::font_ui_bold(), &fr, &from, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_dim());

        let msg = if due.text.is_empty() { format!("「{}」的提醒时间到了", due.title) } else { due.text.clone() };
        let mr = w::RECT { left, top: sc(60), right, bottom: sc(92) };
        draw::text_rect_font(hdc, C::font_doc_title(), &mr, &msg, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_text());
    }
}

unsafe extern "system" fn reminder_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { reminder_raw_impl(hwnd, msg, wp, lp) }
}

fn reminder_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        match msg {
            w::WM_CREATE => {
                let inst = w::GetModuleHandleW(std::ptr::null());
                for (id, label) in [(ID_OPEN, "打开便签"), (ID_SNOOZE, "稍后 5 分钟"), (ID_DISMISS, "知道了")] {
                    let l = w::w(label);
                    let b = w::CreateWindowExW(
                        0,
                        w::w("BUTTON").as_ptr(),
                        l.as_ptr(),
                        w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::BS_PUSHBUTTON,
                        0, 0, 10, 10,
                        hwnd, id as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                    );
                    w::send_msg(b, w::WM_SETFONT, C::font_ui() as usize, 1);
                }
                layout_buttons(hwnd);
                return 0;
            }
            w::WM_SIZE => {
                layout_buttons(hwnd);
                w::InvalidateRect(hwnd, std::ptr::null(), 1);
                return 0;
            }
            w::WM_ERASEBKGND => return 1,
            w::WM_PAINT => {
                let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
                let hdc = w::BeginPaint(hwnd, &mut ps);
                paint(hwnd, hdc);
                w::EndPaint(hwnd, &ps);
                return 0;
            }
            w::WM_COMMAND => {
                let id = (wp & 0xFFFF) as i32;
                if !matches!(id, ID_OPEN | ID_SNOOZE | ID_DISMISS) {
                    return 0;
                }
                let due = CURRENT.with(|c| c.borrow_mut().take());
                let Some(due) = due else { return 0 };
                match id {
                    ID_OPEN => {
                        crate::wndproc::open_reminder_note(&due.file);
                    }
                    ID_SNOOZE => {
                        let until = crate::util::now_ms() + SNOOZE_MS;
                        let ok = crate::app::with(|st| st.snooze_reminder(&due.file, &due.text, until));
                        let msg = if ok {
                            format!("已推迟到 {} 再提醒：{}", crate::remind::format_short(until), due.title)
                        } else {
                            format!("推迟提醒失败：未能写入便签 {}", due.title)
                        };
                        crate::wndproc::refresh_after_reminder_body_change();
                        crate::app::with(|st| st.status = msg);
                        w::InvalidateRect(crate::gui::ui().hwnd, std::ptr::null(), 0);
                    }
                    _ => {}
                }
                show_next();
                return 0;
            }
            w::WM_CLOSE => {
                // 关闭弹窗等同于「知道了」，继续显示队列里的下一条
                CURRENT.with(|c| *c.borrow_mut() = None);
                show_next();
                return 0;
            }
            w::WM_DESTROY => {
                POPUP_HWND.with(|h| h.set(std::ptr::null_mut()));
                return 0;
            }
            _ => {}
        }
        w::DefWindowProcW(hwnd, msg, wp, lp)
    }
}
