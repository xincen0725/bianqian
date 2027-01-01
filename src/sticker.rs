// 桌面贴纸：把单张便签钉成无边框置顶小窗，拖标题条移动、右下角拖拽改大小、双击标题条回主窗口编辑。
// 正文与主窗口共用同一份磁盘文件；贴纸编辑走同一个 app::with 状态，保存即写盘并同步主窗口。
use crate::app;
use crate::controls as C;
use crate::draw;
use crate::winapi_glue as w;
use std::cell::{Cell, RefCell};

const CLS_STICKER: &str = "BIANQIAN_STICKER";
const TITLE_H: i32 = 32;
const GRIP: i32 = 16;
const TIMER_SAVE: usize = 1;
const TIMER_DRAG: usize = 2;

struct StickerState {
    file: String,
    edit: w::HWND,
    title: String,
    color: i32,
    old_proc: isize,
    dirty: bool,
}

thread_local! {
    static CLOSING_WITH_APP: Cell<bool> = const { Cell::new(false) };
    static STICKER: RefCell<Option<StickerState>> = const { RefCell::new(None) };
    static TOP_HWND: Cell<w::HWND> = const { Cell::new(std::ptr::null_mut()) };
    static DRAG_MODE: Cell<u8> = const { Cell::new(0) };
    static DRAG_START: Cell<(i32, i32, i32, i32, i32, i32)> = const { Cell::new((0, 0, 0, 0, 0, 0)) };
    /// 程序化灌入正文（打开贴纸 / 主窗口同步）期间置位，避免把 EN_CHANGE 当成用户编辑
    static SUPPRESS_DIRTY: Cell<bool> = const { Cell::new(false) };
}

fn sc(v: i32) -> i32 {
    crate::gui::dpi_scale(v)
}

/// 贴纸底色：浅色主题用淡暖纸色（有色便签跟随卡片色系），深色主题随之变暗。
fn sticker_bg(color: i32) -> u32 {
    match color {
        0 => if C::is_dark() { C::rgb(36, 48, 64) } else { C::rgb(233, 243, 255) },
        1 => if C::is_dark() { C::rgb(32, 52, 38) } else { C::rgb(233, 249, 236) },
        2 => if C::is_dark() { C::rgb(44, 38, 64) } else { C::rgb(243, 237, 255) },
        3 => if C::is_dark() { C::rgb(56, 50, 30) } else { C::rgb(255, 248, 222) },
        4 => if C::is_dark() { C::rgb(58, 36, 38) } else { C::rgb(255, 236, 236) },
        5 => if C::is_dark() { C::rgb(48, 50, 54) } else { C::rgb(240, 242, 245) },
        _ => if C::is_dark() { C::rgb(48, 51, 58) } else { C::rgb(255, 252, 240) },
    }
}

pub fn register_class(hinst: w::HINSTANCE) {
    unsafe {
        let mut cls: w::WNDCLASSW = std::mem::zeroed();
        cls.style = w::CS_DBLCLKS;
        cls.lpfnWndProc = Some(sticker_raw);
        cls.hInstance = hinst;
        cls.hCursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        cls.hbrBackground = std::ptr::null_mut();
        cls.lpszClassName = Box::leak(w::w(CLS_STICKER).into_boxed_slice()).as_ptr();
        w::RegisterClassW(&cls);
    }
}

pub fn active_file() -> Option<String> {
    STICKER.with(|s| s.borrow().as_ref().map(|st| st.file.clone()))
}

/// 把一条便签开成桌面贴纸。先把主窗口里未保存的内容落盘，写盘失败就中止。
pub fn open(file: &str) -> Result<(), String> {
    if let Some(cur) = active_file() {
        if cur == file {
            unsafe {
                let top = TOP_HWND.with(|h| h.get());
                if !top.is_null() {
                    w::ShowWindow(top, w::SW_SHOW);
                    w::SetForegroundWindow(top);
                }
            }
            return Ok(());
        }
        return Err("已有一张桌面贴纸在显示，请先关闭它".into());
    }
    let Some(main) = crate::gui::global_hwnd() else { return Err("主窗口尚未就绪".into()) };
    // 先把主窗口编辑器最新内容提交到磁盘（可能包含用户刚敲下但尚未自动保存的字符）
    if !crate::wndproc::commit_main_for_sticker() {
        return Err("主窗口有未保存内容且写盘失败，已取消打开贴纸".into());
    }
    let (title, color, body) = app::with(|st| -> Result<(String, i32, String), String> {
        let n = st.note_by_file(file).cloned().ok_or_else(|| "便签不存在".to_string())?;
        if n.deleted {
            return Err("回收站里的便签不能开桌面贴纸".into());
        }
        let body = crate::io::read_body_checked(&n).map_err(|e| format!("读取正文失败：{e}"))?;
        Ok((n.title.clone(), n.color, body))
    })?;
    unsafe {
        crate::wndproc::refresh_after_editor_commit(main);
        let inst = w::GetModuleHandleW(std::ptr::null());
        let (x, y, w_px, h_px) = default_rect();
        let title_w = w::w(&title);
        let hwnd = w::CreateWindowExW(
            w::WS_EX_TOPMOST | w::WS_EX_TOOLWINDOW,
            w::w(CLS_STICKER).as_ptr(),
            title_w.as_ptr(),
            w::WS_POPUP | w::WS_CLIPCHILDREN,
            x, y, w_px, h_px,
            w::NULL_HWND, w::NULL_MENU, inst, std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err("创建贴纸窗口失败".into());
        }
        let ed = w::CreateWindowExW(
            0,
            w::w("EDIT").as_ptr(),
            std::ptr::null(),
            w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_MULTILINE | w::ES_AUTOVSCROLL | w::ES_WANTRETURN,
            0, 0, 10, 10,
            hwnd, 100 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
        );
        if ed.is_null() {
            w::DestroyWindow(hwnd);
            return Err("创建贴纸编辑区失败".into());
        }
        w::send_msg(ed, w::WM_SETFONT, C::font_edit() as usize, 1);
        w::send_msg(ed, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (sc(10) as isize) | ((sc(10) as isize) << 16));
        // 必须先在未子类化时灌入正文：子类化后消息会转发到尚未登记的原窗口过程，EDIT 收不到 WM_SETTEXT
        SUPPRESS_DIRTY.with(|s| s.set(true));
        w::set_window_text(ed, &crate::util::to_crlf(&body));
        w::send_msg(ed, w::EM_SETMODIFY, 0, 0);
        SUPPRESS_DIRTY.with(|s| s.set(false));
        let old = w::SetWindowLongPtrW(ed, w::GWL_WNDPROC, sticker_edit_raw as *const () as isize);
        STICKER.with(|s| {
            *s.borrow_mut() = Some(StickerState { file: file.to_string(), edit: ed, title: title.clone(), color, old_proc: old, dirty: false });
        });
        TOP_HWND.with(|h| h.set(hwnd));
        layout(hwnd);
        w::ShowWindow(hwnd, w::SW_SHOWNOACTIVATE);
        w::UpdateWindow(hwnd);
        w::InvalidateRect(hwnd, std::ptr::null(), 1);
    }
    Ok(())
}

fn default_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let mut rc = w::RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        if w::SystemParametersInfoW(0x0030, 0, &mut rc as *mut w::RECT as *mut std::ffi::c_void, 0) == 0 {
            rc = w::RECT { left: 0, top: 0, right: 1280, bottom: 800 };
        }
        let w_px = sc(320);
        let h_px = sc(300);
        let x = rc.right - w_px - sc(36);
        let y = rc.top + sc(60);
        (x.max(rc.left), y.max(rc.top), w_px, h_px)
    }
}

fn layout(hwnd: w::HWND) {
    unsafe {
        let rc = w::client_rect(hwnd);
        let th = sc(TITLE_H);
        let pad = sc(10);
        let ed = STICKER.with(|s| s.borrow().as_ref().map(|st| st.edit));
        if let Some(ed) = ed {
            let wpx = (rc.w() - pad * 2).max(sc(80));
            let hpx = (rc.h() - th - pad * 2).max(sc(40));
            w::MoveWindow(ed, pad, th + pad, wpx, hpx, 1);
        }
    }
}

fn title_buttons(w: i32) -> (w::RECT, w::RECT) {
    let th = sc(TITLE_H);
    let bh = sc(22);
    let top = (th - bh) / 2;
    let close = w::RECT { left: w - sc(30), top, right: w - sc(8), bottom: top + bh };
    let back = w::RECT { left: close.left - sc(26), top, right: close.left - sc(4), bottom: top + bh };
    (back, close)
}

fn close_sticker() {
    unsafe {
        let top = TOP_HWND.with(|h| h.get());
        if !top.is_null() && w::IsWindow(top) != 0 {
            w::DestroyWindow(top);
        }
    }
}

/// 主窗口退出时调用：落盘未保存内容并销毁贴纸窗。
pub fn destroy_if_any() {
    unsafe {
        let top = TOP_HWND.with(|h| h.get());
        if !top.is_null() && w::IsWindow(top) != 0 {
            CLOSING_WITH_APP.with(|c| c.set(true));
            let _ = save_to_disk();
            w::DestroyWindow(top);
            CLOSING_WITH_APP.with(|c| c.set(false));
        }
    }
}

/// 把贴纸编辑区内容写回磁盘（无改动时直接返回 true）。
/// 写盘成功后同步共享状态里的标题/标签/更新时间，并通知主窗口刷新；失败时保留编辑区内容并写状态栏。
fn save_to_disk() -> bool {
    unsafe {
        let (file, ed, dirty) = match STICKER.with(|s| s.borrow().as_ref().map(|st| (st.file.clone(), st.edit, st.dirty))) {
            Some(v) => v,
            None => return true,
        };
        if ed.is_null() || w::IsWindow(ed) == 0 {
            return true;
        }
        let raw = w::get_window_text(ed);
        let body = crate::util::normalize_newlines(&raw);
        let outcome: Result<bool, String> = app::with(|st| {
            st.sticker_dirty = dirty;
            st.apply_sticker_body(&file, &body)
        });
        match outcome {
            Ok(changed) => {
                if changed || !dirty {
                    // 只有新正文已落盘、或贴纸本来就没有未保存输入时才清标记；
                    // 否则（非脏状态或保存被取消）保留 EDIT 的 modified 位，防止旧文本之后被当成新输入写回
                    w::send_msg(ed, w::EM_SETMODIFY, 0, 0);
                }
                if changed {
                    STICKER.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.dirty = false;
                        }
                    });
                    let new_title = crate::util::derive_title(&body);
                    let cur_title = STICKER.with(|s| s.borrow().as_ref().map(|st| st.title.clone()).unwrap_or_default());
                    if new_title != cur_title {
                        STICKER.with(|s| {
                            if let Some(st) = s.borrow_mut().as_mut() {
                                st.title = new_title.clone();
                            }
                        });
                        let tw = w::w(&new_title);
                        w::SetWindowTextW(TOP_HWND.with(|h| h.get()), tw.as_ptr());
                    }
                }
                if let Some(main) = crate::gui::global_hwnd() {
                    if !CLOSING_WITH_APP.with(|c| c.get()) && (w::IsWindowVisible(main) != 0 || app::peek(|st| st.open_file.as_deref() == Some(file.as_str()))) {
                        crate::wndproc::sync_main_after_sticker(main, &file);
                    }
                }
                true
            }
            Err(_) => false,
        }
    }
}

/// 主窗口保存/改写了同一条便签后调用：贴纸没有未保存输入时，把编辑区同步成最新正文。
pub fn sync_from_state(file: &str) {
    unsafe {
        let (ed, dirty, same) = match STICKER.with(|s| s.borrow().as_ref().map(|st| (st.edit, st.dirty, st.file == file))) {
            Some(v) => v,
            None => return,
        };
        if !same || dirty || ed.is_null() || w::IsWindow(ed) == 0 {
            return;
        }
        // 主窗口提交后仍在内存里的正文才是最新版本（磁盘可能还没被重读），优先用它
        let body = app::peek(|st| {
            if !st.trash_view && st.open_file.as_deref() == Some(file) && !st.body_dirty {
                Some(st.body.clone())
            } else {
                st.note_by_file(file).map(crate::io::read_body)
            }
        });
        let Some(body) = body else { return };
        let want = crate::util::to_crlf(&body);
        if w::get_window_text(ed) == want {
            return;
        }
        let mut s: u32 = 0;
        let mut e: u32 = 0;
        w::send_msg(ed, w::EM_GETSEL, &mut s as *mut u32 as usize, &mut e as *mut u32 as isize);
        SUPPRESS_DIRTY.with(|x| x.set(true));
        w::set_window_text(ed, &want);
        w::send_msg(ed, w::EM_SETMODIFY, 0, 0);
        SUPPRESS_DIRTY.with(|x| x.set(false));
        let len = want.encode_utf16().count() as u32;
        w::send_msg(ed, w::EM_SETSEL, s.min(len) as usize, e.min(len) as isize);
        let top = TOP_HWND.with(|h| h.get());
        if !top.is_null() {
            let title = app::peek(|st| st.note_by_file(file).map(|n| n.title.clone()).unwrap_or_default());
            STICKER.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.title = title.clone();
                }
            });
            let tw = w::w(&title);
            w::SetWindowTextW(top, tw.as_ptr());
            w::InvalidateRect(top, std::ptr::null(), 0);
        }
    }
}

/// 便签被移入回收站/彻底删除时，若贴纸正显示它，直接收起贴纸（不再回写）。
pub fn close_if_showing(file: &str) {
    unsafe {
        let same = STICKER.with(|s| s.borrow().as_ref().map(|st| st.file == file).unwrap_or(false));
        if !same {
            return;
        }
        let top = TOP_HWND.with(|h| h.get());
        if !top.is_null() && w::IsWindow(top) != 0 {
            STICKER.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.dirty = false;
                }
            });
            w::DestroyWindow(top);
        }
    }
}

fn back_to_main() {
    let Some(file) = active_file() else { return };
    let _ = save_to_disk();
    close_sticker();
    crate::wndproc::open_note_from_sticker(&file);
}

unsafe extern "system" fn sticker_edit_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { sticker_edit_raw_impl(hwnd, msg, wp, lp) }
}

fn sticker_edit_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        match msg {
            w::WM_KEYDOWN => {
                let ctrl = (w::GetKeyState(w::VK_CONTROL as i32) & 0x8000u16 as i16) != 0;
                let top = TOP_HWND.with(|h| h.get());
                if wp as u32 == w::VK_ESCAPE {
                    if !top.is_null() {
                        w::PostMessageW(top, w::WM_CLOSE, 0, 0);
                    }
                    return 0;
                }
                // Ctrl+S：立即保存
                if ctrl && wp == 0x53 {
                    if !top.is_null() {
                        w::KillTimer(top, TIMER_SAVE);
                        let _ = save_to_disk();
                        w::InvalidateRect(top, std::ptr::null(), 0);
                    }
                    return 0;
                }
            }
            w::WM_CHAR => {
                let top = TOP_HWND.with(|h| h.get());
                if !top.is_null() && wp != 0x7F {
                    STICKER.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.dirty = true;
                        }
                    });
                    w::SetTimer(top, TIMER_SAVE, 900, 0);
                }
            }
            _ => {}
        }
        let old = STICKER.with(|s| s.borrow().as_ref().map(|st| st.old_proc).unwrap_or(0));
        if old != 0 {
            w::CallWindowProcW(old, hwnd, msg, wp, lp)
        } else {
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

unsafe extern "system" fn sticker_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { sticker_raw_impl(hwnd, msg, wp, lp) }
}

fn sticker_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        match msg {
            w::WM_ERASEBKGND => return 1,
            w::WM_PAINT => {
                let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
                let hdc = w::BeginPaint(hwnd, &mut ps);
                paint(hwnd, hdc);
                w::EndPaint(hwnd, &ps);
                return 0;
            }
            w::WM_SIZE => {
                layout(hwnd);
                w::InvalidateRect(hwnd, std::ptr::null(), 1);
                return 0;
            }
            w::WM_CTLCOLOREDIT => {
                let hdc = wp as w::HDC;
                w::SetTextColor(hdc, C::c_text());
                w::SetBkColor(hdc, C::c_input_bg());
                return C::brush_input() as isize;
            }
            w::WM_COMMAND => {
                let id = (wp & 0xFFFF) as i32;
                let code = ((wp >> 16) & 0xFFFF) as u32;
                // EN_CHANGE=0x0300：EDIT 内容任何改动（打字/Delete/粘贴/撤销/剪切）都会发，
                // 不能只靠 WM_CHAR 标脏，否则 Delete 等非字符键的修改关闭时会丢。
                if id == 100 && code == 0x0300 && !SUPPRESS_DIRTY.with(|x| x.get()) {
                    let has = STICKER.with(|s| s.borrow().is_some());
                    if has {
                        STICKER.with(|s| {
                            if let Some(st) = s.borrow_mut().as_mut() {
                                st.dirty = true;
                            }
                        });
                        w::SetTimer(hwnd, TIMER_SAVE, 900, 0);
                    }
                    return 0;
                }
            }
            w::WM_TIMER if wp == TIMER_SAVE => {
                w::KillTimer(hwnd, TIMER_SAVE);
                let _ = save_to_disk();
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            w::WM_TIMER if wp == TIMER_DRAG => {
                drag_update();
                return 0;
            }
            w::WM_LBUTTONDOWN => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let rc = w::client_rect(hwnd);
                if y < sc(TITLE_H) && y >= 0 && x >= 0 && x < rc.w() {
                    let (back, close) = title_buttons(rc.w());
                    if w::PtInRect(&close, w::POINT { x, y }) != 0 {
                        w::PostMessageW(hwnd, w::WM_CLOSE, 0, 0);
                    } else if w::PtInRect(&back, w::POINT { x, y }) != 0 {
                        back_to_main();
                    } else {
                        start_drag(hwnd, 1);
                    }
                } else if x >= rc.w() - sc(GRIP) && y >= rc.h() - sc(GRIP) {
                    start_drag(hwnd, 2);
                }
                return 0;
            }
            w::WM_LBUTTONUP => {
                if DRAG_MODE.with(|d| d.get()) != 0 {
                    drag_update();
                    DRAG_MODE.with(|d| d.set(0));
                    w::KillTimer(hwnd, TIMER_DRAG);
                    w::ReleaseCapture();
                }
                return 0;
            }
            w::WM_CAPTURECHANGED | w::WM_CANCELMODE => {
                DRAG_MODE.with(|d| d.set(0));
                w::KillTimer(hwnd, TIMER_DRAG);
                return 0;
            }
            w::WM_LBUTTONDBLCLK => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                let rc = w::client_rect(hwnd);
                if y >= 0 && y < sc(TITLE_H) && x >= 0 && x < rc.w() - sc(58) {
                    DRAG_MODE.with(|d| d.set(0));
                    w::KillTimer(hwnd, TIMER_DRAG);
                    w::ReleaseCapture();
                    back_to_main();
                }
                return 0;
            }
            w::WM_CLOSE => {
                w::KillTimer(hwnd, TIMER_SAVE);
                DRAG_MODE.with(|d| d.set(0));
                w::KillTimer(hwnd, TIMER_DRAG);
                if !save_to_disk() {
                    // 写盘失败：不关闭窗口，内容仍留在贴纸编辑区，错误原因写入主窗口状态栏
                    let msg = app::peek(|st| st.status.clone());
                    crate::gui::ui().set_status(&msg);
                    if let Some(main) = crate::gui::global_hwnd() {
                        w::InvalidateRect(main, std::ptr::null(), 0);
                    }
                    return 0;
                }
                w::DestroyWindow(hwnd);
                return 0;
            }
            w::WM_DESTROY => {
                w::KillTimer(hwnd, TIMER_SAVE);
                w::KillTimer(hwnd, TIMER_DRAG);
                let _ = save_to_disk();
                STICKER.with(|s| *s.borrow_mut() = None);
                TOP_HWND.with(|h| h.set(std::ptr::null_mut()));
                if let Some(main) = crate::gui::global_hwnd() {
                    if !CLOSING_WITH_APP.with(|c| c.get()) {
                        w::PostMessageW(main, w::WM_COMMAND, 9102, 0);
                    }
                }
                return 0;
            }
            _ => {}
        }
        w::DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn start_drag(hwnd: w::HWND, mode: u8) {
    unsafe {
        let mut pt = w::POINT { x: 0, y: 0 };
        w::GetCursorPos(&mut pt);
        let mut rc: w::RECT = std::mem::zeroed();
        w::GetWindowRect(hwnd, &mut rc);
        DRAG_START.with(|s| s.set((pt.x, pt.y, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)));
        DRAG_MODE.with(|d| d.set(mode));
        w::SetCapture(hwnd);
        w::SetTimer(hwnd, TIMER_DRAG, 15, 0);
    }
}

fn drag_update() {
    unsafe {
        let mode = DRAG_MODE.with(|d| d.get());
        let top = TOP_HWND.with(|h| h.get());
        if mode == 0 || top.is_null() {
            return;
        }
        let mut pt = w::POINT { x: 0, y: 0 };
        w::GetCursorPos(&mut pt);
        let (sx, sy, ox, oy, ow, oh) = DRAG_START.with(|s| s.get());
        let dx = pt.x - sx;
        let dy = pt.y - sy;
        if mode == 1 {
            w::SetWindowPos(top, std::ptr::null_mut(), ox + dx, oy + dy, 0, 0, w::SWP_NOSIZE | w::SWP_NOZORDER | w::SWP_NOACTIVATE);
        } else {
            let nw = (ow + dx).max(sc(220));
            let nh = (oh + dy).max(sc(150));
            w::SetWindowPos(top, std::ptr::null_mut(), ox, oy, nw, nh, w::SWP_NOMOVE | w::SWP_NOZORDER | w::SWP_NOACTIVATE);
            layout(top);
            w::InvalidateRect(top, std::ptr::null(), 0);
        }
    }
}

fn paint(hwnd: w::HWND, hdc: w::HDC) {
    unsafe {
        let rc = w::client_rect(hwnd);
        let (color, title) = STICKER.with(|s| s.borrow().as_ref().map(|st| (st.color, st.title.clone())).unwrap_or((-1, String::new())));
        let bg = sticker_bg(color);
        draw::fill_color(hdc, &rc, bg);
        let outer = w::RECT { left: 0, top: 0, right: rc.w(), bottom: rc.h() };
        draw::round_rect(hdc, &outer, 0, bg, C::c_border());
        let th = sc(TITLE_H);
        let head = w::RECT { left: sc(12), top: 0, right: rc.w() - sc(70), bottom: th };
        draw::text_rect_font(hdc, C::font_ui_bold(), &head, &title, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_text());
        let (back, close) = title_buttons(rc.w());
        draw::text_rect_font(hdc, C::font_small(), &back, "↩", w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
        draw::text_rect_font(hdc, C::font_small(), &close, "✕", w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
        draw::line(hdc, 0, th, rc.w(), th, C::c_border(), 1);
        if color >= 0 && color < 6 {
            let dot = w::RECT { left: rc.right - sc(26), top: rc.bottom - sc(18), right: rc.right - sc(14), bottom: rc.bottom - sc(6) };
            let col = C::COLOR_DOTS[color as usize];
            draw::ellipse(hdc, &dot, col, col);
        }
        // 右下角拖拽提示小三角
        let gx = rc.right - 4;
        let gy = rc.bottom - 4;
        let g = sc(GRIP) - 4;
        draw::line(hdc, gx - g, gy, gx, gy, C::c_dim(), 1);
        draw::line(hdc, gx - g + 4, gy - 4, gx, gy - 4, C::c_dim(), 1);
    }
}
