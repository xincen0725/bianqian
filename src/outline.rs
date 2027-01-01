// 文档大纲：独立工具窗列出当前便签正文里的 H1 / H2 标题，点击条目把主窗口编辑器光标跳到对应行。
// 纯函数 `headings()` 负责扫描；窗口只做展示与跳转，不改正文。
use crate::app;
use crate::draw;
use crate::winapi_glue as w;
use std::cell::{Cell, RefCell};

const CLS_OUTLINE: &str = "BIANQIAN_OUTLINE";
const ID_LIST: i32 = 200;

thread_local! {
    static OUTLINE_HWND: Cell<w::HWND> = const { Cell::new(std::ptr::null_mut()) };
    static OUTLINE_LIST: Cell<w::HWND> = const { Cell::new(std::ptr::null_mut()) };
    static HEADINGS: RefCell<Vec<(usize, u8, String)>> = const { RefCell::new(Vec::new()) };
    /// 主窗口因「关闭到托盘」隐藏时，大纲窗口随它一起隐藏；唤醒主窗口时恢复显示
    static HIDDEN_WITH_MAIN: Cell<bool> = const { Cell::new(false) };
}

fn sc(v: i32) -> i32 {
    crate::gui::dpi_scale(v)
}

/// 扫描正文（LF 内部格式）中的 H1/H2 标题，返回 (0 基行号, 级别, 文本)。
/// 跳过围栏代码块；同时识别 ATX（`# 标题`）与 Setext（下划 `===` / `---`）。
pub fn headings(body: &str) -> Vec<(usize, u8, String)> {
    let lines: Vec<&str> = body.split('\n').collect();
    let mut out: Vec<(usize, u8, String)> = Vec::new();
    let mut in_code = false;
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i];
        let t = raw.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            i += 1;
            continue;
        }
        let trimmed = t.trim_end();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            let rest = trimmed[hashes..].trim();
            let mut text = rest.trim_end_matches('#');
            if text.len() != rest.len() && !text.is_empty() && !text.ends_with(char::is_whitespace) {
                text = rest; // 闭合 # 必须前邻空格才算闭合标记（与 mdview 规则一致）
            }
            let text = text.trim();
            if hashes <= 2 && !text.is_empty() {
                out.push((i, hashes as u8, text.to_string()));
            }
            i += 1;
            continue;
        }
        // Setext：当前行是非空普通文本，下一行是纯 === 或纯 ---
        let cur = raw.trim();
        if !cur.is_empty() && !t.starts_with('-') && !t.starts_with('*') && !t.starts_with("```") && i + 1 < lines.len() {
            let under = lines[i + 1].trim();
            let is_eq = !under.is_empty() && under.chars().all(|c| c == '=');
            let is_dash = !under.is_empty() && under.chars().all(|c| c == '-') && under.len() >= 2;
            if is_eq || is_dash {
                out.push((i, if is_eq { 1 } else { 2 }, cur.to_string()));
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn register_class(hinst: w::HINSTANCE) {
    unsafe {
        let mut cls: w::WNDCLASSW = std::mem::zeroed();
        cls.style = w::CS_DBLCLKS;
        cls.lpfnWndProc = Some(outline_raw);
        cls.hInstance = hinst;
        cls.hCursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        cls.hbrBackground = w::CreateSolidBrush(crate::controls::c_bg());
        cls.lpszClassName = Box::leak(w::w(CLS_OUTLINE).into_boxed_slice()).as_ptr();
        w::RegisterClassW(&cls);
    }
}

fn outline_pos_size(main: w::HWND) -> (i32, i32, i32, i32) {
    unsafe {
        let w_px = sc(280);
        let h_px = sc(380);
        let mut mr: w::RECT = std::mem::zeroed();
        if main.is_null() || w::GetWindowRect(main, &mut mr) == 0 {
            return (120, 120, w_px, h_px);
        }
        let mut rc = w::RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let _ = w::SystemParametersInfoW(0x0030, 0, &mut rc as *mut w::RECT as *mut std::ffi::c_void, 0);
        let x = if mr.right + sc(10) + w_px <= rc.right { mr.right + sc(10) } else { (mr.right - w_px - sc(24)).max(rc.left) };
        let y = (mr.top + sc(96)).min((rc.bottom - h_px).max(rc.top));
        (x.max(rc.left), y, w_px, h_px)
    }
}

fn ensure_window(main: w::HWND) -> w::HWND {
    unsafe {
        let cur = OUTLINE_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 {
            return cur;
        }
        let inst = w::GetModuleHandleW(std::ptr::null());
        let (x, y, w_px, h_px) = outline_pos_size(main);
        let title = w::w("文档大纲");
        let hwnd = w::CreateWindowExW(
            w::WS_EX_TOOLWINDOW,
            w::w(CLS_OUTLINE).as_ptr(),
            title.as_ptr(),
            w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU | w::WS_THICKFRAME,
            x, y, w_px, h_px,
            w::NULL_HWND, w::NULL_MENU, inst, std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return hwnd;
        }
        OUTLINE_HWND.with(|h| h.set(hwnd));
        crate::wndproc::set_titlebar_dark_pub(hwnd, crate::controls::is_dark());
        hwnd
    }
}

fn layout_list(hwnd: w::HWND) {
    unsafe {
        let lb = OUTLINE_LIST.with(|h| h.get());
        if lb.is_null() || w::IsWindow(lb) == 0 {
            return;
        }
        let rc = w::client_rect(hwnd);
        let pad = sc(20);
        let list_w = (rc.w() - sc(8)).max(sc(80));
        let list_h = (rc.h() - pad - sc(6)).max(sc(40));
        w::MoveWindow(lb, sc(4), pad, list_w, list_h, 1);
    }
}

/// 切换大纲窗口显示/隐藏（命令 4016 / Ctrl+Shift+O / 「更多」菜单）。
pub fn toggle(main: w::HWND) {
    unsafe {
        let cur = OUTLINE_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 && w::IsWindowVisible(cur) != 0 {
            w::ShowWindow(cur, w::SW_HIDE);
            crate::gui::ui().set_status("已收起文档大纲");
            return;
        }
        let hwnd = ensure_window(main);
        if hwnd.is_null() {
            crate::gui::ui().set_status("打开文档大纲失败");
            return;
        }
        let (x, y, w_px, h_px) = outline_pos_size(main);
        w::SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w_px, h_px, w::SWP_NOZORDER | w::SWP_NOACTIVATE);
        crate::wndproc::set_titlebar_dark_pub(hwnd, crate::controls::is_dark());
        layout_list(hwnd);
        // 必须先显示再 refresh：refresh 只在窗口可见时填列表，隐藏状态下 IsWindowVisible 为 0 会直接返回
        w::ShowWindow(hwnd, w::SW_SHOWNOACTIVATE);
        refresh();
        w::InvalidateRect(hwnd, std::ptr::null(), 1);
        let n = HEADINGS.with(|h| h.borrow().len());
        crate::gui::ui().set_status(&if n == 0 {
            "文档大纲：当前便签没有 H1/H2 标题（用「# 标题」「## 小节」书写）".to_string()
        } else {
            format!("文档大纲已打开：共 {n} 个 H1/H2 标题，点击条目跳转")
        });
    }
}

/// 主窗口隐藏到托盘时调用：大纲若开着，一并隐藏并记住，等主窗口被唤醒时恢复。
pub fn hide_with_main() {
    unsafe {
        let cur = OUTLINE_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 && w::IsWindowVisible(cur) != 0 {
            HIDDEN_WITH_MAIN.with(|f| f.set(true));
            w::ShowWindow(cur, w::SW_HIDE);
        }
    }
}

/// 主窗口被唤醒（托盘 / 全局热键 / 再次启动）时调用：把 hide_with_main 隐藏的大纲恢复出来。
pub fn restore_with_main() {
    unsafe {
        if !HIDDEN_WITH_MAIN.with(|f| f.get()) {
            return;
        }
        HIDDEN_WITH_MAIN.with(|f| f.set(false));
        let cur = OUTLINE_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 {
            let main = crate::gui::global_hwnd().unwrap_or(std::ptr::null_mut());
            let (x, y, w_px, h_px) = outline_pos_size(main);
            w::SetWindowPos(cur, std::ptr::null_mut(), x, y, w_px, h_px, w::SWP_NOZORDER | w::SWP_NOACTIVATE);
            w::ShowWindow(cur, w::SW_SHOWNOACTIVATE);
            refresh();
        }
    }
}

/// 按当前打开的便签刷新大纲列表；窗口没显示时直接返回，不做任何解析。
pub fn refresh_if_open() {
    let visible = OUTLINE_HWND.with(|h| {
        let x = h.get();
        !x.is_null() && unsafe { w::IsWindow(x) } != 0 && unsafe { w::IsWindowVisible(x) } != 0
    });
    if visible {
        refresh();
    }
}

/// 当前已打开的便签（回收站视图或无打开便签时为空）。
fn refresh() {
    let visible = OUTLINE_HWND.with(|h| {
        let x = h.get();
        !x.is_null() && unsafe { w::IsWindow(x) } != 0 && unsafe { w::IsWindowVisible(x) } != 0
    });
    if !visible {
        return;
    }
    let body = app::peek(|st| if st.trash_view { String::new() } else { st.body.clone() });
    let list = headings(&body);
    unsafe {
        let lb = OUTLINE_LIST.with(|h| h.get());
        if lb.is_null() || w::IsWindow(lb) == 0 {
            return;
        }
        w::send_msg(lb, w::WM_SETREDRAW, 0, 0);
        w::send_msg(lb, w::LB_RESETCONTENT, 0, 0);
        for (_, level, text) in &list {
            let label = if *level == 1 { format!("H1  {text}") } else { format!("    H2  {text}") };
            let ws = w::w(&label);
            w::send_msg(lb, w::LB_ADDSTRING, 0, ws.as_ptr() as isize);
        }
        w::send_msg(lb, w::LB_SETCURSEL, (-1isize) as usize, 0);
        w::send_msg(lb, w::WM_SETREDRAW, 1, 0);
        w::InvalidateRect(lb, std::ptr::null(), 1);
    }
    HEADINGS.with(|h| *h.borrow_mut() = list);
}

fn jump_to(index: usize) {
    let target = HEADINGS.with(|h| h.borrow().get(index).cloned());
    let Some((line_idx, level, text)) = target else { return };
    crate::wndproc::outline_jump(line_idx, level, &text);
}

pub fn destroy_if_any() {
    unsafe {
        let cur = OUTLINE_HWND.with(|h| h.get());
        if !cur.is_null() && w::IsWindow(cur) != 0 {
            w::DestroyWindow(cur);
        }
        OUTLINE_HWND.with(|h| h.set(std::ptr::null_mut()));
    }
}

unsafe extern "system" fn outline_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { outline_raw_impl(hwnd, msg, wp, lp) }
}

fn outline_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        match msg {
            w::WM_CREATE => {
                let inst = w::GetModuleHandleW(std::ptr::null());
                let lb = w::CreateWindowExW(
                    0,
                    w::w("LISTBOX").as_ptr(),
                    std::ptr::null(),
                    w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::WS_VSCROLL | w::LBS_NOTIFY | w::LBS_NOINTEGRALHEIGHT,
                    0, 0, 10, 10,
                    hwnd, ID_LIST as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(lb, w::WM_SETFONT, crate::controls::font_ui() as usize, 1);
                OUTLINE_LIST.with(|h| h.set(lb));
                layout_list(hwnd);
                return 0;
            }
            w::WM_SIZE => {
                layout_list(hwnd);
                return 0;
            }
            w::WM_ERASEBKGND => return 1,
            w::WM_PAINT => {
                let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
                let hdc = w::BeginPaint(hwnd, &mut ps);
                draw::fill_color(hdc, &w::client_rect(hwnd), crate::controls::c_bg());
                w::EndPaint(hwnd, &ps);
                return 0;
            }
            w::WM_CTLCOLORLISTBOX => {
                let hdc = wp as w::HDC;
                w::SetTextColor(hdc, crate::controls::c_text());
                w::SetBkColor(hdc, crate::controls::c_input_bg());
                return crate::controls::brush_input() as isize;
            }
            w::WM_COMMAND => {
                let id = (wp & 0xFFFF) as i32;
                let code = ((wp >> 16) & 0xFFFF) as usize;
                if id == ID_LIST && (code == 1 || code == 2) {
                    let lb = OUTLINE_LIST.with(|h| h.get());
                    let sel = w::send_msg(lb, w::LB_GETCURSEL, 0, 0);
                    if sel >= 0 {
                        jump_to(sel as usize);
                    }
                }
                return 0;
            }
            w::WM_CLOSE => {
                w::ShowWindow(hwnd, w::SW_HIDE);
                return 0;
            }
            w::WM_DESTROY => {
                OUTLINE_HWND.with(|h| h.set(std::ptr::null_mut()));
                OUTLINE_LIST.with(|h| h.set(std::ptr::null_mut()));
                return 0;
            }
            _ => {}
        }
        w::DefWindowProcW(hwnd, msg, wp, lp)
    }
}
