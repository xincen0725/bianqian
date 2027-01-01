// 窗口过程与消息分发：主窗口、自绘卡片列表、标签抽屉、文档标题栏、Markdown 预览、模态对话框
use crate::app;
use crate::controls as C;
use crate::draw;
use crate::gui::{MainUi, ui};
use crate::mdview;
use crate::winapi_glue as w;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

const CLS_MAIN: &str = "BIANQIAN_MAIN";
const CLS_PANEL: &str = "BIANQIAN_PANEL";
const CLS_PREVIEW: &str = "BIANQIAN_PREVIEW";
const CLS_LISTVIEW: &str = "BIANQIAN_LISTVIEW";
const CLS_DOCBAR: &str = "BIANQIAN_DOCBAR";
const CLS_DIALOG: &str = "BIANQIAN_DIALOG";

static TOOLBAR_HOVER: AtomicI32 = AtomicI32::new(-1);
static TOOLBAR_PRESSED: AtomicI32 = AtomicI32::new(-1);
static IS_DRAGGING_SPLIT: AtomicBool = AtomicBool::new(false);
static IS_DRAGGING_SPLIT_PREVIEW: AtomicBool = AtomicBool::new(false);
static SUPPRESS_SEARCH_CHANGE: AtomicBool = AtomicBool::new(false);
static IS_QUITTING: AtomicBool = AtomicBool::new(false);
static TIP_ACTIVE: AtomicBool = AtomicBool::new(false);
static TIP_ANCHOR_X: AtomicI32 = AtomicI32::new(0);
/// 标签面板上沿（标签头部顶部 6 逻辑像素的抓取带）拖拽调高；0 = 没拖，2 = 正在拖标签抽屉
static DRAG_KIND: AtomicI32 = AtomicI32::new(0);
static DRAG_ACCUM: AtomicI32 = AtomicI32::new(0);

thread_local! {
    static LIST_SCROLL: Cell<i32> = const { Cell::new(0) };
    static LIST_SEL: Cell<i32> = const { Cell::new(0) };
    static LIST_HOVER: Cell<i32> = const { Cell::new(-1) };
    static PREVIEW_SCROLL: Cell<i32> = const { Cell::new(0) };
    static PREVIEW_MAX_SCROLL: Cell<i32> = const { Cell::new(0) };
}

pub fn register_classes(hinst: w::HINSTANCE) {
    unsafe {
        let cursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        let icon = crate::tray::load_app_icon();

        let mk = |name: &str, proc: unsafe extern "system" fn(w::HWND, u32, usize, isize) -> isize, bg: w::HBRUSH, cursor: w::HCURSOR| {
            let mut cls: w::WNDCLASSW = std::mem::zeroed();
            // CS_HREDRAW | CS_VREDRAW：窗口尺寸变化时整窗重绘，避免工具栏/状态栏留下旧像素残影
            cls.style = w::CS_DBLCLKS | w::CS_HREDRAW | w::CS_VREDRAW;
            cls.lpfnWndProc = Some(proc);
            cls.hInstance = hinst;
            cls.hCursor = cursor;
            cls.hIcon = icon;
            cls.hbrBackground = bg;
            cls.lpszClassName = Box::leak(w::w(name).into_boxed_slice()).as_ptr();
            w::RegisterClassW(&cls);
        };
        let arrow = cursor;
        mk(CLS_MAIN, main_raw, C::brush_bg(), arrow);
        mk(CLS_PANEL, tags_raw, std::ptr::null_mut(), arrow);
        mk(CLS_PREVIEW, preview_raw, std::ptr::null_mut(), arrow);
        mk(CLS_LISTVIEW, cardlist_raw, std::ptr::null_mut(), arrow);
        mk(CLS_DOCBAR, docbar_raw, std::ptr::null_mut(), arrow);
        mk(CLS_DIALOG, modal_raw, C::brush_bg(), arrow);
    }
}

// ---------------------------------------------------------------
// 主题、窗口几何与系统配置辅助
// ---------------------------------------------------------------

fn system_light_theme() -> bool {
    unsafe {
        let sub = w::w("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let val = w::w("AppsUseLightTheme");
        let mut hk: w::HANDLE = std::ptr::null_mut();
        if w::RegOpenKeyExW(w::HKEY_CURRENT_USER, sub.as_ptr(), 0, w::KEY_READ, &mut hk) != 0 {
            return true;
        }
        let mut data: u32 = 1;
        let mut sz: u32 = 4;
        let mut ty: u32 = 0;
        let r = w::RegQueryValueExW(hk, val.as_ptr(), std::ptr::null_mut(), &mut ty, &mut data as *mut u32 as *mut u8, &mut sz);
        w::RegCloseKey(hk);
        if r != 0 || data == 0 { false } else { true }
    }
}

pub fn resolve_dark_mode(pref_mode: u8) -> bool {
    match pref_mode {
        1 => false,
        2 => true,
        _ => !system_light_theme(),
    }
}

pub fn apply_theme_mode(hwnd: w::HWND) {
    let mode = app::with(|st| st.prefs.dark_mode);
    let dark = resolve_dark_mode(mode);
    C::set_dark_mode(dark);
    set_titlebar_dark(hwnd, dark);
    unsafe {
        let flags = 0x0001 | 0x0004 | 0x0100 | 0x0080 | 0x0400;
        for h in [hwnd, ui().search, ui().edit, ui().list, ui().tags, ui().docbar, ui().preview] {
            if !h.is_null() && w::IsWindow(h) != 0 {
                w::RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), flags);
            }
        }
    }
}

fn set_titlebar_dark(hwnd: w::HWND, dark: bool) {
    unsafe {
        let v: i32 = if dark { 1 } else { 0 };
        for h in [hwnd, ui().edit, ui().search] {
            if !h.is_null() && w::IsWindow(h) != 0 {
                let _ = w::DwmSetWindowAttribute(h, w::DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const i32 as *const std::ffi::c_void, 4);
            }
        }
        let edit_h = ui().edit;
        if !edit_h.is_null() && w::IsWindow(edit_h) != 0 {
            if dark {
                let t = w::w("DarkMode_Explorer");
                w::SetWindowTheme(edit_h, t.as_ptr(), std::ptr::null());
            } else {
                w::SetWindowTheme(edit_h, std::ptr::null(), std::ptr::null());
            }
        }
        if w::DwmSetWindowAttribute(hwnd, w::DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const i32 as *const std::ffi::c_void, 4) != 0 {
            let _ = w::DwmSetWindowAttribute(hwnd, 19, &v as *const i32 as *const std::ffi::c_void, 4);
        }
        // 触发非客户区边框重绘；必须带 SWP_NOACTIVATE：启动时重绘深色标题栏不能把窗口激活抢前台
        w::SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, w::SWP_NOMOVE | w::SWP_NOSIZE | w::SWP_NOZORDER | w::SWP_NOACTIVATE | w::SWP_FRAMECHANGED);
    }
}

/// 对任意窗口（模态对话框、速记窗）应用深色标题栏；与主窗口共用同一套降级策略
pub fn set_titlebar_dark_pub(hwnd: w::HWND, dark: bool) {
    unsafe {
        if hwnd.is_null() || w::IsWindow(hwnd) == 0 {
            return;
        }
        let v: i32 = if dark { 1 } else { 0 };
        if w::DwmSetWindowAttribute(hwnd, w::DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const i32 as *const std::ffi::c_void, 4) != 0 {
            let _ = w::DwmSetWindowAttribute(hwnd, 19, &v as *const i32 as *const std::ffi::c_void, 4);
        }
        w::SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, w::SWP_NOMOVE | w::SWP_NOSIZE | w::SWP_NOZORDER | w::SWP_NOACTIVATE | w::SWP_FRAMECHANGED);
    }
}

/// 弹菜单前统一套深色主题（uxtheme 序号调用，旧系统自动降级为浅色菜单）
pub fn apply_menu_theme() {
    crate::tray::apply_dark_menu(C::is_dark());
}

pub fn sanitize_window_pos(x: i32, y: i32, w_px: i32, h_px: i32) -> (i32, i32, i32, i32) {
    unsafe {
        struct Acc { rects: Vec<w::RECT> }
        unsafe extern "system" fn mon_cb(hm: *mut std::ffi::c_void, _hdc: w::HDC, _rc: *mut w::RECT, data: isize) -> w::BOOL {
            unsafe { mon_cb_inner(hm, data) }
        }
        fn mon_cb_inner(hm: *mut std::ffi::c_void, data: isize) -> w::BOOL {
            unsafe {
                let acc = &mut *(data as *mut Acc);
                let mut mi: w::MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<w::MONITORINFO>() as u32;
                if w::GetMonitorInfoW(hm, &mut mi) != 0 {
                    acc.rects.push(mi.rcWork);
                }
            }
            1
        }
        let mut acc = Acc { rects: Vec::new() };
        w::EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), mon_cb, &mut acc as *mut Acc as isize);
        let ww = w_px.clamp(680, 4000);
        let wh = h_px.clamp(460, 4000);
        let overlaps = acc.rects.iter().any(|r| {
            let ox0 = x.max(r.left);
            let oy0 = y.max(r.top);
            let ox1 = (x + ww).min(r.right);
            let oy1 = (y + wh).min(r.bottom);
            ox1 - ox0 >= 80 && oy1 - oy0 >= 40
        });
        if overlaps {
            return (x, y, ww, wh);
        }
        let r = acc.rects.first().copied().unwrap_or(w::RECT { left: 0, top: 0, right: 1920, bottom: 1040 });
        let nx = (r.left + 80).clamp(r.left, (r.right - ww).max(r.left));
        let ny = (r.top + 60).clamp(r.top, (r.bottom - wh).max(r.top));
        (nx, ny, ww.min(r.right - r.left), wh.min(r.bottom - r.top))
    }
}

pub fn apply_window_topmost(hwnd: w::HWND, topmost: bool) {
    unsafe {
        let after: w::HWND = if topmost { (-1isize) as w::HWND } else { (-2isize) as w::HWND };
        w::SetWindowPos(hwnd, after, 0, 0, 0, 0, w::SWP_NOMOVE | w::SWP_NOSIZE | w::SWP_NOACTIVATE);
    }
}

pub fn msgbox_yesno_safe(hwnd: w::HWND, title: &str, text: &str) -> bool {
    unsafe {
        let t = w::w(title);
        let b = w::w(text);
        w::MessageBoxW(hwnd, b.as_ptr(), t.as_ptr(), w::MB_YESNO | w::MB_ICONQUESTION | w::MB_DEFBUTTON2) == w::IDYES as i32
    }
}

pub fn msgbox_info_w(hwnd: w::HWND, title: &str, text: &str) {
    unsafe {
        let t = w::w(title);
        let b = w::w(text);
        w::MessageBoxW(hwnd, b.as_ptr(), t.as_ptr(), 0x00000040);
    }
}

// ---------------------------------------------------------------
// 编辑器与状态同步核心函数
// ---------------------------------------------------------------

fn read_editor_to_state() {
    if !ui().edit.is_null() && unsafe { w::IsWindow(ui().edit) } != 0 {
        let raw = w::get_window_text(ui().edit);
        app::with(|st| st.body = crate::util::normalize_newlines(&raw));
    }
}

fn fill_editor_from_state() {
    let body = app::with(|st| crate::util::to_crlf(&st.body));
    unsafe {
        if !ui().edit.is_null() && w::IsWindow(ui().edit) != 0 {
            w::set_window_text(ui().edit, &body);
            w::send_msg(ui().edit, w::EM_SETMODIFY, 0, 0);
            w::send_msg(ui().edit, w::EM_EMPTYUNDOBUFFER, 0, 0);
        }
    }
    crate::outline::refresh_if_open();
}

fn list_select_open_index() {
    let (vis, open_f) = app::with(|st| (st.visible(), st.open_file.clone()));
    let pos = open_f.as_ref().and_then(|of| vis.iter().position(|n| &n.file == of)).map(|p| p as i32).unwrap_or(if vis.is_empty() { -1 } else { 0 });
    LIST_SEL.with(|s| s.set(pos));
    ensure_list_selection_visible();
}

fn list_total_content_h() -> i32 {
    let n = draw::card_views_len() as i32;
    12 + n * draw::card_item_pitch()
}

fn ensure_list_selection_visible() {
    let sel = LIST_SEL.with(|s| s.get());
    if sel < 0 {
        return;
    }
    let pitch = draw::card_item_pitch();
    let view_h = unsafe { w::client_rect(ui().list).h() }.max(40) - if app::with(|st| st.trash_view) { 42 } else { 0 };
    let top = 6 + sel * pitch - LIST_SCROLL.with(|s| s.get());
    let bot = top + pitch;
    let cur_s = LIST_SCROLL.with(|s| s.get());
    let mut next_s = cur_s;
    if top < 4 {
        next_s = (6 + sel * pitch - 4).max(0);
    } else if bot > view_h {
        next_s = (6 + (sel + 1) * pitch - view_h).max(0);
    }
    let max_s = (list_total_content_h() - view_h).max(0);
    next_s = next_s.clamp(0, max_s);
    if next_s != cur_s {
        LIST_SCROLL.with(|s| s.set(next_s));
    }
}

pub fn refresh_list(_ui: &MainUi, keep_sel: bool) {
    draw::rebuild_card_cache();
    if !keep_sel {
        LIST_SEL.with(|s| s.set(0));
        LIST_SCROLL.with(|s| s.set(0));
    } else {
        list_select_open_index();
    }
    unsafe { w::InvalidateRect(ui().list, std::ptr::null(), 0); }
}

/// 提交编辑器正文；返回 true 表示「可以安全继续」（无待存内容或已成功写盘）。
/// 所有会丢弃编辑器缓冲 / 切换对象 / 关闭窗口的路径都必须先过这道门禁。
fn fallible_commit_current() -> bool {
    read_editor_to_state();
    let ok = app::with(|st| st.prepare_switch().is_ok());
    if ok {
        // 主窗口保存了正文：同一条便签若开在桌面贴纸上，让贴纸同步到最新内容
        if let Some(of) = app::peek(|st| if st.trash_view { None } else { st.open_file.clone() }) {
            crate::sticker::sync_from_state(&of);
        }
        draw::rebuild_card_cache();
        list_select_open_index();
        unsafe {
            w::InvalidateRect(ui().list, std::ptr::null(), 0);
            w::InvalidateRect(ui().tags, std::ptr::null(), 0);
            w::InvalidateRect(ui().docbar, std::ptr::null(), 0);
            w::InvalidateRect(ui().preview, std::ptr::null(), 0);
            w::InvalidateRect(ui().hwnd, std::ptr::null(), 0);
        }
        ui().sync_title();
    } else {
        // 保存失败：把失败原因顶到状态栏并让主窗口立刻重绘，绝不静默吞掉
        unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
    }
    ok
}

fn clear_filter_keep_box(filter_keep: Option<String>) {
    SUPPRESS_SEARCH_CHANGE.store(true, Ordering::SeqCst);
    unsafe { w::set_window_text(ui().search, filter_keep.as_deref().unwrap_or("")); }
    SUPPRESS_SEARCH_CHANGE.store(false, Ordering::SeqCst);
}

/// 只清空右侧编辑区显示（不动磁盘、不动索引）；调用前必须已经通过保存门禁
fn clear_editor_view() {
    app::with(|st| {
        st.open_file = None;
        st.body.clear();
        st.body_dirty = false;
    });
    fill_editor_from_state();
}

/// 切换当前打开的便签：先过保存门禁，保存失败就不切（正文仍在编辑器里，不丢稿）
fn switch_open_note(file: &str, focus_edit_after: bool) -> bool {
    if !fallible_commit_current() {
        return false;
    }
    open_note_for_ui(file, focus_edit_after);
    true
}

/// 保证当前有打开的便签（若当前未打开或不在可见列表内，且可见列表非空，则打开第一条；若可见列表为空则清空右侧）
fn ensure_open_valid_note() {
    let (open_in_vis, first_vis, vis_empty) = app::with(|st| {
        let vis = st.visible();
        let inside = st.open_file.as_ref().map(|of| vis.iter().any(|n| &n.file == of)).unwrap_or(false);
        (inside, vis.first().map(|n| n.file.clone()), vis.is_empty())
    });
    if open_in_vis || vis_empty {
        return;
    }
    if let Some(f) = first_vis {
        switch_open_note(&f, false);
    }
}

fn open_note_for_ui(file: &str, focus_edit_after: bool) {
    app::with(|st| st.open_note(file));
    PREVIEW_SCROLL.with(|s| s.set(0));
    fill_editor_from_state();
    draw::rebuild_card_cache();
    list_select_open_index();
    ui().layout();
    ui().sync_title();
    ui().redraw_all();
    if focus_edit_after {
        unsafe { w::SetFocus(ui().edit); }
    }
}

fn open_list_index(idx: i32, focus_edit_after: bool) {
    let file = app::with(|st| st.visible().get(idx as usize).map(|n| n.file.clone()));
    let Some(f) = file else { return; };
    LIST_SEL.with(|s| s.set(idx));
    // 回收站视图：点击条目时右侧应跟着换成该条目的信息（原实现走 open_note 对已删除便签直接返回，
    // 导致点第 2 条右侧仍显示第 1 条）。
    if app::peek(|st| st.trash_view) {
        open_trash_preview(&f);
        unsafe { w::InvalidateRect(ui().list, std::ptr::null(), 0); }
        return;
    }
    let same = app::peek(|st| st.open_file.as_deref() == Some(f.as_str())) && !app::peek(|st| st.trash_view);
    if !same {
        if !switch_open_note(&f, focus_edit_after) {
            unsafe { w::InvalidateRect(ui().list, std::ptr::null(), 0); }
            return;
        }
    } else if focus_edit_after {
        unsafe { w::SetFocus(ui().edit); }
    }
    unsafe { w::InvalidateRect(ui().list, std::ptr::null(), 0); }
}

/// 回收站视图下把某个已删除条目的摘要信息显示到右侧编辑区
fn open_trash_preview(file: &str) {
    let (title, size) = app::peek(|st| {
        match st.note_by_file(file) {
            Some(n) => (n.title.clone(), crate::io::read_body(n).len()),
            None => (String::new(), 0),
        }
    });
    if title.is_empty() {
        return;
    }
    app::with(|st| {
        st.open_file = Some(file.to_string());
        st.preview_mode = 0;
        st.body_dirty = false;
        st.body = format!(
            "回收站便签：{title}\n\n正文大小 {size} 字节。如需查看全文，可点击下方「恢复选中」后再查看。"
        );
    });
    fill_editor_from_state();
    ui().layout();
    ui().sync_title();
    ui().redraw_all();
}

// ---------------------------------------------------------------
// 主窗口过程
// ---------------------------------------------------------------

unsafe extern "system" fn main_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { main_raw_impl(hwnd, msg, wp, lp) }
}

fn main_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    // UI_BOX 尚未挂接（CreateWindowExW 同步派发早期消息阶段），直接走默认窗口过程，避免空引用
    if crate::gui::try_ui().is_none() {
        return unsafe { w::DefWindowProcW(hwnd, msg, wp, lp) };
    }
    main_wndproc(hwnd, msg, wp, lp)
}

pub fn main_wndproc(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { main_wndproc_inner(hwnd, msg, wp, lp) }
}

fn main_wndproc_inner(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    match msg {
        w::WM_COMMAND => return on_command(hwnd, wp, lp),
        w::WM_DROPFILES => {
            handle_dropped_files(hwnd, wp as w::HDROP);
            return 0;
        }
        w::WM_KEYDOWN if find_bar_visible() => {
            // 查找条开着时，无论焦点在主窗口哪个子控件，Esc/Enter/F3 都按查找语义处理
            if find_bar_handle_key(wp) {
                return 0;
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_SIZE => {
            ui().layout();
            w::InvalidateRect(ui().preview, std::ptr::null(), 0);
            return 0;
        }
        w::WM_ERASEBKGND => {
            let hdc = wp as w::HDC;
            let mut rc: w::RECT = std::mem::zeroed();
            w::GetClipBox(hdc, &mut rc);
            if rc.right > rc.left && rc.bottom > rc.top {
                draw::fill_color(hdc, &rc, C::c_bg());
            }
            return 1;
        }
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            paint_main(hwnd, hdc, ps.rcPaint);
            w::EndPaint(hwnd, &ps);
            return 0;
        }
        w::WM_DRAWITEM => {
            let di: *const w::DRAWITEMSTRUCT = lp as _;
            if !di.is_null() {
                draw_dialog_button(&*di);
            }
            return 1;
        }
        w::WM_MOUSEMOVE => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            if y >= 0 && y < crate::gui::toolbar_h() {
                let hit = draw::toolbar_hit_at(x, y).map(|(i, _)| i as i32).unwrap_or(-1);
                if hit != TOOLBAR_HOVER.load(Ordering::Relaxed) {
                    TOOLBAR_HOVER.store(hit, Ordering::Relaxed);
                    w::KillTimer(hwnd, C::TIMER_TOOLTIP);
                    if hit >= 0 {
                        w::SetTimer(hwnd, C::TIMER_TOOLTIP, 450, 0);
                    } else {
                        TIP_ACTIVE.store(false, Ordering::SeqCst);
                    }
                    w::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                let mut tme: w::TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<w::TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = w::TME_LEAVE;
                tme.hwndTrack = hwnd;
                w::TrackMouseEvent(&tme);
            } else {
                if TOOLBAR_HOVER.load(Ordering::Relaxed) != -1 || TIP_ACTIVE.load(Ordering::SeqCst) {
                    TOOLBAR_HOVER.store(-1, Ordering::Relaxed);
                    TIP_ACTIVE.store(false, Ordering::SeqCst);
                    w::KillTimer(hwnd, C::TIMER_TOOLTIP);
                    w::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }

            if IS_DRAGGING_SPLIT.load(Ordering::Relaxed) {
                let new_w = (x - 2).clamp(210, (w::client_rect(hwnd).w() - 320).max(210));
                app::with(|st| st.prefs.list_w = new_w);
                ui().layout();
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            if DRAG_KIND.load(Ordering::Relaxed) == 2 {
                // 向上拖变大（y 变小），向下拖变小；布局把 tag_h 夹在 [76, 窗高/3]
                let dy = y - DRAG_ACCUM.load(Ordering::Relaxed);
                if dy != 0 {
                    let before = app::with(|st| st.prefs.tag_h);
                    let after = (before - dy).clamp(crate::gui::dpi_scale(76), (w::client_rect(hwnd).h() / 3).max(crate::gui::dpi_scale(140)));
                    if after != before {
                        app::with(|st| st.prefs.tag_h = after);
                        ui().layout();
                        w::InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                    DRAG_ACCUM.store(y, Ordering::Relaxed);
                }
                return 0;
            }
            if IS_DRAGGING_SPLIT_PREVIEW.load(Ordering::Relaxed) {
                let list_w = app::with(|st| st.prefs.list_w);
                let total = (w::client_rect(hwnd).w() - list_w - 4).max(200);
                let ratio = ((x - list_w - 4) as f32 / total as f32).clamp(0.25, 0.75);
                SPLIT_RATIO.with(|r| r.set(ratio));
                // 记进 prefs，松手时统一落盘（拖动中不写盘，避免频繁 IO）
                app::with(|st| st.prefs.split_ratio = ratio);
                ui().layout();
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_MOUSELEAVE => {
            TOOLBAR_HOVER.store(-1, Ordering::Relaxed);
            TIP_ACTIVE.store(false, Ordering::SeqCst);
            w::KillTimer(hwnd, C::TIMER_TOOLTIP);
            w::InvalidateRect(hwnd, std::ptr::null(), 0);
            return 0;
        }
        w::WM_LBUTTONDOWN => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            TIP_ACTIVE.store(false, Ordering::SeqCst);
            // 状态栏点击清除筛选按钮检测
            if y >= w::client_rect(hwnd).h() - crate::gui::status_h() {
                handle_statusbar_click(hwnd, x);
                return 0;
            }
            if y >= 0 && y < crate::gui::toolbar_h() {
                let hit = draw::toolbar_hit_at(x, y).map(|(i, _)| i as i32).unwrap_or(-1);
                // 只有按在真实按钮上才捕获鼠标；按在工具栏空白处若也 SetCapture，
                // 抬起时 pressed=-1 不会走到 ReleaseCapture，主窗口会一直持有捕获，
                // 之后标签面板、列表、右键菜单全部收不到鼠标消息（程序却是响应的）。
                if hit >= 0 {
                    TOOLBAR_PRESSED.store(hit, Ordering::Relaxed);
                    w::SetCapture(hwnd);
                    w::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                return 0;
            }
            // 搜索框右侧 × 按钮命中
            let lw = app::with(|st| st.prefs.list_w);
            if x >= lw - 32 && x <= lw - 8 && y >= crate::gui::toolbar_h() + crate::gui::dpi_scale(6) && y <= crate::gui::toolbar_h() + crate::gui::dpi_scale(6) + crate::gui::dpi_scale(crate::gui::SEARCH_H) {
                if w::get_window_text(ui().search).is_empty() == false {
                    clear_filter_keep_box(Some(String::new()));
                    app::with(|st| st.filter.clear());
                    ui().rebuild_list(true);
                    ui().redraw_all();
                    ensure_open_valid_note();
                    ui().set_status("已清除搜索关键词");
                    return 0;
                }
            }
            // 分隔条拖拽
            if x >= lw && x <= lw + 4 && y > crate::gui::toolbar_h() {
                IS_DRAGGING_SPLIT.store(true, Ordering::Relaxed);
                w::SetCapture(hwnd);
                return 0;
            }
            if app::with(|st| st.preview_mode == 2) {
                let split_x = split_preview_divider_x(&w::client_rect(hwnd));
                if x >= split_x - 3 && x <= split_x + 4 {
                    IS_DRAGGING_SPLIT_PREVIEW.store(true, Ordering::Relaxed);
                    w::SetCapture(hwnd);
                    return 0;
                }
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_LBUTTONUP => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            if IS_DRAGGING_SPLIT.load(Ordering::Relaxed) || IS_DRAGGING_SPLIT_PREVIEW.load(Ordering::Relaxed) {
                IS_DRAGGING_SPLIT.store(false, Ordering::Relaxed);
                IS_DRAGGING_SPLIT_PREVIEW.store(false, Ordering::Relaxed);
                DRAG_KIND.store(0, Ordering::Relaxed);
                w::ReleaseCapture();
                app::with(|st| st.save_prefs());
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            if DRAG_KIND.load(Ordering::Relaxed) == 2 {
                // 松开：落盘 prefs.tag_h；若这次按下后没有移动过（只是点了一下标签面板附近空白），不改高度
                DRAG_KIND.store(0, Ordering::Relaxed);
                w::ReleaseCapture();
                app::with(|st| st.save_prefs());
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            let pressed = TOOLBAR_PRESSED.swap(-1, Ordering::Relaxed);
            if pressed >= 0 {
                w::ReleaseCapture();
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                let hit = draw::toolbar_hit_at(x, y).map(|(i, _)| i as i32).unwrap_or(-1);
                if hit == pressed && hit >= 0 {
                    if let Some((_, action)) = draw::toolbar_hit_at(x, y) {
                        toolbar_action(hwnd, action);
                    }
                }
                return 0;
            }
            // 兜底：只要主窗口此刻还拿着捕获就释放，绝不把鼠标扣在主窗口上
            if w::GetCapture() == hwnd {
                w::ReleaseCapture();
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_CAPTURECHANGED | w::WM_CANCELMODE => {
            TOOLBAR_PRESSED.store(-1, Ordering::Relaxed);
            IS_DRAGGING_SPLIT.store(false, Ordering::Relaxed);
            IS_DRAGGING_SPLIT_PREVIEW.store(false, Ordering::Relaxed);
            DRAG_KIND.store(0, Ordering::Relaxed);
            return 0;
        }
        w::WM_SETCURSOR => {
            let mut pt: w::POINT = std::mem::zeroed();
            w::GetCursorPos(&mut pt);
            w::ScreenToClient(hwnd, &mut pt);
            let lw = app::with(|st| st.prefs.list_w);
            if pt.x >= lw && pt.x <= lw + 4 && pt.y > crate::gui::toolbar_h() && pt.y < w::client_rect(hwnd).h() - crate::gui::status_h() {
                w::SetCursor(w::LoadCursorW(std::ptr::null_mut(), w::IDC_SIZEWE as *const u16));
                return 1;
            }
            if app::with(|st| st.preview_mode == 2) {
                let split_x = split_preview_divider_x(&w::client_rect(hwnd));
                if pt.x >= split_x - 3 && pt.x <= split_x + 4 && pt.y > crate::gui::toolbar_h() {
                    w::SetCursor(w::LoadCursorW(std::ptr::null_mut(), w::IDC_SIZEWE as *const u16));
                    return 1;
                }
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_CTLCOLOREDIT => {
            let hdc = wp as w::HDC;
            w::SetTextColor(hdc, C::c_text());
            w::SetBkColor(hdc, C::c_input_bg());
            return C::brush_input() as isize;
        }
        w::WM_CTLCOLORSTATIC => {
            let hdc = wp as w::HDC;
            w::SetTextColor(hdc, C::c_dim());
            w::SetBkMode(hdc, w::TRANSPARENT);
            w::SetBkColor(hdc, C::c_bg());
            return C::brush_bg() as isize;
        }
        w::WM_CTLCOLORBTN => {
            let hdc = wp as w::HDC;
            w::SetTextColor(hdc, C::c_text());
            w::SetBkColor(hdc, C::c_bg());
            return C::brush_bg() as isize;
        }
        w::WM_TIMER => {
            if wp == C::TIMER_AUTOSAVE {
                autosave_tick(hwnd);
            } else if wp == C::TIMER_EXTERNAL_POLL {
                poll_external_tick();
            } else if wp == C::TIMER_TOOLTIP {
                w::KillTimer(hwnd, C::TIMER_TOOLTIP);
                if TOOLBAR_HOVER.load(Ordering::Relaxed) >= 0 {
                    TIP_ACTIVE.store(true, Ordering::SeqCst);
                    let h_idx = TOOLBAR_HOVER.load(Ordering::Relaxed) as usize;
                    if let Some(r) = draw::current_toolbar_rects().get(h_idx) {
                        draw::set_current_tooltip(r.tip, r.rect);
                        TIP_ANCHOR_X.store(r.rect.left, Ordering::SeqCst);
                    }
                    w::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            } else if wp == C::TIMER_REMIND {
                remind_tick();
            }
            return 0;
        }
        w::WM_HOTKEY => {
            match wp as i32 {
                C::HK_NEW_NOTE => {
                    // 全局速记：弹出轻量输入框，不强制打断当前全屏工作；如需主窗口可按 Ctrl+Alt+B
                    crate::quicknote::toggle_or_show(hwnd);
                    return 0;
                }
                C::HK_SHOW_MAIN => {
                    show_main(hwnd);
                    return 0;
                }
                _ => {}
            }
        }
        w::WM_TRAYICON => {
            let ev = lp as u32;
            if ev == w::WM_RBUTTONUP {
                crate::tray::popup(hwnd);
                return 0;
            }
            if ev == w::WM_LBUTTONUP || ev == w::WM_LBUTTONDBLCLK {
                show_main(hwnd);
                return 0;
            }
        }
        m if m == C::WM_SHOW_EXISTING => {
            show_main(hwnd);
            return 0;
        }
        w::WM_SETTINGCHANGE => {
            if app::with(|st| st.prefs.dark_mode == 0) {
                apply_theme_mode(hwnd);
            }
        }
        w::WM_DPICHANGED => {
            let new_dpi = (wp & 0xFFFF) as i32;
            crate::gui::set_current_dpi(new_dpi);
            C::rebuild_fonts_for_dpi(new_dpi);
            let prc = lp as *const w::RECT;
            if !prc.is_null() {
                let r = &*prc;
                w::SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, w::SWP_NOZORDER | w::SWP_NOACTIVATE);
            }
            return 0;
        }
        w::WM_GETMINMAXINFO => {
            let mi: *mut w::MINMAXINFO = lp as _;
            if !mi.is_null() {
                (*mi).ptMinTrackSize.x = crate::gui::dpi_scale(680);
                (*mi).ptMinTrackSize.y = crate::gui::dpi_scale(460);
            }
            return 0;
        }
        w::WM_QUERYENDSESSION => {
            // 关机/注销前先把未保存正文落盘，并明确同意结束会话（返回 0 会阻止关机并弹「正在阻止关机」）
            let saved = fallible_commit_current();
            if !saved {
                ui().set_status("关机前保存失败：原文件与历史备份已保护，正文仍在编辑器中");
            }
            handle_session_ending();
            return 1;
        }
        w::WM_ENDSESSION => {
            if wp != 0 {
                // 会话确实要结束了：清托盘图标后直接退出，不再走「关闭到托盘」分支
                handle_session_ending();
                IS_QUITTING.store(true, Ordering::SeqCst);
                w::DestroyWindow(hwnd);
            }
            return 0;
        }
        w::WM_CLOSE => {
            let to_tray = app::peek(|st| st.tray_on && st.prefs.close_to_tray);
            if to_tray && !IS_QUITTING.load(Ordering::SeqCst) {
                // 隐藏到托盘前先尝试保存；失败时不要藏起来，让用户看到未保存状态
                if fallible_commit_current() {
                    w::ShowWindow(hwnd, w::SW_HIDE);
                    crate::outline::hide_with_main();
                }
                return 0;
            }
            quit_app(hwnd);
            return 0;
        }
        w::WM_DESTROY => {
            save_window_placement(hwnd);
            w::KillTimer(hwnd, C::TIMER_AUTOSAVE);
            w::KillTimer(hwnd, C::TIMER_EXTERNAL_POLL);
            w::KillTimer(hwnd, C::TIMER_TOOLTIP);
            w::KillTimer(hwnd, C::TIMER_REMIND);
            crate::sticker::destroy_if_any();
            crate::outline::destroy_if_any();
            crate::quicknote::destroy_if_any();
            crate::remindui::destroy();
            w::PostQuitMessage(0);
            return 0;
        }
        m if m == taskbar_created_msg() && m != 0 => {
            // 资源管理器重启后系统广播 TaskbarCreated：重新挂上托盘图标，避免图标永久消失
            crate::tray::reinstall(hwnd);
            ui().set_status("系统托盘已恢复");
            return 0;
        }
        _ => {}
    }
    w::DefWindowProcW(hwnd, msg, wp, lp)

    }
}

thread_local! {
    /// 文内查找条是否展开
    static FIND_OPEN: Cell<bool> = const { Cell::new(false) };
    /// 上一次查找用的关键词。关键词变化（用户重新输入）时下一次查找必须从正文开头算起，
    /// 否则会从当前光标往后找，首次查找就落到中间某一处，看起来像漏掉了第一处。
    static FIND_LAST_NEEDLE: RefCell<String> = const { RefCell::new(String::new()) };
    /// 分栏比例（1 次会话内有效，另由 prefs.split_ratio 持久化）
    static SPLIT_RATIO: std::cell::Cell<f32> = const { std::cell::Cell::new(0.5) };
}

/// 文内查找条是否展开（gui::layout 与绘制共用同一状态）
pub fn find_bar_visible() -> bool {
    FIND_OPEN.with(|f| f.get())
}

fn find_set_open(hwnd: w::HWND, open: bool) {
    FIND_OPEN.with(|f| f.set(open));
    ui().layout();
    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
    if open {
        unsafe {
            w::SetFocus(ui().find_edit);
            w::send_msg(ui().find_edit, w::EM_SETSEL, 0, -1isize);
        }
    } else {
        unsafe {
            w::SetFocus(ui().edit);
            // 关闭时把光标收回到当前插入点，不保留查找高亮
            let sel = w::SendMessageW(ui().edit, w::EM_GETSEL, 0, 0);
            let start = (sel & 0xFFFF) as usize;
            w::send_msg(ui().edit, w::EM_SETSEL, start, start as isize);
        }
    }
}

/// 在当前正文里从 `from_char` 开始查找 `needle`，返回 (起, 止) 字符偏移。
/// 不区分大小写；纯 ASCII 大小写折叠，中文按原样匹配。
fn find_in_text(text: &str, needle: &str, from_char: usize, backward: bool) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return None;
    }
    let hay: Vec<char> = text.chars().collect();
    let nd: Vec<char> = needle.chars().collect();
    let n = hay.len();
    let m = nd.len();
    if m == 0 || n < m {
        return None;
    }
    let lower = |c: char| -> char {
        if c.is_ascii() { c.to_ascii_lowercase() } else { c }
    };
    let matches_at = |i: usize| -> bool {
        (0..m).all(|k| lower(hay[i + k]) == lower(nd[k]))
    };
    if backward {
        // 从 from_char 之前往回找
        let end = from_char.min(n.saturating_sub(m));
        let mut i = end as isize;
        while i >= 0 {
            let idx = i as usize;
            if idx + m <= n && matches_at(idx) {
                return Some((idx, idx + m));
            }
            i -= 1;
        }
        // 回绕到末尾
        let mut j = n.saturating_sub(m) as isize;
        while j > end as isize {
            let idx = j as usize;
            if idx + m <= n && matches_at(idx) {
                return Some((idx, idx + m));
            }
            j -= 1;
        }
        None
    } else {
        let mut i = from_char.min(n);
        while i + m <= n {
            if matches_at(i) {
                return Some((i, i + m));
            }
            i += 1;
        }
        // 回绕到开头
        let mut k = 0usize;
        while k + m <= n && k < from_char.min(n) {
            if matches_at(k) {
                return Some((k, k + m));
            }
            k += 1;
        }
        None
    }
}

fn find_step(backward: bool) {
    unsafe {
        let ed = ui().edit;
        if ed.is_null() || w::IsWindow(ed) == 0 {
            return;
        }
        let needle = w::get_window_text(ui().find_edit);
        if needle.is_empty() {
            ui().set_status("请先在查找框输入要查找的文字");
            return;
        }
        let text = w::get_window_text(ed);
        // 关键词变了就从正文开头重找，保证「第一次查找」一定命中第一处
        let changed = FIND_LAST_NEEDLE.with(|n| *n.borrow() != needle);
        FIND_LAST_NEEDLE.with(|n| *n.borrow_mut() = needle.clone());
        let from = if changed {
            0
        } else {
            let sel = w::SendMessageW(ed, w::EM_GETSEL, 0, 0);
            let start = (sel & 0xFFFF) as usize;
            let end = ((sel >> 16) & 0xFFFF) as usize;
            // 向后找从选区末尾起算（避免原地重复命中），向前找从选区起点往回
            if backward { start } else { end.max(start) }
        };
        match find_in_text(&text, &needle, from, backward) {
            Some((s, e)) => {
                w::send_msg(ed, w::EM_SETSEL, s as usize, e as isize);
                w::send_msg(ed, w::EM_SCROLLCARET, 0, 0);
                w::SetFocus(ed);
                ui().set_status(&format!("已定位到第 {} 个字符处", s + 1));
            }
            None => {
                ui().set_status(&format!("未找到「{needle}」"));
            }
        }
    }
}

fn open_find_bar(hwnd: w::HWND) {
    if app::peek(|st| st.trash_view) {
        ui().set_status("回收站视图下没有可查找的正文");
        return;
    }
    find_set_open(hwnd, true);
    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
}

static TASKBAR_CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// 系统「任务栏创建」广播消息号（资源管理器重启后会重新广播，托盘图标需在此重挂）
fn taskbar_created_msg() -> u32 {
    let cur = TASKBAR_CREATED.load(Ordering::Relaxed);
    if cur != 0 {
        return cur;
    }
    unsafe {
        let m = w::RegisterWindowMessageW(w::w("TaskbarCreated").as_ptr());
        if m != 0 {
            TASKBAR_CREATED.store(m, Ordering::Relaxed);
        }
        m
    }
}

/// 会话即将结束：落盘 + 移除托盘图标，避免关机时留下幽灵图标
fn handle_session_ending() {
    let hwnd = match crate::gui::global_hwnd() {
        Some(h) => h,
        None => return,
    };
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
        crate::io::save_index(&st.index);
        st.save_prefs();
    });
    crate::tray::remove(hwnd);
    crate::quicknote::destroy_if_any();
}

pub fn current_split_ratio() -> f32 {
    SPLIT_RATIO.with(|r| r.get()).clamp(0.25, 0.75)
}

/// 启动时从 prefs 恢复分栏比例，让上次拖好的比例重启后仍然保持
pub fn init_split_ratio_from_prefs() {
    let ratio = app::peek(|st| st.prefs.split_ratio).clamp(0.25, 0.75);
    SPLIT_RATIO.with(|r| r.set(ratio));
}

/// 应用「自动换行」偏好到编辑器。
/// 多行 EDIT 的换行由样式位决定：去掉 ES_AUTOHSCROLL 并加 WS_HSCROLL → 自动换行；
/// 去掉 WS_HSCROLL 并加 ES_AUTOHSCROLL → 长行横向滚动。
pub fn apply_wrap_pref() {
    unsafe {
        let ed = ui().edit;
        if ed.is_null() || w::IsWindow(ed) == 0 {
            return;
        }
        let wrap = app::peek(|st| st.prefs.wrap);
        let mut style = w::GetWindowLongPtrW(ed, w::GWL_STYLE) as u32;
        if wrap {
            style &= !(w::ES_AUTOHSCROLL as u32);
            style |= w::WS_HSCROLL;
        } else {
            style &= !(w::WS_HSCROLL as u32);
            style |= w::ES_AUTOHSCROLL as u32;
        }
        w::SetWindowLongPtrW(ed, w::GWL_STYLE, style as isize);
        // 样式变更后必须重设一次窗口尺寸，EDIT 才会重新计算滚动条与折行
        let mut rc: w::RECT = std::mem::zeroed();
        w::GetWindowRect(ed, &mut rc);
        let wpx = rc.right - rc.left;
        let hpx = rc.bottom - rc.top;
        w::SetWindowPos(ed, std::ptr::null_mut(), 0, 0, wpx.max(1), hpx.max(1),
                        w::SWP_NOMOVE | w::SWP_NOZORDER | w::SWP_FRAMECHANGED);
        w::InvalidateRect(ed, std::ptr::null(), 1);
    }
}

fn split_preview_divider_x(rc: &w::RECT) -> i32 {
    let list_w = app::with(|st| st.prefs.list_w);
    let ed_x = list_w + 1;
    let total = (rc.w() - ed_x).max(200);
    ed_x + (total as f32 * current_split_ratio()) as i32
}

fn save_window_placement(hwnd: w::HWND) {
    unsafe {
        let mut wp: w::WINDOWPLACEMENT = std::mem::zeroed();
        wp.length = std::mem::size_of::<w::WINDOWPLACEMENT>() as u32;
        if w::GetWindowPlacement(hwnd, &mut wp) != 0 {
            let r = wp.rcNormalPosition;
            app::with(|st| {
                st.prefs.win_x = r.left;
                st.prefs.win_y = r.top;
                st.prefs.win_w = (r.right - r.left).max(680);
                st.prefs.win_h = (r.bottom - r.top).max(460);
                st.save_prefs();
            });
        }
    }
}

fn paint_main_into(hdc: w::HDC, hwnd: w::HWND, _clip_rc: w::RECT) {
    unsafe {
        // WM_PRINTCLIENT 只负责填充背景底色，后续 WM_PAINT 会完整绘制所有区域，避免 PrintWindow 两阶段合成叠出双份按钮
        let rc = w::client_rect(hwnd);
        draw::fill_color(hdc, &rc, C::c_bg());
    }
}

fn paint_main(hwnd: w::HWND, hdc: w::HDC, paint_rc: w::RECT) {
    unsafe {
        let rc = w::client_rect(hwnd);
        let mem_dc = w::CreateCompatibleDC(hdc);
        let bmp = w::CreateCompatibleBitmap(hdc, rc.w().max(1), rc.h().max(1));
        let old_bmp = w::SelectObject(mem_dc, bmp);

        draw::fill_color(mem_dc, &rc, C::c_bg());
        let note_pinned = app::with(|st| st.open_file.as_ref().and_then(|f| st.note_by_file(f)).map(|n| n.pinned).unwrap_or(false));
        draw::draw_toolbar(mem_dc, &w::RECT { left: 0, top: 0, right: rc.right, bottom: crate::gui::toolbar_h() }, TOOLBAR_HOVER.load(Ordering::Relaxed), TOOLBAR_PRESSED.load(Ordering::Relaxed), note_pinned);

        // 列表与编辑器之间的分隔线
        let lw = app::with(|st| st.prefs.list_w);
        draw::fill_color(mem_dc, &w::RECT { left: lw, top: crate::gui::toolbar_h(), right: lw + 1, bottom: rc.bottom - crate::gui::status_h() }, C::c_border());

        // 搜索框外框（在搜索框 EDIT 控件的外围缝隙画 1px 描边，绝不画进搜索框客户区以免遮挡输入文字）
        if !ui().search.is_null() && w::IsWindow(ui().search) != 0 {
            let mut sr: w::RECT = std::mem::zeroed();
            w::GetWindowRect(ui().search, &mut sr);
            w::MapWindowPoints(std::ptr::null_mut(), hwnd, &mut sr as *mut w::RECT as *mut w::POINT, 2);
            let focused = w::GetFocus() == ui().search;
            let frame = w::RECT { left: sr.left - 1, top: sr.top - 1, right: sr.right + 1, bottom: sr.bottom + 1 };
            // 外框 4 条线，内部保持给 EDIT 子控件
            draw::line(mem_dc, frame.left, frame.top, frame.right, frame.top, if focused { C::c_accent() } else { C::c_border() }, 1);
            draw::line(mem_dc, frame.left, frame.bottom, frame.right, frame.bottom, if focused { C::c_accent() } else { C::c_border() }, 1);
            draw::line(mem_dc, frame.left, frame.top, frame.left, frame.bottom, if focused { C::c_accent() } else { C::c_border() }, 1);
            draw::line(mem_dc, frame.right, frame.top, frame.right, frame.bottom, if focused { C::c_accent() } else { C::c_border() }, 1);
        }

        if app::with(|st| st.preview_mode == 2 && !st.trash_view) {
            let sx = split_preview_divider_x(&rc);
            draw::fill_color(mem_dc, &w::RECT { left: sx - 1, top: crate::gui::toolbar_h() + crate::gui::dpi_scale(draw::DOCBAR_H), right: sx + 2, bottom: rc.bottom - crate::gui::status_h() }, C::c_border());
        }

        draw_statusbar(mem_dc, &rc);

        if TIP_ACTIVE.load(Ordering::SeqCst) {
            let (txt, _anchor) = draw::current_tooltip();
            if !txt.is_empty() {
                draw::draw_tooltip(mem_dc, txt, w::POINT { x: TIP_ANCHOR_X.load(Ordering::SeqCst), y: crate::gui::toolbar_h() - crate::gui::dpi_scale(18) });
            }
        }

        // 只拷贝系统裁剪后的更新区域 ps.rcPaint（已排除 WS_CLIPCHILDREN 子控件区域），绝不覆盖子控件像素
        let pr = paint_rc;
        let pw = (pr.right - pr.left).max(0);
        let ph = (pr.bottom - pr.top).max(0);
        if pw > 0 && ph > 0 {
            w::BitBlt(hdc, pr.left, pr.top, pw, ph, mem_dc, pr.left, pr.top, w::SRCCOPY);
        }
        w::SelectObject(mem_dc, old_bmp);
        w::DeleteObject(bmp);
        w::DeleteDC(mem_dc);
        let _ = hwnd;
    }
}

thread_local! {
    static STATUS_CHIP_RECTS: RefCell<Vec<(w::RECT, u8)>> = const { RefCell::new(Vec::new()) }; // u8: 0=清搜索, 1=清标签, 2=回列表
}

fn draw_statusbar(hdc: w::HDC, rc: &w::RECT) {
    let sc = |v: i32| crate::gui::dpi_scale(v);
    let bar = w::RECT { left: 0, top: rc.bottom - crate::gui::status_h(), right: rc.right, bottom: rc.bottom };
    draw::fill_color(hdc, &bar, C::c_toolbar());
    draw::fill_color(hdc, &w::RECT { left: 0, top: bar.top, right: bar.right, bottom: bar.top + 1 }, C::c_border());

    let (dirty, status_txt, filter_txt, sel_tags, trash_view, trash_cnt, total_cnt, cur_chars) = app::with(|st| {
        (st.body_dirty, st.status.clone(), st.filter.clone(), st.selected_tags.clone(), st.trash_view, st.index.notes.iter().filter(|n| n.deleted).count(), st.items.len(), st.body.chars().count())
    });

    // 左侧保存状态点 + 文本。
    // 关键：dirty 时只在状态本身是普通文案时显示「有未保存更改」，
    // 失败/冲突/外部修改这类警告必须优先显示，不能被保存提示吞掉。
    let is_warning = status_txt.contains("失败")
        || status_txt.contains("冲突")
        || status_txt.contains("外部")
        || status_txt.contains("未能")
        || status_txt.contains("取消");
    let dot_col = if is_warning {
        C::c_err()
    } else if dirty {
        C::c_warn()
    } else {
        C::c_ok()
    };
    draw::ellipse(hdc, &w::RECT { left: sc(12), top: bar.top + sc(9), right: sc(20), bottom: bar.top + sc(17) }, dot_col, dot_col);
    let shown_status = if dirty && !is_warning {
        "有未保存更改".to_string()
    } else {
        status_txt
    };
    let sr = w::RECT { left: sc(26), top: bar.top, right: sc(320), bottom: bar.bottom };
    // 警告用错误色，普通状态用次要色
    draw::text_rect_font(
        hdc,
        C::font_small(),
        &sr,
        &shown_status,
        w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
        if is_warning { C::c_err() } else { C::c_dim() },
    );

    // 中间筛选胶囊条（起点紧贴左侧状态文字实际宽度，不固定留 300px 空白）
    let mut chip_rects: Vec<(w::RECT, u8)> = Vec::new();
    let st_text_w = draw::measure(hdc, C::font_small(), &shown_status).min(sc(260));
    let mut cx = (sc(32) + st_text_w).max(sc(60));
    if trash_view {
        let cw = draw::measure(hdc, C::font_small(), "回收站视图 (点此返回)") + 20;
        let r = w::RECT { left: cx, top: bar.top + 3, right: cx + cw, bottom: bar.bottom - 3 };
        draw::round_rect(hdc, &r, 5, C::c_accent_bg(), C::c_accent_border());
        draw::text_rect_font(hdc, C::font_small(), &r, "回收站视图 (点此返回)", w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());
        chip_rects.push((r, 2));
        cx += cw + 8;
    } else {
        if !filter_txt.is_empty() {
            let label = format!("搜索: {}  ×", filter_txt);
            let cw = draw::measure(hdc, C::font_small(), &label) + 14;
            let r = w::RECT { left: cx, top: bar.top + 3, right: cx + cw, bottom: bar.bottom - 3 };
            draw::round_rect(hdc, &r, 5, C::c_accent_bg(), C::c_accent_border());
            draw::text_rect_font(hdc, C::font_small(), &r, &label, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());
            chip_rects.push((r, 0));
            cx += cw + 6;
        }
        if !sel_tags.is_empty() {
            for t in &sel_tags {
                let label = format!("#{t}  ×");
                let cw = draw::measure(hdc, C::font_small(), &label) + 14;
                if cx + cw > rc.right - 260 {
                    break;
                }
                let r = w::RECT { left: cx, top: bar.top + 3, right: cx + cw, bottom: bar.bottom - 3 };
                draw::round_rect(hdc, &r, 5, C::c_accent_bg(), C::c_accent_border());
                draw::text_rect_font(hdc, C::font_small(), &r, &label, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());
                chip_rects.push((r, 1));
                cx += cw + 6;
            }
        }
    }
    STATUS_CHIP_RECTS.with(|s| *s.borrow_mut() = chip_rects);

    // 右侧统计：优先从编辑器实时取光标行列与字数（打字未提交时也要更新）
    let (caret_line, caret_col, live_chars) = editor_caret_stats().unwrap_or((1, 1, cur_chars));
    let right_txt = format!("Ln {}, Col {}  ·  {} 字  ·  {} 条便签  ·  回收站 {}", caret_line, caret_col, live_chars, total_cnt, trash_cnt);
    let rr = w::RECT { left: (rc.right - 420).max(cx + 8), top: bar.top, right: rc.right - 12, bottom: bar.bottom };
    draw::text_rect_font(hdc, C::font_small(), &rr, &right_txt, w::DT_RIGHT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
}

/// 取编辑器当前光标的 (行, 列, 实时字数)。读不到时返回 None，由调用方回退到状态里的字数。
fn editor_caret_stats() -> Option<(i32, i32, usize)> {
    unsafe {
        let ed = ui().edit;
        if ed.is_null() || w::IsWindow(ed) == 0 {
            return None;
        }
        let text = w::get_window_text(ed);
        let sel = w::SendMessageW(ed, w::EM_GETSEL, 0, 0);
        let caret = (sel & 0xFFFF) as usize;
        // 用 UTF-16 码元数到光标处，再按换行拆行；EDIT 文本本身就是 UTF-16，与 EM_GETSEL 单位一致
        let u16s: Vec<u16> = text.encode_utf16().collect();
        let caret = caret.min(u16s.len());
        let mut line = 1i32;
        let mut col = 1i32;
        for &u in &u16s[..caret] {
            if u == '\n' as u16 {
                line += 1;
                col = 1;
            } else if u != '\r' as u16 {
                col += 1;
            }
        }
        let chars = text.chars().filter(|c| *c != '\r' && *c != '\n').count();
        Some((line, col, chars))
    }
}

fn handle_statusbar_click(hwnd: w::HWND, x: i32) {
    let mut hit: Option<u8> = None;
    STATUS_CHIP_RECTS.with(|sr| {
        for (rc, kind) in sr.borrow().iter() {
            let pt = w::POINT { x, y: w::client_rect(hwnd).h() - crate::gui::status_h() + crate::gui::dpi_scale(4) };
            if unsafe { w::PtInRect(rc, pt) } != 0 {
                hit = Some(*kind);
                break;
            }
        }
    });
    let Some(kind) = hit else { return; };
    if kind == 2 {
        // 回收站视图胶囊：走完整的状态切换（先清占位预览状态再重新载入列表第一条）
        toggle_trash_view();
        return;
    }
    match kind {
        0 => {
            clear_filter_keep_box(Some(String::new()));
            app::with(|st| st.filter.clear());
        }
        1 => app::with(|st| st.clear_all_tags_filter()),
        _ => {}
    }
    ui().rebuild_list(true);
    ui().rebuild_tags();
    ui().layout();
    ui().redraw_all();
    if !app::with(|st| st.trash_view) {
        ensure_open_valid_note();
    }
}

// ---------------------------------------------------------------
// 子类化编辑器与搜索框
// ---------------------------------------------------------------

unsafe extern "system" fn edit_subclass_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { edit_subclass_raw_impl(hwnd, msg, wp, lp) }
}

fn edit_subclass_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe {
        match msg {
            w::WM_GETDLGCODE => {
                return (w::DefWindowProcW(hwnd, msg, wp, lp) as usize | w::DLGC_WANTALLKEYS as usize) as isize;
            }
            w::WM_KEYUP | w::WM_LBUTTONUP => {
                // 光标移动后状态栏的行列号要跟着变。消息照常往下传，只是额外请求重绘主窗口。
                w::InvalidateRect(ui().hwnd, std::ptr::null(), 0);
            }
            w::WM_KEYDOWN => {
                // 查找条开着时优先按查找语义处理（Esc 收起 / Enter 跳转 / F3 跳转）
                if find_bar_handle_key(wp) {
                    return 0;
                }
                let ctrl = (w::GetKeyState(w::VK_CONTROL as i32) & 0x8000u16 as i16) != 0;
                match wp as u32 {
                    w::VK_TAB if !ctrl => {
                        insert_text_at_caret("    ");
                        return 0;
                    }
                    w::VK_BACK if ctrl => {
                        delete_word_before_caret(hwnd);
                        return 0;
                    }
                    _ => {}
                }
            }
            w::WM_CHAR => {
                if wp == 0x7F {
                    return 0;
                }
            }
            _ => {}
        }
        let old = C::OLD_EDIT_PROC;
        if let Some(f) = old {
            w::CallWindowProcW(f as *const () as isize, hwnd, msg, wp, lp)
        } else {
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
    }

    }
}

fn insert_text_at_caret(s: &str) {
    unsafe {
        let ws = w::w(&crate::util::to_crlf(s));
        w::send_msg(ui().edit, w::EM_REPLACESEL, 1, ws.as_ptr() as isize);
    }
}

pub fn delete_word_before_caret_pub(edit_hwnd: w::HWND) {
    delete_word_before_caret(edit_hwnd);
}

fn delete_word_before_caret(edit_hwnd: w::HWND) {
    unsafe {
        let r = w::SendMessageW(edit_hwnd, w::EM_GETSEL, 0, 0);
        let sel_start = (r & 0xFFFF) as i32;
        let sel_end = ((r >> 16) & 0xFFFF) as i32;
        if sel_start != sel_end {
            let empty = w::w("");
            w::SendMessageW(edit_hwnd, w::EM_REPLACESEL, 1, empty.as_ptr() as isize);
            return;
        }
        let u16s: Vec<u16> = w::get_window_text(edit_hwnd).encode_utf16().collect();
        if sel_start <= 0 || u16s.is_empty() {
            return;
        }
        let pos = (sel_start as usize).min(u16s.len());
        let mut i = pos;
        while i > 0 {
            let ch = char::from_u32(u16s[i - 1] as u32).unwrap_or(' ');
            if ch.is_whitespace() { i -= 1; } else { break; }
        }
        if i == 0 {
            let empty = w::w("");
            w::SendMessageW(edit_hwnd, w::EM_SETSEL, 0, 0);
            w::SendMessageW(edit_hwnd, w::EM_REPLACESEL, 1, empty.as_ptr() as isize);
            return;
        }
        let is_word = |u: u16| -> bool {
            char::from_u32(u as u32).unwrap_or(' ').is_alphanumeric() || u == b'_' as u16
        };
        let first_wordy = is_word(u16s[i - 1]);
        while i > 0 {
            let u = u16s[i - 1];
            if u == 0x0A || u == 0x0D { break; }
            if first_wordy {
                if !is_word(u) { break; }
            } else if is_word(u) {
                break;
            }
            i -= 1;
        }
        let empty = w::w("");
        w::SendMessageW(edit_hwnd, w::EM_SETSEL, i as usize, pos as isize);
        w::SendMessageW(edit_hwnd, w::EM_REPLACESEL, 1, empty.as_ptr() as isize);
    }
}

unsafe extern "system" fn search_subclass_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { search_subclass_raw_impl(hwnd, msg, wp, lp) }
}

fn search_subclass_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe {
        match msg {
            w::WM_KEYDOWN => match wp as u32 {
                w::VK_ESCAPE => {
                    clear_filter_keep_box(Some(String::new()));
                    app::with(|st| { st.filter.clear(); st.selected_tags.clear(); });
                    ui().rebuild_list(true);
                    ui().rebuild_tags();
                    ui().redraw_all();
                    ensure_open_valid_note();
                    ui().set_status("已清除全部筛选条件");
                    return 0;
                }
                w::VK_RETURN => {
                    w::SetFocus(ui().list);
                    open_list_index(LIST_SEL.with(|s| s.get()), false);
                    return 0;
                }
                w::VK_DOWN => {
                    w::SetFocus(ui().list);
                    return 0;
                }
                _ => {}
            },
            _ => {}
        }
        let old = C::OLD_SEARCH_PROC;
        if let Some(f) = old {
            w::CallWindowProcW(f as *const () as isize, hwnd, msg, wp, lp)
        } else {
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
    }

    }
}

pub fn subclass_controls() {
    unsafe {
        let u = ui();
        let old_e = w::SetWindowLongPtrW(u.edit, w::GWL_WNDPROC, edit_subclass_raw as *const () as isize);
        C::OLD_EDIT_PROC = std::mem::transmute::<isize, w::WNDPROC>(old_e);
        let old_s = w::SetWindowLongPtrW(u.search, w::GWL_WNDPROC, search_subclass_raw as *const () as isize);
        C::OLD_SEARCH_PROC = std::mem::transmute::<isize, w::WNDPROC>(old_s);
        if !u.find_edit.is_null() && w::IsWindow(u.find_edit) != 0 {
            let old_f = w::SetWindowLongPtrW(u.find_edit, w::GWL_WNDPROC, find_edit_subclass_raw as *const () as isize);
            FIND_OLD_PROC.with(|p| p.set(old_f));
        }
    }
}

thread_local! {
    static FIND_OLD_PROC: Cell<isize> = const { Cell::new(0) };
}

unsafe extern "system" fn find_edit_subclass_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { find_edit_subclass_impl(hwnd, msg, wp, lp) }
}

fn find_edit_subclass_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        if msg == w::WM_KEYDOWN {
            let shift = (w::GetKeyState(w::VK_SHIFT as i32) & 0x8000u16 as i16) != 0;
            match wp as u32 {
                w::VK_RETURN => {
                    find_step(shift);
                    return 0;
                }
                w::VK_ESCAPE => {
                    find_set_open(ui().hwnd, false);
                    return 0;
                }
                w::VK_F3 => {
                    find_step(shift);
                    return 0;
                }
                _ => {}
            }
        }
        let old = FIND_OLD_PROC.with(|p| p.get());
        if old != 0 {
            w::CallWindowProcW(old, hwnd, msg, wp, lp)
        } else {
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

/// 查找条的 Esc / Enter / F3 兜底：即使焦点不在查找框（例如用户点了按钮或编辑器），
/// 只要查找条开着，主窗口收到这些键也要按查找语义处理，避免"按 Esc 收不起来"。
fn find_bar_handle_key(wp: w::WPARAM) -> bool {
    if !find_bar_visible() {
        return false;
    }
    unsafe {
        let shift = (w::GetKeyState(w::VK_SHIFT as i32) & 0x8000u16 as i16) != 0;
        match wp as u32 {
            w::VK_ESCAPE => {
                find_set_open(ui().hwnd, false);
                true
            }
            w::VK_RETURN => {
                find_step(shift);
                true
            }
            w::VK_F3 => {
                find_step(shift);
                true
            }
            _ => false,
        }
    }
}


// ---------------------------------------------------------------
// 自绘卡片列表子窗口
// ---------------------------------------------------------------

unsafe extern "system" fn cardlist_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { cardlist_raw_impl(hwnd, msg, wp, lp) }
}

fn cardlist_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe { cardlist_raw_body(hwnd, msg, wp, lp) }

    }
}

fn cardlist_raw_body(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    match msg {
        w::WM_ERASEBKGND => 1,
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            unsafe {
                let crc = w::client_rect(hwnd);
                let mem_dc = w::CreateCompatibleDC(hdc);
                let bmp = w::CreateCompatibleBitmap(hdc, crc.w().max(1), crc.h().max(1));
                let old = w::SelectObject(mem_dc, bmp);
                let sel = LIST_SEL.with(|s| s.get());
                let hov = LIST_HOVER.with(|s| s.get());
                let scr = LIST_SCROLL.with(|s| s.get());
                draw::draw_card_list(mem_dc, &crc, sel, hov, scr);
                // 回收站视图底部快捷操作栏
                if app::with(|st| st.trash_view) {
                    let by = crc.h() - 38;
                    draw::fill_color(mem_dc, &w::RECT { left: 0, top: by, right: crc.w(), bottom: crc.h() }, C::c_panel());
                    draw::fill_color(mem_dc, &w::RECT { left: 0, top: by, right: crc.w(), bottom: by + 1 }, C::c_border());
                    let b1 = w::RECT { left: 12, top: by + 5, right: crc.w() / 2 - 4, bottom: crc.h() - 5 };
                    let b2 = w::RECT { left: crc.w() / 2 + 4, top: by + 5, right: crc.w() - 12, bottom: crc.h() - 5 };
                    draw::round_rect(mem_dc, &b1, 5, C::c_accent_bg(), C::c_accent_border());
                    draw::text_rect_font(mem_dc, C::font_small(), &b1, "恢复选中", w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());
                    draw::round_rect(mem_dc, &b2, 5, C::c_card(), C::c_border());
                    draw::text_rect_font(mem_dc, C::font_small(), &b2, "彻底删除", w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_err());
                }
                w::BitBlt(hdc, 0, 0, crc.w(), crc.h(), mem_dc, 0, 0, w::SRCCOPY);
                w::SelectObject(mem_dc, old);
                w::DeleteObject(bmp);
                w::DeleteDC(mem_dc);
            }
            w::EndPaint(hwnd, &ps);
            0
        }
        w::WM_SETFOCUS | w::WM_KILLFOCUS => {
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            0
        }
        w::WM_MOUSEMOVE => {
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let x = (lp & 0xFFFF) as i16 as i32;
            unsafe {
                let rc = w::client_rect(hwnd);
                if y < rc.bottom - (if app::with(|st| st.trash_view) { 38 } else { 0 }) {
                    let idx = card_index_at_point(hwnd, x, y);
                    if idx != LIST_HOVER.with(|s| s.get()) {
                        LIST_HOVER.with(|s| s.set(idx));
                        w::InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                    let mut tme: w::TRACKMOUSEEVENT = std::mem::zeroed();
                    tme.cbSize = std::mem::size_of::<w::TRACKMOUSEEVENT>() as u32;
                    tme.dwFlags = w::TME_LEAVE;
                    tme.hwndTrack = hwnd;
                    w::TrackMouseEvent(&tme);
                }
            }
            0
        }
        w::WM_MOUSELEAVE => {
            LIST_HOVER.with(|s| s.set(-1));
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            0
        }
        w::WM_LBUTTONDOWN => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            unsafe { w::SetFocus(hwnd); }
            let idx = card_index_at_point(hwnd, x, y);
            if idx >= 0 {
                open_list_index(idx, false);
            }
            0
        }
        w::WM_LBUTTONUP => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            unsafe {
                let rc = w::client_rect(hwnd);
                if app::with(|st| st.trash_view) && y >= rc.bottom - 38 {
                    if x < rc.w() / 2 {
                        restore_selected_trash();
                    } else {
                        purge_selected_trash(ui().hwnd);
                    }
                }
            }
            0
        }
        w::WM_LBUTTONDBLCLK => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let idx = card_index_at_point(hwnd, x, y);
            if idx >= 0 && !app::with(|st| st.trash_view) {
                open_list_index(idx, true);
            }
            0
        }
        w::WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
            let view_h = unsafe { w::client_rect(hwnd).h() }.max(40) - if app::with(|st| st.trash_view) { 38 } else { 0 };
            let max_s = (list_total_content_h() - view_h).max(0);
            let cur = LIST_SCROLL.with(|s| s.get());
            let next = (cur - (delta / 120) * draw::card_item_pitch() * 2).clamp(0, max_s);
            if next != cur {
                LIST_SCROLL.with(|s| s.set(next));
                unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            }
            0
        }
        w::WM_KEYDOWN => {
            let cur_sel = LIST_SEL.with(|s| s.get());
            let n = draw::card_views_len() as i32;
            // 一屏可见几张卡片（按当前密度与列表客户区高度），供 PageUp / PageDown 翻页
            let pitch = draw::card_item_pitch().max(1);
            let view_h = unsafe { w::client_rect(hwnd).h() }.max(40) - if app::with(|st| st.trash_view) { 38 } else { 0 };
            let page = (view_h / pitch).max(1);
            match wp as u32 {
                w::VK_UP if n > 0 => {
                    let next = if cur_sel < 0 { 0 } else { (cur_sel - 1).max(0) };
                    open_list_index(next, false);
                    return 0;
                }
                w::VK_DOWN if n > 0 => {
                    let next = (cur_sel + 1).min(n - 1);
                    open_list_index(next, false);
                    return 0;
                }
                w::VK_PRIOR if n > 0 => {
                    let next = (cur_sel.max(0) - page).max(0);
                    open_list_index(next, false);
                    return 0;
                }
                w::VK_NEXT if n > 0 => {
                    let next = (cur_sel.max(0) + page).min(n - 1);
                    open_list_index(next, false);
                    return 0;
                }
                w::VK_HOME if n > 0 => {
                    open_list_index(0, false);
                    return 0;
                }
                w::VK_END if n > 0 => {
                    open_list_index(n - 1, false);
                    return 0;
                }
                w::VK_RETURN => {
                    if app::with(|st| st.trash_view) {
                        restore_selected_trash();
                    } else {
                        open_list_index(cur_sel.max(0), true);
                    }
                    return 0;
                }
                w::VK_DELETE => {
                    delete_open(ui().hwnd);
                    return 0;
                }
                w::VK_F2 => {
                    rename_flow(ui().hwnd);
                    return 0;
                }
                _ => return unsafe { w::DefWindowProcW(hwnd, msg, wp, lp) },
            }
        }
        w::WM_CONTEXTMENU => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            if x != -1 || y != -1 {
                unsafe {
                    let mut pt = w::POINT { x, y };
                    w::ScreenToClient(hwnd, &mut pt);
                    let idx = card_index_at_point(hwnd, pt.x, pt.y);
                    if idx >= 0 {
                        LIST_SEL.with(|s| s.set(idx));
                        open_list_index(idx, false);
                    }
                }
            }
            list_context_menu(ui().hwnd);
            0
        }
        _ => unsafe { w::DefWindowProcW(hwnd, msg, wp, lp) },
    }

    }
}

fn card_index_at_point(_hwnd: w::HWND, x: i32, y: i32) -> i32 {
    let pitch = draw::card_item_pitch();
    let compact = app::with(|st| st.prefs.compact_list);
    let item_h = draw::note_item_height(compact);
    let rel_y = y + LIST_SCROLL.with(|s| s.get()) - crate::gui::dpi_scale(6);
    if rel_y < 0 || x < 0 {
        return -1;
    }
    let idx = rel_y / pitch;
    let in_item_y = rel_y % pitch;
    if in_item_y <= item_h {
        if (idx as usize) < draw::card_views_len() {
            return idx;
        }
    }
    -1
}

// ---------------------------------------------------------------
// 标签抽屉 / 文档栏 / 预览面板窗口过程
// ---------------------------------------------------------------

fn paint_docbar_into(hdc: w::HDC, hwnd: w::HWND) {
    unsafe {
        let crc = w::client_rect(hwnd);
        draw::draw_docbar(hdc, &crc);
    }
}

unsafe extern "system" fn docbar_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { docbar_raw_impl(hwnd, msg, wp, lp) }
}

fn docbar_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe { docbar_raw_body(hwnd, msg, wp, lp) }

    }
}

fn docbar_raw_body(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    match msg {
        w::WM_ERASEBKGND => 1,
        w::WM_SIZE => {
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 1); }
            0
        }
        w::WM_PRINTCLIENT => {
            unsafe {
                if (wp & (w::PRF_CLIENT as usize)) != 0 {
                    paint_docbar_into(wp as w::HDC, hwnd);
                }
            }
            0
        }
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            unsafe {
                let crc = w::client_rect(hwnd);
                let mem_dc = w::CreateCompatibleDC(hdc);
                let bmp = w::CreateCompatibleBitmap(hdc, crc.w().max(1), crc.h().max(1));
                let old = w::SelectObject(mem_dc, bmp);
                draw::fill_color(mem_dc, &crc, C::c_toolbar());
                draw::draw_docbar(mem_dc, &crc);
                w::BitBlt(hdc, 0, 0, crc.w(), crc.h(), mem_dc, 0, 0, w::SRCCOPY);
                w::SelectObject(mem_dc, old);
                w::DeleteObject(bmp);
                w::DeleteDC(mem_dc);
            }
            w::EndPaint(hwnd, &ps);
            0
        }
        _ => w::DefWindowProcW(hwnd, msg, wp, lp),
    }

    }
}

unsafe extern "system" fn tags_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { tags_raw_impl(hwnd, msg, wp, lp) }
}

fn tags_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe { tags_raw_body(hwnd, msg, wp, lp) }

    }
}

fn tags_raw_body(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    match msg {
        w::WM_ERASEBKGND => 1,
        w::WM_SETCURSOR => {
            // 只有面板最顶上 6 逻辑像素是「调高」抓取带；其余位置保持箭头/正文区域自己的行为
            let mut pt: w::POINT = std::mem::zeroed();
            w::GetCursorPos(&mut pt);
            w::ScreenToClient(hwnd, &mut pt);
            let collapsed = app::peek(|st| st.prefs.tags_collapsed);
            if !collapsed && pt.y >= 0 && pt.y <= crate::gui::dpi_scale(6) {
                w::SetCursor(w::LoadCursorW(std::ptr::null_mut(), w::IDC_SIZENS as *const u16));
                return 1;
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_LBUTTONDOWN => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let collapsed = app::peek(|st| st.prefs.tags_collapsed);
            if !collapsed && y >= 0 && y <= crate::gui::dpi_scale(6) && x >= 0 {
                // 标签抽屉与列表的分隔带：按住向上拖 = 抽屉变高，松手写回 prefs.tag_h
                let mut sp = w::POINT { x: 0, y: 0 };
                w::ClientToScreen(hwnd, &mut sp);
                let mut main_pt = w::POINT { x: sp.x + x, y: sp.y + y };
                let main = crate::gui::ui().hwnd;
                if w::ScreenToClient(main, &mut main_pt) != 0 {
                    DRAG_ACCUM.store(main_pt.y, Ordering::Relaxed);
                    DRAG_KIND.store(2, Ordering::Relaxed);
                    w::SetCapture(main);
                    w::SetCursor(w::LoadCursorW(std::ptr::null_mut(), w::IDC_SIZENS as *const u16));
                    return 0;
                }
            }
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_CAPTURECHANGED | w::WM_CANCELMODE => {
            return w::DefWindowProcW(hwnd, msg, wp, lp);
        }
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            unsafe {
                let crc = w::client_rect(hwnd);
                let mem_dc = w::CreateCompatibleDC(hdc);
                let bmp = w::CreateCompatibleBitmap(hdc, crc.w().max(1), crc.h().max(1));
                let old = w::SelectObject(mem_dc, bmp);
                draw::draw_tags_panel(mem_dc, &crc);
                w::BitBlt(hdc, 0, 0, crc.w(), crc.h(), mem_dc, 0, 0, w::SRCCOPY);
                w::SelectObject(mem_dc, old);
                w::DeleteObject(bmp);
                w::DeleteDC(mem_dc);
            }
            w::EndPaint(hwnd, &ps);
            0
        }
        w::WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
            draw::tag_scroll_by(-delta / 120 * 32);
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            0
        }
        w::WM_LBUTTONUP => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            match draw::tag_at_point(x, y) {
                Some(draw::TagHitKind::ClearButton) => {
                    app::with(|st| st.clear_all_tags_filter());
                    ui().rebuild_list(true);
                    ui().set_status("已清除标签筛选");
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                }
                Some(draw::TagHitKind::MatchModeToggle) => {
                    app::with(|st| {
                        st.tag_match_all = !st.tag_match_all;
                    });
                    // 切换模式后同步调整当前打开的便签为第一条匹配项
                    let (inside, first_vis) = app::with(|st| {
                        let vis = st.visible();
                        let ins = st.open_file.as_ref().map(|of| vis.iter().any(|n| &n.file == of)).unwrap_or(false);
                        (ins, vis.first().map(|n| n.file.clone()))
                    });
                    ui().rebuild_list(true);
                    if !inside {
                        if let Some(fv) = first_vis {
                            switch_open_note(&fv, false);
                        } else if fallible_commit_current() {
                            clear_editor_view();
                            ui().layout();
                            ui().sync_title();
                        }
                    }
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                    ui().set_status(if app::peek(|st| st.tag_match_all) { "多标签筛选：同时满足所选全部标签 (AND)" } else { "多标签筛选：满足任一标签即可 (OR)" });
                }
                Some(draw::TagHitKind::Header) => {
                    app::with(|st| {
                        st.prefs.tags_collapsed = !st.prefs.tags_collapsed;
                        st.save_prefs();
                    });
                    draw::reset_tag_scroll();
                    ui().layout();
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                }
                Some(draw::TagHitKind::Tag(t)) => {
                    app::with(|st| st.toggle_tag_filter(&t));
                    let (open_visible, first_vis) = app::with(|st| {
                        let vis = st.visible();
                        let inside = st.open_file.as_ref().map(|of| vis.iter().any(|n| &n.file == of)).unwrap_or(false);
                        (inside, vis.first().map(|n| n.file.clone()))
                    });
                    ui().rebuild_list(true);
                    if !open_visible {
                        if let Some(fv) = first_vis {
                            switch_open_note(&fv, false);
                        } else if fallible_commit_current() {
                            clear_editor_view();
                            ui().layout();
                            ui().sync_title();
                        }
                    }
                    let desc = app::with(|st| {
                        if st.selected_tags.is_empty() {
                            "已取消标签筛选".into()
                        } else {
                            let mode = if st.tag_match_all { "全部满足" } else { "任一满足" };
                            format!("已选 {} 个标签（{}）· 再点标签可增减", st.selected_tags.len(), mode)
                        }
                    });
                    ui().set_status(&desc);
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                }
                None => {}
            }
            0
        }
        w::WM_CONTEXTMENU => {
            // WM_CONTEXTMENU 的 lParam 是**屏幕坐标**，必须先 ScreenToClient 才能命中标签
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            unsafe {
                let mut screen_pt = w::POINT { x, y };
                if x == -1 && y == -1 {
                    // 键盘触发（Shift+F10 / 菜单键）：以当前选中标签附近作为锚点
                    let mut anchor = w::POINT { x: 20, y: crate::gui::dpi_scale(44) };
                    w::ClientToScreen(hwnd, &mut anchor);
                    screen_pt = anchor;
                }
                let mut lc = screen_pt;
                w::ScreenToClient(hwnd, &mut lc);
                let hit = draw::tag_at_point(lc.x, lc.y);
                let tag = match hit {
                    Some(draw::TagHitKind::Tag(t)) => t,
                    _ => return 0,
                };
                apply_menu_theme();
                let menu = w::CreatePopupMenu();
                if menu.is_null() {
                    return 0;
                }
                let s1 = w::w("筛选此标签");
                let s2 = w::w("从所有便签移除该标签");
                w::AppendMenuW(menu, w::MF_STRING, 7001, s1.as_ptr());
                w::AppendMenuW(menu, w::MF_STRING, 7002, s2.as_ptr());
                w::SetForegroundWindow(hwnd);
                let cmd = w::TrackPopupMenu(menu, w::TPM_RETURNCMD, screen_pt.x, screen_pt.y, 0, hwnd, std::ptr::null());
                w::DestroyMenu(menu);
                w::PostMessageW(hwnd, w::WM_NULL, 0, 0);
                if cmd == 7001 {
                    app::with(|st| st.toggle_tag_filter(&tag));
                    ui().rebuild_list(true);
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                } else if cmd == 7002
                    && msgbox_yesno_safe(ui().hwnd, "移除标签", &format!("从所有便签中移除 #{tag} 标签？（只删这个标签本身，正文排版与其余内容原样保留，修改前自动留档历史）"))
                {
                    let files: Vec<String> = app::peek(|st| st.items.iter().filter(|n| n.tags.contains(&tag)).map(|n| n.file.clone()).collect());
                    let mut failed: Vec<String> = Vec::new();
                    for f in &files {
                        if let Err(e) = app::with(|st| st.remove_tag_from_note(f, &tag)) {
                            failed.push(format!("{f}: {e}"));
                        }
                    }
                    if let Some(open_f) = app::peek(|st| st.open_file.clone()) {
                        open_note_for_ui(&open_f, false);
                    }
                    ui().rebuild_tags();
                    if failed.is_empty() {
                        ui().set_status(&format!("已从 {} 条便签移除标签 #{tag}", files.len()));
                    } else {
                        ui().set_status(&format!("移除标签部分失败：{}", failed.join("；")));
                    }
                }
            }
            0
        }
        _ => unsafe { w::DefWindowProcW(hwnd, msg, wp, lp) },
    }

    }
}

thread_local! {
    /// 预览解析缓存：正文没变就不重新 parse / 重新排版
    static PREVIEW_CACHE: RefCell<(String, Vec<mdview::Block>)> = const { RefCell::new((String::new(), Vec::new())) };
}

fn preview_blocks_for(body: &str) -> Vec<mdview::Block> {
    PREVIEW_CACHE.with(|c| {
        let mut b = c.borrow_mut();
        if b.0 == body && !b.1.is_empty() {
            return b.1.clone();
        }
        let blocks = mdview::parse(body);
        *b = (body.to_string(), blocks.clone());
        blocks
    })
}

fn sync_preview_scrollbar(_hwnd: w::HWND, content_h: i32, view_h: i32) {
    // 自绘预览滚动条：仅维护内部滚动范围，绝不调用 SetScrollInfo 以免系统强行挂上原生白色滚动条
    let max_s = (content_h - view_h).max(0);
    let cur = PREVIEW_SCROLL.with(|s| s.get().clamp(0, max_s));
    PREVIEW_SCROLL.with(|s| s.set(cur));
    PREVIEW_MAX_SCROLL.with(|s| s.set(max_s));
}

unsafe extern "system" fn preview_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { preview_raw_impl(hwnd, msg, wp, lp) }
}

fn preview_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe { preview_raw_body(hwnd, msg, wp, lp) }

    }
}

fn preview_raw_body(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    match msg {
        w::WM_ERASEBKGND => 1,
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            unsafe {
                let crc = w::client_rect(hwnd);
                if app::peek(|st| st.trash_view) {
                    draw::fill_color(hdc, &crc, C::c_card());
                    let msg1 = "回收站";
                    let r1 = w::RECT { left: 30, top: 30, right: crc.right - 30, bottom: 70 };
                    draw::text_rect_font(hdc, C::font_title(), &r1, msg1, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_text());
                    let lines = [
                        "• 左侧列表显示所有已移入回收站的便签。",
                        "• 选中后点击左侧底部「恢复选中」即可完整找回（含标签、颜色与历史快照）。",
                        "• 点击「彻底删除」或按 Delete 键会永久删除，不可恢复。",
                        "• 回收站条目超过 30 天会在下次启动时自动清理。",
                    ];
                    let mut yy = 95;
                    for l in lines {
                        let r = w::RECT { left: 34, top: yy, right: crc.right - 24, bottom: yy + 28 };
                        draw::text_rect_font(hdc, C::font_ui(), &r, l, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
                        yy += 32;
                    }
                } else {
                    // 缓存解析结果：只有正文变化才重新 parse，绘制只排版一次
                    let body = app::peek(|st| st.body.clone());
                    let blocks = preview_blocks_for(&body);
                    let avail_w = (crc.w() - 44 - 12).max(80);
                    let cw_real = avail_w.min(820);
                    let total_h = draw::measure_blocks(hdc, cw_real, &blocks) + 28;
                    sync_preview_scrollbar(hwnd, total_h, crc.h().max(1));
                    let sy = PREVIEW_SCROLL.with(|s| s.get());
                    let mem_dc = w::CreateCompatibleDC(hdc);
                    let bmp = w::CreateCompatibleBitmap(hdc, crc.w().max(1), crc.h().max(1));
                    let old = w::SelectObject(mem_dc, bmp);
                    draw::draw_markdown_ex(mem_dc, &crc, &blocks, sy, total_h, crc.h().max(1));
                    w::BitBlt(hdc, 0, 0, crc.w(), crc.h(), mem_dc, 0, 0, w::SRCCOPY);
                    w::SelectObject(mem_dc, old);
                    w::DeleteObject(bmp);
                    w::DeleteDC(mem_dc);
                }
            }
            w::EndPaint(hwnd, &ps);
            0
        }
        w::WM_VSCROLL => {
            let code = (wp & 0xFFFF) as u32;
            let view_h = unsafe { w::client_rect(hwnd).h() }.max(1);
            let cur = PREVIEW_SCROLL.with(|s| s.get());
            let max_s = PREVIEW_MAX_SCROLL.with(|s| s.get());
            let mut next = cur;
            match code {
                w::SB_LINEUP => next = cur - draw::BODY_LINE_H * 2,
                w::SB_LINEDOWN => next = cur + draw::BODY_LINE_H * 2,
                w::SB_PAGEUP => next = cur - (view_h - draw::BODY_LINE_H * 2).max(40),
                w::SB_PAGEDOWN => next = cur + (view_h - draw::BODY_LINE_H * 2).max(40),
                w::SB_THUMBTRACK => next = (wp >> 16) as i16 as i32,
                w::SB_BOTTOM => next = max_s,
                6 => next = 0,
                _ => {}
            }
            let clamped = next.clamp(0, max_s);
            if clamped != cur {
                PREVIEW_SCROLL.with(|s| s.set(clamped));
                unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            }
            0
        }
        w::WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
            let cur = PREVIEW_SCROLL.with(|s| s.get());
            let max_s = PREVIEW_MAX_SCROLL.with(|s| s.get());
            let next = (cur - (delta / 120) * draw::BODY_LINE_H * 3).clamp(0, max_s);
            if next != cur {
                PREVIEW_SCROLL.with(|s| s.set(next));
                unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            }
            0
        }
        w::WM_LBUTTONUP => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            if let Some((line_idx, checked)) = draw::task_at_point(x, y) {
                toggle_task_in_editor(line_idx, checked);
            } else if let Some(url) = draw::markdown_link_at(x, y) {
                if let Some(target) = url.strip_prefix("wiki:") {
                    follow_wiki_link(target);
                } else {
                    crate::util::open_in_browser(&url);
                }
            }
            0
        }
        w::WM_SETCURSOR => {
            unsafe {
                let mut pt: w::POINT = std::mem::zeroed();
                w::GetCursorPos(&mut pt);
                w::ScreenToClient(hwnd, &mut pt);
                if draw::markdown_link_at(pt.x, pt.y).is_some() {
                    w::SetCursor(w::LoadCursorW(std::ptr::null_mut(), w::IDC_HAND as *const u16));
                    return 1;
                }
            }
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => unsafe { w::DefWindowProcW(hwnd, msg, wp, lp) },
    }

    }
}

// ---------------------------------------------------------------
// WM_COMMAND 与编辑器事件
// ---------------------------------------------------------------

fn on_command(hwnd: w::HWND, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    let id = (wp & 0xFFFF) as usize;
    let code = ((wp >> 16) & 0xFFFF) as usize;

    if id == C::ID_SEARCH {
        if code == 0x0300 {
            if !SUPPRESS_SEARCH_CHANGE.load(Ordering::SeqCst) {
                on_search_changed();
            }
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            return 0;
        }
        if code == 0x0100 || code == 0x0200 {
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            return 0;
        }
    }
    if id == C::ID_EDIT {
        if code == 0x0300 {
            on_editor_changed(hwnd);
            return 0;
        }
        if code == 0x0200 && app::with(|st| st.body_dirty) {
            fallible_commit_current();
        }
    }
    // 文内查找条：输入变化自动跳到第一处；按钮逐处跳转 / 关闭
    if id == C::ID_FIND_EDIT {
        if code == 0x0300 {
            find_step(false);
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
        }
        return 0;
    }
    if id == C::ID_FIND_PREV && code == 0 {
        find_step(true);
        return 0;
    }
    if id == C::ID_FIND_NEXT && code == 0 {
        find_step(false);
        return 0;
    }
    if id == C::ID_FIND_CLOSE && code == 0 {
        find_set_open(hwnd, false);
        return 0;
    }
    if code == 0 {
        if id == 9101 {
            ui().rebuild_list(true);
            ui().rebuild_tags();
            ui().redraw_all();
            return 0;
        }
        if id == 9102 {
            // 贴纸关闭后：主窗口若开着同一条便签，把标签/列表/标题栏刷新成贴纸保存后的最新状态
            if let Some(of) = app::peek(|st| if st.trash_view { None } else { st.open_file.clone() }) {
                crate::sticker::sync_from_state(&of);
            }
            ui().rebuild_list(true);
            ui().rebuild_tags();
            unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
            return 0;
        }
        match id {
            1001 => { new_note(hwnd, "md"); return 0; }
            1002 => { new_note(hwnd, "txt"); return 0; }
            3099 => {
                if let Some(f) = selected_file_or_open() {
                    app::with(|st| st.set_color_for_file(&f, -1));
                    ui().rebuild_list(true);
                }
                return 0;
            }
            c if (3100..=3105).contains(&c) => {
                if let Some(f) = selected_file_or_open() {
                    app::with(|st| st.set_color_for_file(&f, (c - 3100) as i32));
                    ui().rebuild_list(true);
                }
                return 0;
            }
            4001 => { rename_flow(hwnd); return 0; }
            4002 => { history_flow(hwnd); return 0; }
            4003 => { toggle_trash_view(); return 0; }
            4004 => { export_flow(hwnd); return 0; }
            4005 => { export_single_flow(hwnd); return 0; }
            4006 => { import_flow(hwnd); return 0; }
            4007 => { import_external_flow(hwnd); return 0; }
            4008 => { toggle_window_topmost(); return 0; }
            4010 => {
                app::with(|st| {
                    st.prefs.dark_mode = if st.prefs.dark_mode == 2 { 1 } else { 2 };
                    st.save_prefs();
                });
                apply_theme_mode(hwnd);
                ui().set_status(if C::is_dark() { "已切换为深色模式" } else { "已切换为浅色模式" });
                return 0;
            }
            4011 => { open_settings_dialog(hwnd); return 0; }
            4012 => { show_shortcuts_help(hwnd); return 0; }
            4014 => { reminder_flow(hwnd); return 0; }
            4015 => { sticker_flow(hwnd); return 0; }
            4016 => { crate::outline::toggle(hwnd); return 0; }
            4013 => { open_find_bar(hwnd); return 0; }
            4020 => { set_preview_mode(hwnd, 0); return 0; }
            4021 => { set_preview_mode(hwnd, 2); return 0; }
            4022 => { set_preview_mode(hwnd, 1); return 0; }
            4009 => { quit_app(hwnd); return 0; }
            // 以下与列表/标签右键菜单共用同一套业务动作，便于键盘与外部调用；
            // 与右键菜单保持一致的语义，避免出现「菜单里能做、命令做不到」的分叉
            5002 => {
                if app::peek(|st| st.trash_view) {
                    purge_selected_trash(hwnd);
                } else if let Some(f) = selected_file_or_open() {
                    app::with(|st| st.toggle_pin_for_file(&f));
                    ui().rebuild_list(true);
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                }
                return 0;
            }
            5201 => { clear_tags_for_open(); return 0; }
            5202 => { export_single_flow(hwnd); return 0; }
            5203 => { delete_open(hwnd); return 0; }
            5205 => { sticker_flow(hwnd); return 0; }
            c if (5100..=5105).contains(&c) => {
                if let Some(f) = selected_file_or_open() {
                    app::with(|st| st.set_color_for_file(&f, (c - 5100) as i32));
                    ui().rebuild_list(true);
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                }
                return 0;
            }
            5106 => {
                if let Some(f) = selected_file_or_open() {
                    app::with(|st| st.set_color_for_file(&f, -1));
                    ui().rebuild_list(true);
                    unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
                }
                return 0;
            }
            _ => {}
        }
    }
    unsafe { w::DefWindowProcW(hwnd, w::WM_COMMAND, wp, lp) }
}

/// 从资源管理器拖入 .md / .txt 文件时导入为便签。
/// 只接受 .md/.txt，其余类型忽略并提示；导入失败的单个文件不影响其他文件。
fn handle_dropped_files(hwnd: w::HWND, hdrop: w::HDROP) {
    unsafe {
        if hdrop.is_null() {
            return;
        }
        let count = w::DragQueryFileW(hdrop, 0xFFFFFFFF, std::ptr::null_mut(), 0);
        let mut paths: Vec<String> = Vec::new();
        for i in 0..count {
            let len = w::DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) as usize;
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len + 2];
            let got = w::DragQueryFileW(hdrop, i, buf.as_mut_ptr(), (len + 1) as u32) as usize;
            buf.truncate(got);
            paths.push(String::from_utf16_lossy(&buf));
        }
        w::DragFinish(hdrop);
        if paths.is_empty() {
            return;
        }
        // 先过保存门禁：导入会切换当前打开的便签
        if !fallible_commit_current() {
            ui().set_status("保存失败：已取消导入，未保存内容仍在编辑器里");
            return;
        }
        let mut imported = 0usize;
        let mut skipped = 0usize;
        let mut first_new: Option<String> = None;
        let mut last_err: Option<String> = None;
        for p in &paths {
            let lower = p.to_lowercase();
            if !(lower.ends_with(".md") || lower.ends_with(".txt")) {
                skipped += 1;
                continue;
            }
            match crate::io::import_single_file_into(std::path::Path::new(p)) {
                Ok(note) => {
                    if first_new.is_none() {
                        first_new = Some(note.file.clone());
                    }
                    app::with(|st| st.index.notes.push(note));
                    imported += 1;
                }
                Err(e) => {
                    last_err = Some(format!("{e}"));
                }
            }
        }
        if imported > 0 {
            app::with(|st| {
                st.rebuild_items();
                st.trash_view = false;
                st.filter.clear();
                st.selected_tags.clear();
                crate::io::save_index(&st.index);
            });
            clear_filter_keep_box(Some(String::new()));
            if let Some(f) = first_new {
                open_note_for_ui(&f, false);
            }
            ui().refresh_all();
        }
        let mut msg = format!("已从拖入文件导入 {imported} 条便签");
        if skipped > 0 {
            msg.push_str(&format!("，忽略 {skipped} 个非 .md/.txt 文件"));
        }
        if let Some(e) = last_err {
            msg.push_str(&format!("，部分失败：{e}"));
        }
        ui().set_status(&msg);
        w::InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn on_search_changed() {
    let f = w::get_window_text(ui().search);
    app::with(|st| st.filter = f);
    let (open_in_vis, first_file) = app::with(|st| {
        let vis = st.visible();
        let inside = st.open_file.as_ref().map(|of| vis.iter().any(|n| &n.file == of)).unwrap_or(false);
        (inside, vis.first().map(|n| n.file.clone()))
    });
    ui().rebuild_list(true);
    if !open_in_vis {
        if let Some(ff) = first_file {
            switch_open_note(&ff, false);
            return;
        }
        // 0 结果：不要销毁当前编辑器缓冲，只是列表里没有匹配项。
        // 仍允许用户在编辑器里继续写；正文归属与自动保存路径保持有效。
        app::with(|st| {
            st.status = "没有匹配的便签（编辑器内容保持不变，继续输入仍在当前便签上）".into();
        });
        unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
    }
    unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
}

fn on_editor_changed(hwnd: w::HWND) {
    if app::with(|st| st.trash_view || st.open_file.is_none()) {
        return;
    }
    // 把文本框内容同步进内存：标题栏的提醒摘要、分栏实时预览都不必等 1.5s 自动保存
    read_editor_to_state();
    app::with(|st| st.body_dirty = true);
    ui().sync_title();
    crate::outline::refresh_if_open();
    let mode = app::peek(|st| st.preview_mode);
    if mode != 0 {
        unsafe { w::InvalidateRect(ui().preview, std::ptr::null(), 0); }
    }
    // 相对/钟点/每日提醒在敲下的那一刻就登记起点，即使自动保存尚未触发也按首次输入时间计时
    let now = crate::util::now_ms();
    app::with(|st| {
        if let Some(f) = st.open_file.clone() {
            let b = st.body.clone();
            st.anchor_relative_reminders(&f, &b, now);
        }
    });
    unsafe {
        w::SetTimer(hwnd, C::TIMER_AUTOSAVE, app::with(|st| st.prefs.autosave_ms).clamp(300, 10000) as u32, 0);
        w::InvalidateRect(ui().hwnd, std::ptr::null(), 0);
    }
}

fn autosave_tick(_hwnd: w::HWND) {
    unsafe { w::KillTimer(ui().hwnd, C::TIMER_AUTOSAVE); }
    fallible_commit_current();
    unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
    if app::peek(|st| st.preview_mode == 2) {
        unsafe { w::InvalidateRect(ui().preview, std::ptr::null(), 0); }
    }
}

/// 提醒检查：把编辑器里的最新输入同步进内存后扫描全部便签，到点的入弹窗队列。
/// 弹窗不抢焦点；只有用户点了「打开便签」才把主窗口提到前台。
fn remind_tick() {
    let now = crate::util::now_ms();
    let (dues, write_failed) = app::with(|st| st.fire_due_reminders(now));
    if dues.is_empty() {
        if write_failed {
            unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
        }
        return;
    }
    // 引擎可能改写了当前打开的便签（移除已触发的一次性提醒行），把编辑器同步成最新正文
    let open_edit = app::peek(|st| st.open_file.is_some() && !st.trash_view);
    if open_edit {
        resync_editor_preserving_caret();
    }
    let n = dues.len();
    let first_title = dues[0].title.clone();
    let files: Vec<String> = dues.iter().map(|d| d.file.clone()).collect();
    // 一轮到点只响一次，不随队列条数重复；音效偏好由设置对话框写入 prefs.remind_sound
    crate::remindui::play_alert(app::peek(|st| st.prefs.remind_sound));
    for d in dues {
        crate::remindui::enqueue(d);
    }
    // 正在看的那条便签不需要「未读」角标
    app::with(|st| {
        if !st.trash_view {
            if let Some(of) = st.open_file.clone() {
                if files.iter().any(|f| f == &of) {
                    if let Some(nm) = st.note_mut_by_file(&of) {
                        nm.rm_unread = false;
                    }
                    crate::io::save_index(&st.index);
                }
            }
        }
    });
    ui().rebuild_list(true);
    ui().rebuild_tags();
    ui().redraw_all();
    ui().sync_title();
    ui().set_status(&if n == 1 {
        format!("提醒时间到：{first_title}（右下角弹窗可打开便签或稍后提醒）")
    } else {
        format!("有 {n} 条提醒到点：{first_title} 等（右下角逐个显示）")
    });
}

/// 把编辑器文本换成内存里的最新正文，同时把光标按「删掉的前缀长度」平移回原位置，
/// 避免提醒到点移除一行后用户后续输入的字符被插到文首。
fn resync_editor_preserving_caret() {
    unsafe {
        let edit = ui().edit;
        if edit.is_null() || w::IsWindow(edit) == 0 {
            return;
        }
        let old_raw = w::get_window_text(edit);
        let old_lf = crate::util::normalize_newlines(&old_raw);
        let new_lf = app::peek(|st| st.body.clone());
        if old_lf == new_lf {
            return;
        }
        let new_crlf = crate::util::to_crlf(&new_lf);
        let old_wide: Vec<u16> = old_raw.encode_utf16().collect();
        let new_wide: Vec<u16> = new_crlf.encode_utf16().collect();
        let mut start: u32 = 0;
        let mut end: u32 = 0;
        w::send_msg(edit, w::EM_GETSEL, &mut start as *mut u32 as usize, &mut end as *mut u32 as isize);
        let mut prefix = 0usize;
        while prefix < old_wide.len() && prefix < new_wide.len() && old_wide[prefix] == new_wide[prefix] {
            prefix += 1;
        }
        let removed = old_wide.len().saturating_sub(new_wide.len());
        let map = |pos: u32| -> usize {
            let p = pos as usize;
            let np = if p > prefix { p.saturating_sub(removed) } else { p };
            np.min(new_wide.len())
        };
        let ns = map(start);
        let ne = map(end).max(ns);
        fill_editor_from_state();
        w::send_msg(edit, w::EM_SETSEL, ns, ne as isize);
        w::send_msg(edit, w::EM_SCROLLCARET, 0, 0);
        crate::outline::refresh_if_open();
    }
}

/// 弹窗「打开便签」：退出筛选/回收站视图，定位到提醒来源便签并聚焦编辑器。
pub fn open_reminder_note(file: &str) {
    let Some(h) = crate::gui::global_hwnd() else { return };
    let Some((title, deleted)) = app::peek(|st| st.note_by_file(file).map(|n| (n.title.clone(), n.deleted))) else {
        return;
    };
    if deleted {
        ui().set_status("该提醒来自回收站里的便签，已忽略打开请求");
        return;
    }
    unsafe {
        if w::IsIconic(h) != 0 {
            w::ShowWindow(h, w::SW_RESTORE);
        }
        w::ShowWindow(h, w::SW_SHOW);
        w::SetForegroundWindow(h);
    }
    if !fallible_commit_current() {
        return;
    }
    let need_unfilter = app::peek(|st| st.trash_view || !st.filter.trim().is_empty() || !st.selected_tags.is_empty());
    if need_unfilter {
        app::with(|st| {
            st.trash_view = false;
            st.filter.clear();
            st.selected_tags.clear();
        });
        clear_filter_keep_box(Some(String::new()));
    }
    ui().rebuild_list(true);
    ui().rebuild_tags();
    if switch_open_note(file, true) {
        ui().refresh_all();
        ui().set_status(&format!("已打开提醒来源便签：{title}"));
    }
}

/// 提醒正文被界面流程或弹窗改写后，把编辑器、列表、标签和标题栏同步到最新正文。
pub fn refresh_after_reminder_body_change() {
    let open_edit = app::peek(|st| st.open_file.is_some() && !st.trash_view);
    if open_edit && !ui().edit.is_null() && unsafe { w::IsWindow(ui().edit) } != 0 {
        fill_editor_from_state();
    }
    ui().refresh_all();
}

fn poll_external_tick() {
    let (reloaded, msg_opt) = app::with(|st| st.poll_external_changes());
    if reloaded {
        fill_editor_from_state();
        ui().rebuild_list(true);
        ui().sync_title();
        unsafe { w::InvalidateRect(ui().preview, std::ptr::null(), 0); }
    }
    if let Some(msg) = msg_opt {
        // 走状态栏的「警告位」，普通状态文案不再把冲突/外部修改提示盖掉
        app::with(|st| st.status = msg);
    }
    unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
}

// ---------------------------------------------------------------
// 工具栏与各业务动作
// ---------------------------------------------------------------

fn toolbar_action(hwnd: w::HWND, action: draw::ToolAction) {
    use draw::ToolAction::*;
    match action {
        NewMenu => {
            let cmd = popup_toolbar_menu(hwnd, 0, &[(1001, "新建 Markdown 便签 (Ctrl+N)"), (1002, "新建纯文本记事 (TXT)")], None);
            if cmd == 1001 { new_note(hwnd, "md"); } else if cmd == 1002 { new_note(hwnd, "txt"); }
        }
        NewMdQuick => new_note(hwnd, "md"),
        Pin => {
            if app::with(|st| st.trash_view) {
                ui().set_status("回收站中不能置顶便签");
                return;
            }
            let target = selected_file_or_open();
            if let Some(f) = target {
                app::with(|st| st.toggle_pin_for_file(&f));
                ui().rebuild_list(true);
                unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
            } else {
                ui().set_status("请先选择一条便签");
            }
        }
        Color => color_menu(hwnd, 2),
        Delete => delete_open(hwnd),
        ModeEdit => set_preview_mode(hwnd, 0),
        ModeSplit => set_preview_mode(hwnd, 2),
        ModePreview => set_preview_mode(hwnd, 1),
        Topmost => toggle_window_topmost(),
        MoreMenu => more_menu(hwnd),
    }
}

fn selected_file_or_open() -> Option<String> {
    let sel = LIST_SEL.with(|s| s.get());
    // 注意：本函数自身会用 app::with 取状态，任何调用它的地方都不许再包在 app::with 闭包里
    app::with(|st| {
        if sel >= 0 {
            if let Some(n) = st.visible().get(sel as usize) {
                return Some(n.file.clone());
            }
        }
        st.open_file.clone()
    })
}

fn color_of_file(file: &str) -> i32 {
    app::peek(|st| st.note_by_file(file).map(|n| n.color).unwrap_or(-1))
}

fn toggle_window_topmost() {
    let new_val = app::with(|st| {
        st.prefs.window_topmost = !st.prefs.window_topmost;
        st.save_prefs();
        st.prefs.window_topmost
    });
    apply_window_topmost(ui().hwnd, new_val);
    unsafe { w::InvalidateRect(ui().hwnd, std::ptr::null(), 0); }
    ui().set_status(if new_val { "窗口已置顶显示" } else { "已取消窗口置顶" });
}

fn set_preview_mode(hwnd: w::HWND, mode: u8) {
    if app::with(|st| st.trash_view) && mode != 0 {
        ui().set_status("请先返回便签列表（点击底部状态栏「回收站视图」按钮）");
        return;
    }
    if mode != 0 && !app::with(|st| st.current_note_is_md()) {
        ui().set_status("纯文本便签没有 Markdown 预览，已保持编辑模式");
        app::with(|st| st.preview_mode = 0);
        ui().layout();
        unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
        return;
    }
    if mode != 0 {
        fallible_commit_current();
    }
    app::with(|st| st.preview_mode = mode);
    ui().layout();
    ui().redraw_all();
}

fn cycle_preview(hwnd: w::HWND) {
    let cur = app::with(|st| st.preview_mode);
    set_preview_mode(hwnd, if cur == 0 { 1 } else { 0 });
}

fn popup_toolbar_menu(hwnd: w::HWND, btn_index: usize, items: &[(usize, &str)], checked: Option<usize>) -> usize {
    unsafe {
        apply_menu_theme();
        let menu = w::CreatePopupMenu();
        if menu.is_null() { return 0; }
        for (id, label) in items {
            let ws = w::w(label);
            w::AppendMenuW(menu, w::MF_STRING, *id, ws.as_ptr());
        }
        if let Some(cid) = checked {
            w::CheckMenuItem(menu, cid as u32, w::MF_CHECKED);
        }
        let rects = draw::current_toolbar_rects();
        let mut pt = w::POINT { x: 100, y: 40 };
        if let Some(r) = rects.get(btn_index) {
            pt.x = r.rect.left;
            pt.y = r.rect.bottom + 2;
        }
        w::ClientToScreen(hwnd, &mut pt);
        w::SetForegroundWindow(hwnd);
        let cmd = w::TrackPopupMenu(menu, w::TPM_RETURNCMD | w::TPM_LEFTALIGN | w::TPM_TOPALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
        w::DestroyMenu(menu);
        w::PostMessageW(hwnd, w::WM_NULL, 0, 0);
        cmd as usize
    }
}

fn color_menu(hwnd: w::HWND, btn_index: usize) {
    let items: Vec<(usize, &str)> = vec![
        (3099, "无色"), (3100, "淡蓝"), (3101, "淡绿"), (3102, "淡紫"), (3103, "淡黄"), (3104, "淡红"), (3105, "灰"),
    ];
    // 先取文件、再查颜色：绝不在 app::with 闭包里调用会再次 app::with 的 helper
    let cur_color = selected_file_or_open().map(|x| color_of_file(&x)).unwrap_or(-1);
    let checked = if cur_color < 0 { 3099 } else { 3100 + cur_color as usize };
    let cmd = popup_toolbar_menu(hwnd, btn_index, &items, Some(checked));
    let col = if cmd == 3099 { Some(-1) } else if cmd >= 3100 && cmd <= 3105 { Some((cmd - 3100) as i32) } else { None };
    if let Some(c) = col {
        if let Some(f) = selected_file_or_open() {
            app::with(|st| st.set_color_for_file(&f, c));
            ui().rebuild_list(true);
            unsafe { w::InvalidateRect(hwnd, std::ptr::null(), 0); }
        }
    }
}

fn more_menu(hwnd: w::HWND) {
    let idx = draw::current_toolbar_rects().len().saturating_sub(1);
    let items = [
        (4001, "重命名便签 (F2)"),
        (4015, "桌面贴纸模式"),
        (4016, "文档大纲 开/关 (Ctrl+Shift+O)"),
        (4014, "设置提醒…"),
        (4002, "历史版本恢复…"),
        (4013, "文内查找 (Ctrl+F)"),
        (4003, "打开 / 返回 回收站"),
        (4004, "导出全部 JSON 备份…"),
        (4005, "导出当前便签为 md/txt…"),
        (4006, "导入 JSON 备份…"),
        (4007, "导入外部 md/txt 文件（可多选）…"),
        (4008, "窗口置顶 开/关 (Ctrl+Shift+T)"),
        (4010, "深色模式 开/关"),
        (4011, "偏好设置…"),
        (4012, "快捷键说明 (F1)"),
        (4009, "退出便签"),
    ];
    let cmd = popup_toolbar_menu(hwnd, idx, &items, None);
    match cmd {
        4001 => rename_flow(hwnd),
        4015 => sticker_flow(hwnd),
        4016 => crate::outline::toggle(hwnd),
        4014 => reminder_flow(hwnd),
        4002 => history_flow(hwnd),
        4013 => open_find_bar(hwnd),
        4003 => toggle_trash_view(),
        4004 => export_flow(hwnd),
        4005 => export_single_flow(hwnd),
        4006 => import_flow(hwnd),
        4007 => import_external_flow(hwnd),
        4008 => toggle_window_topmost(),
        4010 => {
            app::with(|st| {
                st.prefs.dark_mode = if st.prefs.dark_mode == 2 { 1 } else { 2 };
                st.save_prefs();
            });
            apply_theme_mode(hwnd);
            ui().set_status(if C::is_dark() { "已切换为深色模式" } else { "已切换为浅色模式" });
        }
        4011 => open_settings_dialog(hwnd),
        4012 => show_shortcuts_help(hwnd),
        4009 => quit_app(hwnd),
        _ => {}
    }
}

/// 贴纸模式：把当前便签钉成桌面置顶小窗（命令 4015 / 列表右键 5205）。
fn sticker_flow(_hwnd: w::HWND) {
    if app::peek(|st| st.trash_view) {
        ui().set_status("回收站里的便签不能开桌面贴纸");
        return;
    }
    let Some(file) = selected_file_or_open() else {
        ui().set_status("请先选择一条便签");
        return;
    };
    match crate::sticker::open(&file) {
        Ok(()) => ui().set_status("已打开桌面贴纸：拖标题条移动，右下角改大小，Esc 或 ✕ 收起，↩ 回主窗口"),
        Err(e) => ui().set_status(&format!("打开桌面贴纸失败：{e}")),
    }
}

/// 打开贴纸前：把主窗口编辑器最新内容提交到磁盘，返回是否成功。
pub fn commit_main_for_sticker() -> bool {
    read_editor_to_state();
    app::with(|st| st.prepare_switch().is_ok())
}

/// 提交后刷新主窗口列表、标签与文档栏（贴纸窗口接管编辑时主窗口可能处于隐藏状态，只刷新数据缓存）。
pub fn refresh_after_editor_commit(_main: w::HWND) {
    // 主窗口刚提交的正文同步给贴纸（贴纸有未保存输入时由用户自己的下一次保存决定归属）
    if let Some(of) = app::peek(|st| if st.trash_view { None } else { st.open_file.clone() }) {
        crate::sticker::sync_from_state(&of);
    }
    draw::rebuild_card_cache();
    list_select_open_index();
    unsafe {
        if !ui().list.is_null() {
            w::InvalidateRect(ui().list, std::ptr::null(), 0);
        }
        if !ui().tags.is_null() {
            w::InvalidateRect(ui().tags, std::ptr::null(), 0);
        }
        if !ui().docbar.is_null() {
            w::InvalidateRect(ui().docbar, std::ptr::null(), 0);
        }
        if !ui().preview.is_null() {
            w::InvalidateRect(ui().preview, std::ptr::null(), 0);
        }
        w::InvalidateRect(ui().hwnd, std::ptr::null(), 0);
    }
    ui().sync_title();
}

/// 贴纸保存后：若主窗口当前打开的正是这条便签，把编辑器文本同步为最新正文（保留光标位置）。
pub fn sync_main_after_sticker(_main: w::HWND, file: &str) {
    let same_open = app::peek(|st| !st.trash_view && st.open_file.as_deref() == Some(file));
    if same_open {
        resync_editor_preserving_caret();
    }
    ui().rebuild_list(true);
    ui().rebuild_tags();
    unsafe {
        if !ui().docbar.is_null() {
            w::InvalidateRect(ui().docbar, std::ptr::null(), 0);
        }
        if !ui().preview.is_null() {
            w::InvalidateRect(ui().preview, std::ptr::null(), 0);
        }
        w::InvalidateRect(ui().hwnd, std::ptr::null(), 0);
    }
    ui().sync_title();
}

/// 贴纸标题条「↩」或双击：回到主窗口编辑这条便签。
pub fn open_note_from_sticker(file: &str) {
    let Some(h) = crate::gui::global_hwnd() else { return };
    unsafe {
        if w::IsIconic(h) != 0 {
            w::ShowWindow(h, w::SW_RESTORE);
        }
        w::ShowWindow(h, w::SW_SHOW);
        w::SetForegroundWindow(h);
    }
    if !fallible_commit_current() {
        return;
    }
    let need_unfilter = app::peek(|st| st.trash_view || !st.filter.trim().is_empty() || !st.selected_tags.is_empty());
    if need_unfilter {
        app::with(|st| {
            st.trash_view = false;
            st.filter.clear();
            st.selected_tags.clear();
        });
        clear_filter_keep_box(Some(String::new()));
    }
    ui().rebuild_list(true);
    ui().rebuild_tags();
    if switch_open_note(file, true) {
        ui().refresh_all();
        ui().set_status("已从桌面贴纸返回主窗口编辑");
    }
}

/// 预览里点击 `[[目标笔记]]`：按标题（不区分大小写）在当前未删除便签里找到目标并跳过去。
/// 找不到时只在状态栏提示，不改动当前便签与筛选。
pub fn follow_wiki_link(target: &str) {
    let target = target.trim();
    if target.is_empty() {
        return;
    }
    // 在全部未删除便签里找（含被当前筛选暂时隐藏的），不受搜索/标签筛选状态干扰；
    // 找不到时再允许按标题子串匹配；标题完全相同优先于子串。
    let found: Option<(String, String)> = app::peek(|st| {
        let lower = target.to_lowercase();
        let mut exact: Option<(String, String)> = None;
        let mut partial: Option<(String, String)> = None;
        for n in st.index.notes.iter().filter(|n| !n.deleted) {
            let t = n.title.to_lowercase();
            if t == lower {
                exact = Some((n.file.clone(), n.title.clone()));
                break;
            }
            if partial.is_none() && t.contains(&lower) {
                partial = Some((n.file.clone(), n.title.clone()));
            }
        }
        exact.or(partial)
    });
    let Some((file, title)) = found else {
        ui().set_status(&format!("未找到标题包含「{target}」的便签"));
        return;
    };
    // 跳转目标若被当前搜索/标签筛选或回收站视图挡住，先清掉筛选，否则列表里看不到它
    let hidden = app::peek(|st| st.trash_view || !st.filter.trim().is_empty() || !st.selected_tags.is_empty());
    if hidden {
        app::with(|st| {
            st.trash_view = false;
            st.filter.clear();
            st.selected_tags.clear();
        });
        clear_filter_keep_box(Some(String::new()));
        ui().rebuild_list(true);
        ui().rebuild_tags();
    }
    if switch_open_note(&file, false) {
        ui().refresh_all();
        ui().set_status(&format!("已跳转到 [[{title}]]"));
    }
}

/// 大纲窗口点击条目：退出纯预览让编辑器可见，光标定位到标题行首并滚动到可见，焦点交还主窗口编辑器。
pub fn outline_jump(line_idx: usize, level: u8, text: &str) {
    unsafe {
        if app::peek(|st| st.trash_view || st.open_file.is_none()) {
            ui().set_status("大纲跳转：当前没有打开的便签");
            return;
        }
        read_editor_to_state();
        let body = app::peek(|st| st.body.clone());
        let lf_lines: Vec<&str> = body.split('\n').collect();
        let Some(line) = lf_lines.get(line_idx) else {
            ui().set_status("大纲已过期，已刷新，请再点一次");
            crate::outline::refresh_if_open();
            return;
        };
        let cur = line.trim_start().trim_start_matches('#').trim();
        if !cur.contains(text.split_whitespace().next().unwrap_or(text)) && !text.contains(cur) {
            ui().set_status("正文已改动，大纲已刷新，请再点一次");
            crate::outline::refresh_if_open();
            return;
        }
        // 进入编辑视图（纯预览时显示编辑器）；分栏保持分栏
        if app::peek(|st| st.preview_mode == 1) {
            app::with(|st| st.preview_mode = 0);
            ui().layout();
        }
        // 行首在 CRLF 文本里的 UTF-16 偏移
        let mut off: usize = 0;
        for l in lf_lines.iter().take(line_idx) {
            off += l.encode_utf16().count() + 2;
        }
        let edit = ui().edit;
        let main = ui().hwnd;
        if w::IsIconic(main) != 0 {
            w::ShowWindow(main, w::SW_RESTORE);
        }
        w::ShowWindow(main, w::SW_SHOW);
        w::SetForegroundWindow(main);
        w::SetFocus(edit);
        w::send_msg(edit, w::EM_SETSEL, off, off as isize);
        w::send_msg(edit, w::EM_SCROLLCARET, 0, 0);
        w::InvalidateRect(main, std::ptr::null(), 0);
        ui().set_status(&format!("已跳转到 H{level}「{text}」（第 {} 行）", line_idx + 1));
    }
}

pub fn show_shortcuts_help(hwnd: w::HWND) {
    let help = "便签快捷键一览\n\n全局热键（任何软件界面都可用，可在「偏好设置」里改成别的组合；被占用时启动日志会点名）：\n  Ctrl + Alt + N   全局新建 Markdown 便签\n  Ctrl + Alt + B   唤醒并显示主窗口\n\n窗口内快捷键：\n  Ctrl + N         新建 Markdown 便签\n  Ctrl + S         立即保存\n  Ctrl + F         文内查找（Enter 下一个 / Shift+Enter 上一个 / Esc 关闭）\n  Ctrl + Shift + F 跨笔记搜索（聚焦左侧搜索框）\n  Ctrl + E         编辑 / 预览 切换\n  Ctrl + Shift + E 左右分栏（编辑 + 预览）\n  Ctrl + Shift + T 窗口置顶 开关\n  Ctrl + Shift + P 把当前便签打开为桌面贴纸（无边框置顶小窗，Esc 或 ✕ 收起，Ctrl+S 立即保存）\n  Ctrl + Shift + O 打开/收起文档大纲（列出当前便签的 H1/H2 标题，点击条目跳转）\n  Ctrl + Backspace 删除光标前一个词\n  Tab              插入 4 空格缩进\n  F2               重命名当前便签\n  F1               打开本快捷键说明\n  Esc              先收起查找条；否则退出回收站视图 / 预览，或清除标签与搜索筛选\n\n列表中：↑↓ 切换便签，PageUp/PageDown 翻页，Home/End 首尾，Enter 编辑，Delete 移入回收站。\n标签面板：支持同时选中多个标签，右上角可切换「全部满足 / 任一满足」。\nMarkdown 预览：蓝色下划线链接可直接点击在浏览器打开；[[笔记标题]] 蓝色双链点击后在应用内跳转到标题匹配的便签（不区分大小写，全等优先，其次子串；回收站里的不算）。\n\n提醒：在便签正文里单独写一行「@提醒 时间 说明」，或在「更多」/ 右键菜单选「设置提醒…」。\n  例：@提醒 +30m 喝水（首次输入起计时，只响一次）\n      @提醒 09:30 站会（下一次到这个钟点，只响一次）\n      @提醒 每天 09:00 晨会（每天重复）\n      @提醒 2026-12-29 14:30 交周报（指定日期时刻）\n  到点后屏幕右下角弹出提醒卡（不抢焦点），可「打开便签」「稍后 5 分钟」或「知道了」；\n  一次性提醒触发后该行自动从正文移除，每日提醒保留并在第二天同一时刻再次提醒。";
    msgbox_info_w(hwnd, "快捷键与使用说明", help);
}

fn list_context_menu(hwnd: w::HWND) {
    let in_trash = app::peek(|st| st.trash_view);
    // 先取文件、再查颜色，避免在 app::with 闭包里再次 app::with 造成 RefCell 二次可变借用
    let cur_color = selected_file_or_open().map(|x| color_of_file(&x)).unwrap_or(-1);
    unsafe {
        apply_menu_theme();
        let menu = w::CreatePopupMenu();
        if menu.is_null() { return; }
        let add = |id: usize, s: &str, checked: bool| {
            let ws = w::w(s);
            w::AppendMenuW(menu, w::MF_STRING | if checked { w::MF_CHECKED } else { 0 }, id, ws.as_ptr());
        };
        if in_trash {
            add(5001, "恢复此便签", false);
            add(5002, "永久彻底删除", false);
            add(5003, "返回便签列表", false);
        } else {
            add(5001, "打开编辑", false);
            add(5002, "置顶 / 取消置顶", false);
            add(5003, "重命名 (F2)", false);
            w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
            for (i, n) in ["淡蓝", "淡绿", "淡紫", "淡黄", "淡红", "灰"].iter().enumerate() {
                add(5100 + i, n, cur_color == i as i32);
            }
            add(5106, "无色", cur_color < 0);
            w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
            add(5204, "设置提醒…", false);
            add(5205, "桌面贴纸模式", false);
            w::AppendMenuW(menu, w::MF_SEPARATOR, 0, std::ptr::null());
            add(5201, "清空此便签的全部标签", false);
            add(5202, "导出为 md/txt…", false);
            add(5203, "移入回收站", false);
        }
        let mut pt: w::POINT = std::mem::zeroed();
        w::GetCursorPos(&mut pt);
        w::SetForegroundWindow(hwnd);
        let cmd = w::TrackPopupMenu(menu, w::TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, std::ptr::null());
        w::DestroyMenu(menu);
        w::PostMessageW(hwnd, w::WM_NULL, 0, 0);
        match cmd {
            5001 => if in_trash { restore_selected_trash() } else { open_list_index(LIST_SEL.with(|s| s.get()).max(0), true) },
            5002 => if in_trash { purge_selected_trash(hwnd) } else {
                if let Some(f) = selected_file_or_open() {
                    app::with(|st| st.toggle_pin_for_file(&f));
                    ui().rebuild_list(true);
                }
            },
            5003 => if in_trash { toggle_trash_view() } else { rename_flow(hwnd) },
            c if c >= 5100 && c <= 5105 => if let Some(f) = selected_file_or_open() {
                app::with(|st| st.set_color_for_file(&f, (c - 5100) as i32));
                ui().rebuild_list(true);
            },
            5106 => if let Some(f) = selected_file_or_open() {
                app::with(|st| st.set_color_for_file(&f, -1));
                ui().rebuild_list(true);
            },
            5201 => clear_tags_for_open(),
            5202 => export_single_flow(hwnd),
            5203 => delete_open(hwnd),
            5204 => reminder_flow(hwnd),
            5205 => sticker_flow(hwnd),
            _ => {}
        }
    }
}

fn clear_tags_for_open() {
    let Some(file) = selected_file_or_open() else { return; };
    let tags = app::peek(|st| st.note_by_file(&file).map(|n| n.tags.clone()).unwrap_or_default());
    if tags.is_empty() {
        ui().set_status("该便签没有标签可清空");
        return;
    }
    // 一次调用批量移除全部标签：整篇只读写一次磁盘、只产生一条历史快照
    match app::with(|st| st.remove_tags_from_note(&file, &tags)) {
        Ok(()) => {
            open_note_for_ui(&file, false);
            ui().refresh_all();
            ui().set_status(&format!("已清空 {} 个标签（排版原样保留，修改前已留档历史）", tags.len()));
        }
        Err(e) => {
            ui().set_status(&format!("清空标签失败：{e}"));
        }
    }
}

fn toggle_trash_view() {
    // 进入/退出回收站视图会替换编辑器缓冲，必须先过保存门禁
    if !fallible_commit_current() {
        ui().set_status("保存失败：已取消切换回收站视图，未保存内容仍在编辑器里");
        return;
    }
    let in_trash = app::with(|st| {
        st.trash_view = !st.trash_view;
        st.trash_view
    });
    LIST_SEL.with(|s| s.set(0));
    LIST_SCROLL.with(|s| s.set(0));
    if in_trash {
        let first_trash = app::with(|st| st.visible().first().map(|n| n.file.clone()));
        app::with(|st| {
            st.open_file = first_trash.clone();
            st.preview_mode = 0;
            st.body_dirty = false;
            if let Some(ft) = &first_trash {
                if let Some(n) = st.note_by_file(ft) {
                    st.body = format!("回收站便签：{}\n\n正文大小 {} 字节。如需查看全文，可点击下方「恢复选中」后再查看。", n.title, crate::io::read_body(n).len());
                }
            } else {
                st.body.clear();
            }
        });
        fill_editor_from_state();
        ui().set_status("回收站视图（选中后点左下「恢复选中」，或点底部状态栏「回收站视图」返回）");
    } else {
        // 离开回收站视图：回收站预览用的是占位文本而不是真实正文，
        // 必须先清掉打开状态，再按正常流程从磁盘重新载入第一条便签（否则同文件会被 open_note 的早退逻辑跳过）。
        app::with(|st| {
            st.open_file = None;
            st.body.clear();
            st.body_dirty = false;
        });
        let first = app::with(|st| st.visible().first().map(|n| n.file.clone()));
        if let Some(f) = first {
            open_note_for_ui(&f, false);
        } else {
            clear_editor_view();
        }
        ui().set_status("已返回便签列表");
    }
    ui().rebuild_list(false);
    ui().layout();
    ui().redraw_all();
    ui().sync_title();
}

fn restore_selected_trash() {
    let target = app::with(|st| {
        st.visible().get(LIST_SEL.with(|s| s.get()).max(0) as usize).map(|n| n.file.clone())
    });
    let Some(f) = target else {
        ui().set_status("请先在左侧列表选中要恢复的便签");
        return;
    };
    match app::with(|st| st.restore_note(&f)) {
        Ok(()) => {
            let msg = app::peek(|st| st.status.clone());
            ui().rebuild_list(true);
            ui().rebuild_tags();
            ui().set_status(&msg);
        }
        Err(e) => {
            ui().set_status(&format!("恢复失败：{e}"));
        }
    }
}

fn purge_selected_trash(hwnd: w::HWND) {
    let target = app::with(|st| {
        st.visible().get(LIST_SEL.with(|s| s.get()).max(0) as usize).map(|n| (n.file.clone(), n.title.clone()))
    });
    let Some((f, title)) = target else {
        ui().set_status("请先选中要永久删除的便签");
        return;
    };
    if msgbox_yesno_safe(hwnd, "永久删除", &format!("永久删除「{title}」？\n正文和它的全部历史快照都会被彻底删除，无法恢复！")) {
        match app::with(|st| st.purge_trash_item(&f)) {
            Ok(()) => {
                ui().rebuild_list(true);
                ui().rebuild_tags();
                ui().set_status("已永久删除该便签");
            }
            Err(e) => {
                ui().rebuild_list(true);
                ui().set_status(&format!("删除未完成：{e}"));
            }
        }
    }
}

fn new_note(hwnd: w::HWND, kind: &str) {
    // 新建会替换编辑器缓冲，必须先过保存门禁
    if !fallible_commit_current() {
        ui().set_status("保存失败：已取消新建，未保存内容仍在编辑器里");
        return;
    }
    let file = app::with(|st| {
        st.trash_view = false;
        st.filter.clear();
        st.selected_tags.clear();
        st.new_note(kind)
    });
    clear_filter_keep_box(Some(String::new()));
    if let Some(f) = file {
        open_note_for_ui(&f, false);
        unsafe {
            w::SetFocus(ui().edit);
            w::send_msg(ui().edit, w::EM_SETSEL, 0, 0);
        }
    } else {
        ui().set_status("新建失败：数据目录可能不可写");
    }
    let _ = hwnd;
}

fn delete_open(hwnd: w::HWND) {
    if app::peek(|st| st.trash_view) {
        purge_selected_trash(hwnd);
        return;
    }
    let Some(file) = selected_file_or_open() else {
        ui().set_status("没有可删除的便签");
        return;
    };
    if app::peek(|st| st.open_file.as_deref() == Some(file.as_str()) && st.body_dirty) {
        if !fallible_commit_current() {
            ui().set_status("保存失败：已取消删除，未保存内容仍在编辑器里");
            return;
        }
    }
    let title = app::peek(|st| st.note_by_file(&file).map(|n| n.title.clone()).unwrap_or_default());
    if msgbox_yesno_safe(hwnd, "移入回收站", &format!("将「{title}」移入回收站？\n\n回收站会保留 30 天，期间随时可以完整恢复。")) {
        if let Err(e) = app::with(|st| st.delete_by_file(&file)) {
            // 移动失败：索引不标记删除，正文原样留在 notes\ 里
            ui().rebuild_list(true);
            ui().set_status(&e);
            return;
        }
        let next = app::peek(|st| st.visible().first().map(|n| n.file.clone()));
        if let Some(nf) = next {
            open_note_for_ui(&nf, false);
        } else {
            app::with(|st| st.preview_mode = 0);
            clear_editor_view();
            ui().layout();
            ui().sync_title();
        }
        crate::sticker::close_if_showing(&file);
        ui().rebuild_tags();
        ui().rebuild_list(false);
        ui().set_status("已移入回收站（可在「更多 → 回收站」恢复）");
    }
}

fn rename_flow(hwnd: w::HWND) {
    if app::peek(|st| st.trash_view) {
        ui().set_status("回收站里的便签不能重命名，请先恢复");
        return;
    }
    let target = selected_file_or_open();
    let Some(file) = target else {
        ui().set_status("请先选择一条便签");
        return;
    };
    let cur = app::peek(|st| st.note_by_file(&file).map(|n| n.title.clone()).unwrap_or_default());
    let Some(new_name) = input_box(hwnd, "重命名便签", "新标题（保留 #标签，正文不覆盖）：", &cur) else {
        return;
    };
    let t = new_name.trim();
    if t.is_empty() { return; }
    match app::with(|st| st.rename_by_file(&file, t)) {
        Ok(()) => {
            open_note_for_ui(&file, false);
            ui().refresh_all();
            ui().set_status("已重命名（正文首行已更新，修改前已留档历史）");
        }
        Err(e) => {
            ui().refresh_all();
            ui().set_status(&format!("重命名失败：{e}"));
        }
    }
}

fn history_flow(hwnd: w::HWND) {
    fallible_commit_current();
    let Some(file) = app::with(|st| st.open_file.clone()) else {
        ui().set_status("请先打开一条便签再查看历史版本");
        return;
    };
    let entries = app::with(|st| st.note_by_file(&file).map(|n| crate::io::list_history_entries(n)).unwrap_or_default());
    if entries.is_empty() {
        msgbox_info_w(hwnd, "历史版本", "当前便签还没有历史快照。\n每次覆盖保存或重命名前都会自动按便签独立保存最近 20 个历史版本。");
        return;
    }
    let times: Vec<String> = entries.iter().map(|(_, ts)| crate::util::format_when(*ts)).collect();
    let times_ref: Vec<&str> = times.iter().map(|s| s.as_str()).collect();
    let snaps: Vec<String> = entries.iter().map(|(p, _)| crate::io::read_history_entry(p)).collect();

    let (action, idx) = history_dialog(hwnd, "历史版本恢复（左侧选时间，右侧预览内容）", &times_ref, &snaps);
    if action == 0 {
        return;
    }
    let Some(snap_text) = snaps.get(idx).cloned() else { return; };
    let Some((snap_path, _)) = entries.get(idx) else { return; };
    let _ = snap_path;

    if action == 1 {
        // 恢复为新便签
        let kind = app::with(|st| st.note_by_file(&file).map(|n| n.kind.clone()).unwrap_or_else(|| "md".into()));
        match crate::io::create_note(&crate::util::derive_title(&snap_text), &kind, &snap_text) {
            Ok(n) => {
                let nf = n.file.clone();
                app::with(|st| {
                    st.index.notes.push(n);
                    st.rebuild_items();
                    st.trash_view = false;
                    st.filter.clear();
                    st.selected_tags.clear();
                    crate::io::save_index(&st.index);
                });
                clear_filter_keep_box(Some(String::new()));
                open_note_for_ui(&nf, false);
                ui().refresh_all();
                ui().set_status("所选历史版本已恢复为一条新便签");
            }
            Err(e) => msgbox_info_w(hwnd, "恢复失败", &e.to_string()),
        }
    } else if action == 2 {
        app::with(|st| {
            if let Some(n) = st.note_by_file(&file).cloned() {
                let cur_disk = crate::io::read_body(&n);
                crate::io::save_history_snapshot(&n, &cur_disk, &n.kind);
                if crate::io::write_body(&n, &snap_text).is_ok() {
                    st.sync_note_meta_from_disk(&file);
                    st.reload_open_note_from_disk(&file);
                }
            }
        });
        open_note_for_ui(&file, false);
        ui().refresh_all();
        ui().set_status("已用所选历史版本覆盖当前便签（覆盖前内容已备份到历史）");
    }
}

fn export_flow(hwnd: w::HWND) {
    if !fallible_commit_current() {
        ui().set_status("保存失败：已取消导出，未保存内容仍在编辑器里");
        return;
    }
    let default = crate::io::exe_dir().join(format!("bianqian-backup-{}.json", crate::util::now_ms()));
    let path = save_dialog(hwnd, "导出全部便签", "JSON 备份 (*.json)\0*.json\0\0", &default.to_string_lossy(), "json");
    if path.is_empty() { return; }
    // 导出直接用内存状态（含回收站条目与偏好），不再重读磁盘 index.json
    let (idx, prefs, mem) = app::peek(|st| (st.index.clone(), st.prefs.clone(), st.export_mem_body().map(|(f, b)| (f.to_string(), b.to_string()))));
    let mem_ref = mem.as_ref().map(|(f, b)| (f.as_str(), b.as_str()));
    match crate::io::export_to(std::path::Path::new(&path), &idx, mem_ref, Some(&prefs)) {
        Ok(()) => ui().set_status(&format!("已导出全部备份（含回收站与偏好）到 {path}")),
        Err(e) => msgbox_info_w(hwnd, "导出失败", &e),
    }
}

fn export_single_flow(hwnd: w::HWND) {
    if !fallible_commit_current() {
        ui().set_status("保存失败：已取消导出，未保存内容仍在编辑器里");
        return;
    }
    let Some(file) = selected_file_or_open() else { return; };
    let Some(note) = app::peek(|st| st.note_by_file(&file).cloned()) else { return; };
    let ext = if note.kind == "txt" { "txt" } else { "md" };
    let safe_title: String = note.title.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect();
    let default_name = crate::io::exe_dir().join(format!("{safe_title}.{ext}"));
    let filter = format!("Markdown (*.md)\0*.md\0纯文本 (*.txt)\0*.txt\0\0");
    let path = save_dialog(hwnd, "导出当前便签", &filter, &default_name.to_string_lossy(), ext);
    if path.is_empty() { return; }
    match crate::io::export_single_note(&note, std::path::Path::new(&path)) {
        Ok(()) => ui().set_status(&format!("已导出到 {path}")),
        Err(e) => msgbox_info_w(hwnd, "导出失败", &e),
    }
}

fn import_flow(hwnd: w::HWND) {
    let path = open_dialog(hwnd, "导入 JSON 备份", "JSON 备份 (*.json)\0*.json\0\0");
    if path.is_empty() { return; }
    if !fallible_commit_current() {
        ui().set_status("保存失败：已取消导入，未保存内容仍在编辑器里");
        return;
    }
    match crate::io::import_notes_from(std::path::Path::new(&path)) {
        Ok(new_notes) => {
            let n = new_notes.len();
            let first_new_file = new_notes.first().map(|x| x.file.clone());
            app::with(|st| {
                st.index.notes.extend(new_notes);
                st.rebuild_items();
                st.trash_view = false;
                st.filter.clear();
                st.selected_tags.clear();
                crate::io::save_index(&st.index);
            });
            clear_filter_keep_box(Some(String::new()));
            if let Some(f) = first_new_file {
                open_note_for_ui(&f, false);
            }
            ui().refresh_all();
            ui().set_status(&format!("已成功导入并显示 {n} 条便签"));
        }
        Err(e) => msgbox_info_w(hwnd, "导入失败", &e),
    }
}

fn import_external_flow(hwnd: w::HWND) {
    let paths = open_dialog_multi(hwnd, "选择要导入的 Markdown / TXT 文件（可多选）", "Markdown / 文本 (*.md;*.txt)\0*.md;*.txt\0Markdown (*.md)\0*.md\0纯文本 (*.txt)\0*.txt\0\0");
    if paths.is_empty() { return; }
    let mut first_new: Option<String> = None;
    let mut fail_cnt = 0usize;
    for p in &paths {
        match crate::io::import_single_file_into(std::path::Path::new(p)) {
            Ok(note) => {
                if first_new.is_none() { first_new = Some(note.file.clone()); }
                app::with(|st| { st.index.notes.push(note); });
            }
            Err(_) => fail_cnt += 1,
        }
    }
    app::with(|st| {
        st.rebuild_items();
        st.trash_view = false;
        st.filter.clear();
        st.selected_tags.clear();
        crate::io::save_index(&st.index);
    });
    clear_filter_keep_box(Some(String::new()));
    if let Some(f) = first_new {
        open_note_for_ui(&f, false);
    }
    ui().refresh_all();
    ui().set_status(&format!("已导入外部文件{}", if fail_cnt > 0 { format!("，{fail_cnt} 个失败") } else { String::new() }));
}

fn open_dialog(hwnd: w::HWND, title: &str, filter: &str) -> String {
    unsafe {
        let mut ofn: w::OPENFILENAMEW = std::mem::zeroed();
        let mut buf = vec![0u16; 2048];
        let t = w::w(title);
        let f = w::w(filter);
        ofn.lStructSize = std::mem::size_of::<w::OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = f.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = 2048;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = w::OFN_FILEMUSTEXIST | w::OFN_PATHMUSTEXIST | w::OFN_EXPLORER | w::OFN_NOCHANGEDIR | w::OFN_HIDEREADONLY;
        if w::GetOpenFileNameW(&mut ofn) == 0 { return String::new(); }
        w::from_w(buf.as_ptr())
    }
}

fn open_dialog_multi(hwnd: w::HWND, title: &str, filter: &str) -> Vec<String> {
    unsafe {
        let mut ofn: w::OPENFILENAMEW = std::mem::zeroed();
        let mut buf = vec![0u16; 8192];
        let t = w::w(title);
        let f = w::w(filter);
        ofn.lStructSize = std::mem::size_of::<w::OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = f.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = 8192;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = w::OFN_FILEMUSTEXIST | w::OFN_PATHMUSTEXIST | w::OFN_EXPLORER | w::OFN_NOCHANGEDIR | w::OFN_ALLOWMULTISELECT | w::OFN_HIDEREADONLY;
        if w::GetOpenFileNameW(&mut ofn) == 0 { return Vec::new(); }
        let mut parts: Vec<String> = Vec::new();
        let mut cur: Vec<u16> = Vec::new();
        for &u in buf.iter() {
            if u == 0 {
                if cur.is_empty() { break; }
                parts.push(String::from_utf16_lossy(&cur));
                cur.clear();
            } else { cur.push(u); }
        }
        if parts.len() <= 1 { return parts; }
        let dir = parts.remove(0);
        parts.into_iter().map(|name| format!("{dir}\\{name}")).collect()
    }
}

fn save_dialog(hwnd: w::HWND, title: &str, filter: &str, default: &str, ext: &str) -> String {
    unsafe {
        let mut ofn: w::OPENFILENAMEW = std::mem::zeroed();
        let mut buf: Vec<u16> = w::w(default);
        buf.resize(2048, 0);
        let t = w::w(title);
        let f = w::w(filter);
        ofn.lStructSize = std::mem::size_of::<w::OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = f.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = 2048;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = w::OFN_OVERWRITEPROMPT | w::OFN_PATHMUSTEXIST | w::OFN_EXPLORER | w::OFN_NOCHANGEDIR | w::OFN_HIDEREADONLY;
        let def: Vec<u16> = w::w(ext);
        ofn.lpstrDefExt = def.as_ptr();
        if w::GetSaveFileNameW(&mut ofn) == 0 { return String::new(); }
        w::from_w(buf.as_ptr())
    }
}

// ---------------------------------------------------------------
// 统一模态对话框（输入框 / 历史版本预览 / 偏好设置）
// 使用栈上共享状态指针通过 lpCreateParams 传递，绝不读写已销毁窗口属性。
// -------------------------------------------------------------

enum DialogKind {
    Input,
    History { snaps: Vec<String> },
    Settings,
    Remind { body: String },
}

struct ModalState {
    kind: DialogKind,
    action: i32, // 0=取消, 1=按钮1, 2=按钮2, 3=按钮3
    text_result: String,
    selected_idx: usize,
    /// 自绘提示条文字（按控件真实字体折行，永不截断）
    prompt: String,
}

/// 用控件实际字体的 DC 量出「这段提示按 content_w 折行后」的总高度。
unsafe fn prompt_height(dlg: w::HWND, text: &str, content_w: i32, pad_v: i32) -> i32 {
    unsafe {
        let hdc = w::GetDC(dlg);
        if hdc.is_null() {
            return crate::gui::dpi_scale(34);
        }
        let old = w::SelectObject(hdc, C::font_ui() as w::HGDIOBJ);
        let (lines, line_h) = wrap_text_by_font(hdc, text, content_w - pad_v * 2);
        if !old.is_null() {
            w::SelectObject(hdc, old);
        }
        w::ReleaseDC(dlg, hdc);
        let h = line_h as i32 * lines.len() as i32 + pad_v * 2;
        h.max(crate::gui::dpi_scale(26))
    }
}

/// 按控件真实字体把文字折成多行（CJK 逐字断行），返回 (行文本, 行高)。
/// hdc 必须已经 SelectObject 好目标字体，否则量到的是系统默认字体（这正是上一版被截断的原因）。
unsafe fn wrap_text_by_font(hdc: w::HDC, text: &str, max_w: i32) -> (Vec<String>, u32) {
    unsafe {
        let mut line_h: u32 = 0;
        let measure = |s: &str, h: &mut u32| -> i32 {
            if s.is_empty() {
                return 0;
            }
            let ws: Vec<u16> = s.encode_utf16().collect();
            let mut sz: w::SIZE = std::mem::zeroed();
            w::GetTextExtentPoint32W(hdc, ws.as_ptr(), ws.len() as i32, &mut sz);
            if sz.cy > *h as i32 {
                *h = sz.cy as u32;
            }
            sz.cx
        };
        measure("国Ag", &mut line_h);
        if line_h == 0 {
            line_h = crate::gui::dpi_scale(14) as u32;
        }
        let max_w = max_w.max(crate::gui::dpi_scale(60));

        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut cur_w = 0i32;
        for ch in text.chars() {
            if ch == '\n' {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0;
                continue;
            }
            let mut buf = [0u16; 4];
            let enc = ch.encode_utf16(&mut buf);
            let cw = measure(&String::from_utf16_lossy(enc), &mut line_h);
            if cur_w + cw > max_w && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0;
            }
            cur.push(ch);
            cur_w += cw;
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        (lines, line_h)
    }
}

fn build_modal_controls(hwnd: w::HWND) {
    unsafe {
        let st_ptr = w::GetWindowLongPtrW(hwnd, w::GWLP_USERDATA) as *mut ModalState;
        if st_ptr.is_null() { return; }
        let inst = w::GetModuleHandleW(std::ptr::null());
        let st = &mut *st_ptr;

        match &st.kind {
            DialogKind::Input => {
                let sc = |v: i32| crate::gui::dpi_scale(v);
                let dlg_w = w::client_rect(hwnd).w().max(sc(480));
                let content_w = (dlg_w - sc(44)).max(sc(200));
                // 短提示 + 真正的 STATIC + 显式字体 + 实测行高：三重保证不会被截断。
                // 上一次改用自绘是过度设计（WM_GETTEXT 读不到文字，排查困难），这里回到标准控件。
                let prompt = "重命名便签（保留 #标签）";
                st.prompt = prompt.to_string();
                let lbl_h = prompt_height(hwnd, prompt, content_w, sc(4));
                let lbl = w::CreateWindowExW(
                    0, w::w("STATIC").as_ptr(), w::w(prompt).as_ptr(),
                    w::WS_CHILD | w::WS_VISIBLE | w::SS_LEFT | w::SS_EDITCONTROL,
                    sc(22), sc(12), content_w, lbl_h, hwnd, 9 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                // 关键：STATIC 必须显式设置字体。不设字体时它用系统默认 GUI 字体，
                // 在高 DPI 或用户改过系统字号的环境下会明显偏大，写死的高度就装不下。
                w::send_msg(lbl, w::WM_SETFONT, C::font_ui() as usize, 1);
                let ed_top = sc(12) + lbl_h + sc(10);
                let ed = w::CreateWindowExW(
                    w::WS_EX_CLIENTEDGE, w::w("EDIT").as_ptr(), w::w(&st.text_result).as_ptr(),
                    w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_LEFT | w::ES_AUTOHSCROLL,
                    sc(22), ed_top, content_w, sc(32),
                    hwnd, 10 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(ed, w::WM_SETFONT, C::font_ui() as usize, 1);
                w::send_msg(ed, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (10 & 0xFFFF) | ((10 & 0xFFFF) << 16));
                // 必须在保存原过程之后再设置，否则重命名框无法输入任何字符
                let old = w::SetWindowLongPtrW(ed, w::GWL_WNDPROC, modal_edit_raw as *const () as isize);
                MODAL_OLD_PROC.with(|p| p.set(old));
                create_modal_buttons(hwnd, inst, &[("确定", 1), ("取消", 0)], (dlg_w - sc(236)).max(sc(120)), ed_top + sc(32) + sc(16));
                w::send_msg(ed, w::EM_SETSEL, 0, -1isize);
                w::SetFocus(ed);
            }
            DialogKind::History { snaps } => {
                create_modal_buttons(hwnd, inst, &[
                    ("恢复为新便签 (推荐)", 1),
                    ("覆盖当前便签", 2),
                    ("取消", 0),
                ], 20, 356);
                let lbl = w::w("历史快照时间（最近 20 版自动留档）：");
                w::CreateWindowExW(0, w::w("STATIC").as_ptr(), lbl.as_ptr(), w::WS_CHILD | w::WS_VISIBLE, 20, 12, 240, 22, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());
                let pl = w::w("正文预览（只读）：");
                w::CreateWindowExW(0, w::w("STATIC").as_ptr(), pl.as_ptr(), w::WS_CHILD | w::WS_VISIBLE, 268, 12, 340, 22, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());

                let lb = w::CreateWindowExW(w::WS_EX_CLIENTEDGE, w::w("LISTBOX").as_ptr(), std::ptr::null(), w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::LBS_NOTIFY | w::WS_VSCROLL, 20, 38, 232, 300, hwnd, 20 as *mut std::ffi::c_void, inst, std::ptr::null_mut());
                w::send_msg(lb, 0x0030, C::font_ui() as usize, 1);
                // 时间列表从窗口创建标题参数读取（保持与 HistoryDialogData 分离）-> 直接在列表里按索引显示时间字符串
                for (i, _) in snaps.iter().enumerate() {
                    let label = format!("第 {} 版快照", snaps.len() - i);
                    let ws = w::w(&label);
                    w::send_msg(lb, w::LB_ADDSTRING, 0, ws.as_ptr() as isize);
                }
                // 用精确时间标签重新填充（通过临时窗口属性太绕，直接在创建后由外部填充带时间的标签）
                w::send_msg(lb, w::LB_RESETCONTENT, 0, 0);
                // 外部调用方在 CreateWindowExW 返回后立即填充精确时间字符串并设首项选中
            }
            DialogKind::Remind { body } => {
                let sc = |v: i32| crate::gui::dpi_scale(v);
                let cur = crate::remind::primary(body);
                let has_reminder = cur.is_some();
                let dlg_w = w::client_rect(hwnd).w().max(sc(560));
                let content_w = (dlg_w - sc(44)).max(sc(240));
                let prompt = "提醒时间（可跟说明文字）。例：20分钟后 喝水 · 明天 09:00 交周报 · 每天 09:00 站会 · 2026-12-29 14:30";
                st.prompt = prompt.to_string();
                let lbl_h = prompt_height(hwnd, prompt, content_w, sc(4));
                let lbl = w::CreateWindowExW(
                    0, w::w("STATIC").as_ptr(), w::w(prompt).as_ptr(),
                    w::WS_CHILD | w::WS_VISIBLE | w::SS_LEFT | w::SS_EDITCONTROL,
                    sc(22), sc(12), content_w, lbl_h, hwnd, 9 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(lbl, w::WM_SETFONT, C::font_ui() as usize, 1);
                let ed_top = sc(12) + lbl_h + sc(10);
                let ed = w::CreateWindowExW(
                    w::WS_EX_CLIENTEDGE, w::w("EDIT").as_ptr(), w::w(&st.text_result).as_ptr(),
                    w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_LEFT | w::ES_AUTOHSCROLL,
                    sc(22), ed_top, content_w, sc(30),
                    hwnd, 10 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(ed, w::WM_SETFONT, C::font_ui() as usize, 1);
                w::send_msg(ed, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (10 & 0xFFFF) | ((10 & 0xFFFF) << 16));
                let old = w::SetWindowLongPtrW(ed, w::GWL_WNDPROC, modal_edit_raw as *const () as isize);
                MODAL_OLD_PROC.with(|p| p.set(old));
                // 状态/错误提示行：初始显示当前提醒或留空，校验失败时在这里给出原因
                let status = match &cur {
                    Some(m) => format!("当前提醒：{} · 正文里的 @提醒 行如下\n{}", m.display(), st.text_result),
                    None => "当前没有提醒".to_string(),
                };
                let stl = w::CreateWindowExW(
                    0, w::w("STATIC").as_ptr(), w::w(&status).as_ptr(),
                    w::WS_CHILD | w::WS_VISIBLE | w::SS_LEFT | w::SS_EDITCONTROL,
                    sc(22), ed_top + sc(44), content_w, sc(44), hwnd, 70 as *mut std::ffi::c_void, inst, std::ptr::null_mut(),
                );
                w::send_msg(stl, w::WM_SETFONT, C::font_small() as usize, 1);
                let by = ed_top + sc(96);
                let buttons: Vec<(&str, i32)> = if has_reminder {
                    vec![("确定", 1), ("清除提醒", 3), ("取消", 0)]
                } else {
                    vec![("确定", 1), ("取消", 0)]
                };
                let total: i32 = buttons.iter().map(|(l, _)| sc(if l.chars().count() > 8 { 162 } else { 92 })).sum::<i32>() + sc(8) * (buttons.len() as i32 - 1);
                create_modal_buttons(hwnd, inst, &buttons, (dlg_w - sc(22) - total).max(sc(12)), by);
                w::SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, sc(580), by + sc(34) + sc(46), w::SWP_NOMOVE | w::SWP_NOZORDER);
                w::send_msg(ed, w::EM_SETSEL, 0, -1isize);
                w::SetFocus(ed);
            }
            DialogKind::Settings => {
                let groups = [
                    (30, "关闭主窗口时：", vec!["最小化到系统托盘 (推荐)", "直接退出程序"], if app::with(|s| s.prefs.close_to_tray) { 0 } else { 1 }),
                    (70, "外观主题：", vec!["跟随系统主题", "浅色模式", "深色模式"], app::with(|s| s.prefs.dark_mode as usize).min(2)),
                    (110, "便签卡片密度：", vec!["舒适模式 (88px)", "紧凑模式 (68px)"], if app::with(|s| s.prefs.compact_list) { 1 } else { 0 }),
                    (150, "自动保存延迟：", vec!["0.8 秒", "1.5 秒 (默认)", "3.0 秒"], {
                        let ms = app::with(|s| s.prefs.autosave_ms);
                        if ms <= 900 { 0 } else if ms <= 2000 { 1 } else { 2 }
                    }),
                    (190, "标签面板默认状态：", vec!["展开显示", "折叠收起"], if app::with(|s| s.prefs.tags_collapsed) { 1 } else { 0 }),
                    (230, "编辑器自动换行：", vec!["自动换行（默认）", "不换行（横向滚动）"], if app::with(|s| s.prefs.wrap) { 0 } else { 1 }),
                    (270, "提醒音效：", vec!["系统提示音（默认）", "双音蜂鸣", "静音"], app::with(|s| s.prefs.remind_sound).min(2) as usize),
                ];
                for (y, label, items, cur) in groups {
                    let lw = w::w(label);
                    w::CreateWindowExW(0, w::w("STATIC").as_ptr(), lw.as_ptr(), w::WS_CHILD | w::WS_VISIBLE, 24, y + 4, 140, 22, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());
                    let cb = w::CreateWindowExW(0, w::w("COMBOBOX").as_ptr(), std::ptr::null(), w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::CBS_DROPDOWNLIST, 174, y, 280, 200, hwnd, (40 + y) as *mut std::ffi::c_void, inst, std::ptr::null_mut());
                    w::send_msg(cb, 0x0030, C::font_ui() as usize, 1);
                    for it in items {
                        let ws = w::w(it);
                        w::send_msg(cb, w::CB_ADDSTRING, 0, ws.as_ptr() as isize);
                    }
                    w::send_msg(cb, w::CB_SETCURSEL, cur, 0);
                }
                // 全局热键可自定义：两个 EDIT，填 "Ctrl+Alt+N" 这类写法；留空则不注册
                let hk_quick = app::with(|s| s.prefs.hotkey_quick.clone());
                let hk_show = app::with(|s| s.prefs.hotkey_show.clone());
                for (y, label, id, value) in [
                    (310, "速记热键：", 60, hk_quick),
                    (346, "唤醒热键：", 61, hk_show),
                ] {
                    let lw = w::w(label);
                    w::CreateWindowExW(0, w::w("STATIC").as_ptr(), lw.as_ptr(), w::WS_CHILD | w::WS_VISIBLE, 24, y + 4, 140, 22, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());
                    let val = w::w(&value);
                    let ed = w::CreateWindowExW(w::WS_EX_CLIENTEDGE, w::w("EDIT").as_ptr(), val.as_ptr(),
                        w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_LEFT | w::ES_AUTOHSCROLL,
                        174, y, 280, 24, hwnd, id as *mut std::ffi::c_void, inst, std::ptr::null_mut());
                    w::send_msg(ed, w::WM_SETFONT, C::font_ui() as usize, 1);
                }
                let hint = w::w("热键写法：Ctrl+Alt+N / Ctrl+Shift+F2；留空表示不注册该热键");
                w::CreateWindowExW(0, w::w("STATIC").as_ptr(), hint.as_ptr(), w::WS_CHILD | w::WS_VISIBLE, 24, 380, 440, 20, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());
                let cur_tip = {
                    let q = crate::controls::format_hotkey(
                        crate::controls::parse_hotkey(&app::with(|s| s.prefs.hotkey_quick.clone()))
                            .map(|(m, _)| m).unwrap_or(0),
                        crate::controls::parse_hotkey(&app::with(|s| s.prefs.hotkey_quick.clone()))
                            .map(|(_, k)| k).unwrap_or(0),
                    );
                    let s = crate::controls::parse_hotkey(&app::with(|s| s.prefs.hotkey_show.clone()));
                    let s = match s {
                        Some((m, k)) => crate::controls::format_hotkey(m, k),
                        None => "（未注册）".to_string(),
                    };
                    format!("当前解析结果：速记 {q} · 唤醒 {s}")
                };
                let tipw = w::w(&cur_tip);
                w::CreateWindowExW(0, w::w("STATIC").as_ptr(), tipw.as_ptr(), w::WS_CHILD | w::WS_VISIBLE, 24, 402, 460, 18, hwnd, std::ptr::null_mut(), inst, std::ptr::null_mut());
                create_modal_buttons(hwnd, inst, &[("保存设置", 1), ("取消", 0)], 196, 434);
            }
        }
    }
}

unsafe fn create_modal_buttons(hwnd: w::HWND, inst: w::HINSTANCE, btns: &[(&str, i32)], first_x: i32, y: i32) {
    unsafe {
        let sc = |v: i32| crate::gui::dpi_scale(v);
        let mut x = first_x;
        for (i, (label, action)) in btns.iter().enumerate() {
            let cid: i32 = 100 + i as i32;
            let l = w::w(label);
            // 按钮宽度按 DPI 缩放：中文长标签给宽档，短标签给窄档（原来写死 162/92，高 DPI 下偏小）
            let bw_px = sc(if label.chars().count() > 8 { 162 } else { 92 });
            let bh_px = sc(34);
            w::CreateWindowExW(0, w::w("BUTTON").as_ptr(), l.as_ptr(), w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::BS_OWNERDRAW, x, y, bw_px, bh_px, hwnd, cid as *mut std::ffi::c_void, inst, std::ptr::null_mut());
            let bw = w::GetDlgItem(hwnd, cid);
            if !bw.is_null() {
                w::SetWindowLongPtrW(bw, w::GWLP_USERDATA, *action as isize);
            }
            x += bw_px + sc(8);
        }
    }
}

unsafe fn set_combo_selection_from_state(st: &ModalState, hwnd: w::HWND) {
    if matches!(st.kind, DialogKind::Settings) {
        unsafe {
            let get_sel = |y: i32| -> usize {
                let cb = w::GetDlgItem(hwnd, 40 + y);
                w::send_msg(cb, w::CB_GETCURSEL, 0, 0).max(0) as usize
            };
            let close_tray = get_sel(30) == 0;
            let dark_mode = get_sel(70).min(2) as u8;
            let compact = get_sel(110) == 1;
            let autosave_ms = match get_sel(150) { 0 => 800, 1 => 1500, _ => 3000 };
            let tags_collapsed = get_sel(190) == 1;
            let wrap = get_sel(230) == 0;
            let remind_sound = get_sel(270).min(2) as u8;
            // 读取两个热键输入框
            let read_hk = |id: i32| -> String {
                let ed = w::GetDlgItem(hwnd, id);
                if ed.is_null() {
                    return String::new();
                }
                w::get_window_text(ed).trim().to_string()
            };
            let hk_quick = read_hk(60);
            let hk_show = read_hk(61);
            app::with(|s| {
                s.prefs.close_to_tray = close_tray;
                s.prefs.dark_mode = dark_mode;
                s.prefs.compact_list = compact;
                s.prefs.autosave_ms = autosave_ms;
                s.prefs.tags_collapsed = tags_collapsed;
                s.prefs.wrap = wrap;
                s.prefs.remind_sound = remind_sound;
                s.prefs.hotkey_quick = hk_quick.clone();
                s.prefs.hotkey_show = hk_show.clone();
                s.save_prefs();
            });
            // 热键变更立即生效：先反注册旧热键，再按新设置注册
            crate::controls::register_hotkeys(ui().hwnd);
            apply_theme_mode(ui().hwnd);
            apply_wrap_pref();
            ui().layout();
            ui().rebuild_list(true);
        }
    }
}

unsafe extern "system" fn modal_edit_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { modal_edit_raw_impl(hwnd, msg, wp, lp) }
}

thread_local! {
    /// 模态输入框 EDIT 的原窗口过程；丢掉它会让 EDIT 完全失去文本处理（无法打字/退格/粘贴）
    static MODAL_OLD_PROC: Cell<isize> = const { Cell::new(0) };
}

fn modal_edit_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
        if msg == w::WM_KEYDOWN {
            if wp as u32 == w::VK_RETURN {
                let parent = w::GetParent(hwnd);
                // 用 PostMessage 而不是直接 DestroyWindow，让 EDIT 先把输入法组字提交完
                w::PostMessageW(parent, w::WM_COMMAND, 100, 0);
                return 0;
            } else if wp as u32 == w::VK_ESCAPE {
                let parent = w::GetParent(hwnd);
                w::PostMessageW(parent, w::WM_COMMAND, 102, 0);
                return 0;
            }
        }
        let old = MODAL_OLD_PROC.with(|p| p.get());
        if old != 0 {
            w::CallWindowProcW(old, hwnd, msg, wp, lp)
        } else {
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

fn draw_dialog_button(di: &w::DRAWITEMSTRUCT) {
    unsafe {
        let hdc = di.hDC;
        let action = w::GetWindowLongPtrW(di.hwndItem, w::GWLP_USERDATA) as i32;
        let pressed = (di.itemState & w::ODS_SELECTED) != 0;
        if action == 1 {
            draw::round_rect(hdc, &di.rcItem, 6, if pressed { C::c_accent_dark() } else { C::rgb(26, 115, 232) }, C::rgb(26, 115, 232));
            let txt = w::get_window_text(di.hwndItem);
            draw::text_rect_font(hdc, C::font_ui(), &di.rcItem, &txt, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_white());
        } else {
            draw::round_rect(hdc, &di.rcItem, 6, if pressed { C::c_accent_bg() } else { C::c_card() }, C::c_border());
            let txt = w::get_window_text(di.hwndItem);
            draw::text_rect_font(hdc, C::font_ui(), &di.rcItem, &txt, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_text());
        }
    }
}

unsafe extern "system" fn modal_raw(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe { modal_raw_impl(hwnd, msg, wp, lp) }
}

fn modal_raw_impl(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    unsafe {
    unsafe {
        match msg {
            w::WM_NCCREATE => {
                let cs = lp as *const w::CREATESTRUCTW;
                if !cs.is_null() {
                    w::SetWindowLongPtrW(hwnd, w::GWLP_USERDATA, (*cs).lpCreateParams as isize);
                }
                return w::DefWindowProcW(hwnd, msg, wp, lp);
            }
            w::WM_CREATE => {
                build_modal_controls(hwnd);
                return 0;
            }
            w::WM_PAINT => {
                let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
                let hdc = w::BeginPaint(hwnd, &mut ps);
                draw::fill_color(hdc, &w::client_rect(hwnd), C::c_bg());
                w::EndPaint(hwnd, &ps);
                return 0;
            }
            w::WM_ERASEBKGND => return 1,
            w::WM_DRAWITEM => {
                let di: *const w::DRAWITEMSTRUCT = lp as _;
                if !di.is_null() {
                    draw_dialog_button(&*di);
                }
                return 1;
            }
            w::WM_PRINTCLIENT => {
                let hdc = wp as w::HDC;
                unsafe {
                    if (wp & (w::PRF_CLIENT as usize)) != 0 {
                        let rc = w::client_rect(hwnd);
                        paint_main_into(hdc, hwnd, rc);
                    }
                }
                return 0;
            }
            w::WM_CTLCOLOREDIT | w::WM_CTLCOLORLISTBOX | w::WM_CTLCOLORSTATIC => {
                let hdc = wp as w::HDC;
                w::SetTextColor(hdc, C::c_text());
                if msg == w::WM_CTLCOLORSTATIC {
                    w::SetBkMode(hdc, w::TRANSPARENT);
                    w::SetBkColor(hdc, C::c_bg());
                    return C::brush_bg() as isize;
                }
                w::SetBkColor(hdc, C::c_input_bg());
                return C::brush_input() as isize;
            }
            w::WM_COMMAND => {
                let id = (wp & 0xFFFF) as usize;
                let notify = ((wp >> 16) & 0xFFFF) as usize;
                let st_ptr = w::GetWindowLongPtrW(hwnd, w::GWLP_USERDATA) as *mut ModalState;
                if st_ptr.is_null() {
                    return 0;
                }
                let st = &mut *st_ptr;
                // 历史对话框：列表选择变化时刷新右侧预览框
                if id == 20 && notify == 1 {
                    let lb = w::GetDlgItem(hwnd, 20);
                    let sel = w::send_msg(lb, w::LB_GETCURSEL, 0, 0);
                    if sel >= 0 {
                        st.selected_idx = sel as usize;
                        if let DialogKind::History { snaps } = &st.kind {
                            if let Some(content) = snaps.get(st.selected_idx) {
                                let preview = w::GetDlgItem(hwnd, 21);
                                if !preview.is_null() {
                                    w::set_window_text(preview, &crate::util::to_crlf(content));
                                    w::send_msg(preview, w::EM_SETSEL, 0, 0);
                                }
                            }
                        }
                    }
                    return 0;
                }
                // 按钮点击（notify == 0 且 id 在 100..105）或默认 IDOK=1 / IDCANCEL=2
                let action = if notify == 0 && id >= 100 && id < 106 {
                    let btn_hwnd = w::GetDlgItem(hwnd, id as i32);
                    if btn_hwnd.is_null() { -1 } else { w::GetWindowLongPtrW(btn_hwnd, w::GWLP_USERDATA) as i32 }
                } else if id == w::IDOK as usize && notify == 0 {
                    1
                } else if id == w::IDCANCEL as usize && notify == 0 {
                    0
                } else {
                    -1
                };
                if action >= 0 {
                    if matches!(st.kind, DialogKind::Input) {
                        let ed = w::GetDlgItem(hwnd, 10);
                        st.text_result = w::get_window_text(ed);
                    }
                    if matches!(st.kind, DialogKind::Remind { .. }) && action == 1 {
                        let ed = w::GetDlgItem(hwnd, 10);
                        let typed = w::get_window_text(ed);
                        match crate::remind::parse_user_input(&typed, crate::util::now_ms()) {
                            Ok(meta) => {
                                st.text_result = crate::remind::input_prefill(&meta);
                            }
                            Err(msg) => {
                                // 写法不认识：不关闭对话框，在原位显示原因，让用户改完再确定
                                let first = msg.lines().next().unwrap_or("").to_string();
                                let stl = w::GetDlgItem(hwnd, 70);
                                if !stl.is_null() {
                                    w::set_window_text(stl, &first);
                                    w::InvalidateRect(stl, std::ptr::null(), 1);
                                }
                                w::SetFocus(ed);
                                w::send_msg(ed, w::EM_SETSEL, 0, -1isize);
                                return 0;
                            }
                        }
                    }
                    if action != 0 && matches!(st.kind, DialogKind::Settings) {
                        set_combo_selection_from_state(st, hwnd);
                    }
                    st.action = action;
                    w::DestroyWindow(hwnd);
                    return 0;
                }
                return 0;
            }
            w::WM_KEYDOWN => {
                if wp == w::VK_ESCAPE as usize {
                    if let Some(st_ptr) = nonnull_state_ptr(hwnd) {
                        (*st_ptr).action = 0;
                    }
                    w::DestroyWindow(hwnd);
                    return 0;
                }
            }
            w::WM_CLOSE => {
                if let Some(st_ptr) = nonnull_state_ptr(hwnd) {
                    (*st_ptr).action = 0;
                }
                w::DestroyWindow(hwnd);
                return 0;
            }
            _ => {}
        }
        w::DefWindowProcW(hwnd, msg, wp, lp)
    }

    }
}

unsafe fn nonnull_state_ptr(hwnd: w::HWND) -> Option<*mut ModalState> {
    unsafe {
        let p = w::GetWindowLongPtrW(hwnd, w::GWLP_USERDATA) as *mut ModalState;
        if p.is_null() { None } else { Some(p) }
    }
}

fn run_modal_loop(parent: w::HWND, dlg: w::HWND) {
    unsafe {
        if !parent.is_null() {
            w::EnableWindow(parent, 0);
        }
        w::ShowWindow(dlg, w::SW_SHOW);
        w::UpdateWindow(dlg);
        let mut msg: w::MSG = std::mem::zeroed();
        while w::IsWindow(dlg) != 0 {
            let r = w::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                if r == 0 {
                    w::PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if w::IsDialogMessageW(dlg, &mut msg) == 0 {
                w::TranslateMessage(&msg);
                w::DispatchMessageW(&msg);
            }
        }
        if !parent.is_null() {
            w::EnableWindow(parent, 1);
            w::SetForegroundWindow(parent);
        }
    }
}

fn center_dialog_on_parent(parent: w::HWND, dlg: w::HWND, w_px: i32, h_px: i32) {
    unsafe {
        let mut pr: w::RECT = std::mem::zeroed();
        if !parent.is_null() && w::IsWindowVisible(parent) != 0 {
            w::GetWindowRect(parent, &mut pr);
        } else {
            pr = w::RECT { left: 100, top: 80, right: 1100, bottom: 760 };
        }
        let cx = pr.left + ((pr.right - pr.left) - w_px) / 2;
        let cy = pr.top + ((pr.bottom - pr.top) - h_px) / 3;
        w::SetWindowPos(dlg, std::ptr::null_mut(), cx.max(0), cy.max(0), w_px, h_px, w::SWP_NOZORDER);
    }
}

pub fn input_box(parent: w::HWND, title: &str, prompt: &str, initial: &str) -> Option<String> {
    let mut st = ModalState { kind: DialogKind::Input, action: 0, text_result: initial.to_string(), selected_idx: 0, prompt: String::new() };
    unsafe {
        let inst = w::GetModuleHandleW(std::ptr::null());
        let t = w::w(title);
        let sc = |v: i32| crate::gui::dpi_scale(v);
        let dlg_w = sc(520);
        let dlg_h = sc(236);
        let hwnd = w::CreateWindowExW(0, w::w(CLS_DIALOG).as_ptr(), t.as_ptr(), w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU, 0, 0, dlg_w, dlg_h, parent, w::NULL_MENU, inst, &mut st as *mut ModalState as *mut std::ffi::c_void);
        if hwnd.is_null() { return None; }
        center_dialog_on_parent(parent, hwnd, dlg_w, dlg_h);
        crate::wndproc::set_titlebar_dark_pub(hwnd, C::is_dark());
        // 在显示前填充提示文案（覆写 WM_CREATE 默认提示标签）
        fill_static_label(hwnd, 1, prompt);
        let ed = w::GetDlgItem(hwnd, 10);
        if !ed.is_null() { w::SetFocus(ed); }
        run_modal_loop(parent, hwnd);
        if st.action == 1 && !st.text_result.trim().is_empty() { Some(st.text_result) } else { None }
    }
}

/// 把提示文案写入提示条（控件 id=9）：显式设字体 + 按实测高度重排，并按差值下移输入框与按钮。
/// 这样换更长的文案、或系统默认字体更大，都不会出现文字被截断。
fn fill_static_label(dlg: w::HWND, _nth: usize, text: &str) {
    unsafe {
        let sc = |v: i32| crate::gui::dpi_scale(v);
        let lbl = w::GetDlgItem(dlg, 9);
        if lbl.is_null() {
            return;
        }
        w::set_window_text(lbl, text);
        w::send_msg(lbl, w::WM_SETFONT, C::font_ui() as usize, 1);
        let mut lr: w::RECT = std::mem::zeroed();
        w::GetWindowRect(lbl, &mut lr);
        let content_w = lr.right - lr.left;
        let new_h = prompt_height(dlg, text, content_w, sc(4));
        let old_h = lr.bottom - lr.top;
        w::SetWindowPos(lbl, std::ptr::null_mut(), 0, 0, content_w, new_h,
                        w::SWP_NOMOVE | w::SWP_NOZORDER);
        let st_ptr = w::GetWindowLongPtrW(dlg, w::GWLP_USERDATA) as *mut ModalState;
        if !st_ptr.is_null() {
            (*st_ptr).prompt = text.to_string();
        }
        let delta = new_h - old_h;
        if delta != 0 {
            let ed = w::GetDlgItem(dlg, 10);
            if !ed.is_null() {
                let mut er: w::RECT = std::mem::zeroed();
                w::GetWindowRect(ed, &mut er);
                w::MapWindowPoints(std::ptr::null_mut(), dlg, &mut er as *mut w::RECT as *mut w::POINT, 2);
                w::SetWindowPos(ed, std::ptr::null_mut(), er.left, er.top + delta, 0, 0,
                                w::SWP_NOSIZE | w::SWP_NOZORDER);
            }
            for id in [100i32, 101i32] {
                let b = w::GetDlgItem(dlg, id);
                if b.is_null() {
                    continue;
                }
                let mut br: w::RECT = std::mem::zeroed();
                w::GetWindowRect(b, &mut br);
                w::MapWindowPoints(std::ptr::null_mut(), dlg, &mut br as *mut w::RECT as *mut w::POINT, 2);
                w::SetWindowPos(b, std::ptr::null_mut(), br.left, br.top + delta, 0, 0,
                                w::SWP_NOSIZE | w::SWP_NOZORDER);
            }
            let mut cr: w::RECT = std::mem::zeroed();
            w::GetClientRect(dlg, &mut cr);
            w::SetWindowPos(dlg, std::ptr::null_mut(), 0, 0, cr.right - cr.left, (cr.bottom - cr.top) + delta,
                            w::SWP_NOMOVE | w::SWP_NOZORDER);
        }
        w::InvalidateRect(lbl, std::ptr::null(), 0);
    }
}

/// 历史版本预览恢复对话框：左侧时间列表，右侧实时预览，三个明确操作按钮。
/// 返回 (动作码, 选中索引)：动作码 1=恢复为新便签, 2=覆盖当前便签, 0=取消
fn history_dialog(parent: w::HWND, title: &str, times: &[&str], snaps: &[String]) -> (i32, usize) {
    let mut st = ModalState { kind: DialogKind::History { snaps: snaps.to_vec() }, action: 0, text_result: String::new(), selected_idx: 0, prompt: String::new() };
    unsafe {
        let inst = w::GetModuleHandleW(std::ptr::null());
        let t = w::w(title);
        let hwnd = w::CreateWindowExW(0, w::w(CLS_DIALOG).as_ptr(), t.as_ptr(), w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU, 0, 0, 650, 446, parent, w::NULL_MENU, inst, &mut st as *mut ModalState as *mut std::ffi::c_void);
        if hwnd.is_null() { return (0, 0); }

        // 历史时间列表精确填充 + 右侧预览 EDIT
        let lb = w::GetDlgItem(hwnd, 20);
        w::send_msg(lb, w::LB_RESETCONTENT, 0, 0);
        for tstr in times.iter() {
            let ws = w::w(tstr);
            w::send_msg(lb, w::LB_ADDSTRING, 0, ws.as_ptr() as isize);
        }
        w::send_msg(lb, w::LB_SETCURSEL, 0, 0);

        let pl = w::CreateWindowExW(w::WS_EX_CLIENTEDGE, w::w("EDIT").as_ptr(), std::ptr::null(), w::WS_CHILD | w::WS_VISIBLE | w::WS_VSCROLL | w::ES_MULTILINE | w::ES_READONLY, 268, 38, 360, 300, hwnd, 21 as *mut std::ffi::c_void, inst, std::ptr::null_mut());
        w::send_msg(pl, 0x0030, C::font_ui() as usize, 1);
        if let Some(first) = snaps.first() {
            w::set_window_text(pl, &crate::util::to_crlf(first));
        }
        center_dialog_on_parent(parent, hwnd, 650, 446);
        crate::wndproc::set_titlebar_dark_pub(hwnd, C::is_dark());
        run_modal_loop(parent, hwnd);
        (st.action, st.selected_idx)
    }
}

/// 提醒设置对话框：回填当前提醒（或示例提示），确定返回 Some(输入文本)，清除返回 Some("")，取消返回 None。
/// 返回值约定：Ok(Some(meta)) 设置，Ok(None) 清除，Err(()) 取消。
fn reminder_dialog(parent: w::HWND, title: &str, body: &str) -> Result<Option<crate::remind::Meta>, ()> {
    let cur = crate::remind::primary(body);
    let initial = match &cur {
        Some(m) => crate::remind::input_prefill(m),
        None => String::new(),
    };
    let mut st = ModalState {
        kind: DialogKind::Remind { body: body.to_string() },
        action: 0,
        text_result: initial,
        selected_idx: 0,
        prompt: String::new(),
    };
    unsafe {
        let inst = w::GetModuleHandleW(std::ptr::null());
        let t = w::w(title);
        let sc = |v: i32| crate::gui::dpi_scale(v);
        let dlg_w = sc(580);
        let dlg_h = sc(280);
        let hwnd = w::CreateWindowExW(0, w::w(CLS_DIALOG).as_ptr(), t.as_ptr(), w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU, 0, 0, dlg_w, dlg_h, parent, w::NULL_MENU, inst, &mut st as *mut ModalState as *mut std::ffi::c_void);
        if hwnd.is_null() {
            return Err(());
        }
        center_dialog_on_parent(parent, hwnd, dlg_w, dlg_h);
        crate::wndproc::set_titlebar_dark_pub(hwnd, C::is_dark());
        run_modal_loop(parent, hwnd);
    }
    match st.action {
        1 => match crate::remind::parse_user_input(&st.text_result, crate::util::now_ms()) {
            Ok(m) => Ok(Some(m)),
            Err(_) => Err(()),
        },
        3 => Ok(None),
        _ => Err(()),
    }
}

fn reminder_flow(hwnd: w::HWND) {
    let Some(file) = selected_file_or_open() else {
        ui().set_status("请先选择一条便签");
        return;
    };
    let (deleted, title) = app::peek(|st| match st.note_by_file(&file) {
        Some(n) => (n.deleted, n.title.clone()),
        None => (true, String::new()),
    });
    if deleted {
        ui().set_status("回收站里的便签不能设置提醒，请先恢复");
        return;
    }
    // 以编辑器内存里的最新正文为准（未保存的 @提醒 行也算数）
    if !fallible_commit_current() {
        ui().set_status("保存失败：已取消设置提醒，未保存内容仍在编辑器里");
        return;
    }
    let body = app::peek(|st| {
        if st.open_file.as_deref() == Some(file.as_str()) {
            st.body.clone()
        } else {
            st.note_by_file(&file).map(crate::io::read_body).unwrap_or_default()
        }
    });
    let dlg_title = format!("设置提醒 - {title}");
    match reminder_dialog(hwnd, &dlg_title, &body) {
        Ok(Some(meta)) => {
            let r = app::with(|st| st.set_reminder_for_file(&file, Some(&meta)));
            refresh_after_reminder_body_change();
            match r {
                Ok(()) => ui().set_status(&format!("已设置提醒：{}（{}）", meta.display(), meta.text)),
                Err(e) => ui().set_status(&format!("设置提醒失败：{e}")),
            }
        }
        Ok(None) => {
            let r = app::with(|st| st.set_reminder_for_file(&file, None));
            refresh_after_reminder_body_change();
            match r {
                Ok(()) => ui().set_status("已清除该便签的提醒（修改前已留档历史）"),
                Err(e) => ui().set_status(&format!("清除提醒失败：{e}")),
            }
        }
        Err(()) => {}
    }
}

fn open_settings_dialog(parent: w::HWND) {
    let mut st = ModalState { kind: DialogKind::Settings, action: 0, text_result: String::new(), selected_idx: 0, prompt: String::new() };
    unsafe {
        let inst = w::GetModuleHandleW(std::ptr::null());
        let t = w::w("偏好设置");
        let hwnd = w::CreateWindowExW(0, w::w(CLS_DIALOG).as_ptr(), t.as_ptr(), w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU, 0, 0, 540, 566, parent, w::NULL_MENU, inst, &mut st as *mut ModalState as *mut std::ffi::c_void);
        if hwnd.is_null() { return; }
        center_dialog_on_parent(parent, hwnd, 540, 566);
        crate::wndproc::set_titlebar_dark_pub(hwnd, C::is_dark());
        run_modal_loop(parent, hwnd);
        if st.action == 1 {
            ui().set_status("偏好设置已保存并生效");
        }
    }
}

fn toggle_task_in_editor(line_idx: usize, was_checked: bool) {
    // 用 EM_REPLACESEL 只替换 `[ ]`/`[x]` 这三个字符，保住滚动位置、光标与撤销栈
    let edit = ui().edit;
    if edit.is_null() || unsafe { w::IsWindow(edit) } == 0 {
        return;
    }
    unsafe {
        let line_start = w::send_msg(edit, w::EM_LINEINDEX, line_idx, 0);
        if line_start < 0 {
            return;
        }
        let line_start = line_start as usize;
        let line_len = w::send_msg(edit, w::EM_LINELENGTH, line_start, 0);
        if line_len <= 0 {
            return;
        }
        let mut buf = vec![0u16; (line_len as usize) + 2];
        // EM_GETLINE: wParam=行号, lParam=缓冲区（首 2 字节需预置容量）
        let cap = (line_len as u16).saturating_add(1);
        buf[0] = cap;
        let got = w::send_msg(edit, w::EM_GETLINE, line_idx, buf.as_mut_ptr() as isize);
        let got = if got <= 0 { 0 } else { got as usize };
        let line: String = String::from_utf16_lossy(&buf[..got.min(buf.len())]);
        let rep = if was_checked { "[ ]" } else { "[x]" };
        let mut pos: Option<usize> = None;
        for pat in ["[ ]", "[x]", "[X]"] {
            if let Some(p) = line.find(pat) {
                pos = Some(p);
                break;
            }
        }
        let Some(p) = pos else { return };
        let char_off = line[..p].chars().count() as isize;
        let clear_from = line_start as isize + char_off;
        let clear_to = clear_from + 3;
        w::send_msg(edit, w::EM_SETSEL, clear_from as usize, clear_to);
        let wrep = w::w(rep);
        w::send_msg(edit, w::EM_REPLACESEL, 1, wrep.as_ptr() as isize);
        w::send_msg(edit, w::EM_SETMODIFY, 1, 0);
        // 把光标放回替换后的位置，避免跳走
        let caret = clear_from + 3;
        w::send_msg(edit, w::EM_SETSEL, caret as usize, caret);
        w::send_msg(edit, w::EM_SCROLLCARET, 0, 0);
    }
    read_editor_to_state();
    app::with(|st| st.body_dirty = true);
    fallible_commit_current();
    ui().sync_title();
    ui().rebuild_list(true);
    unsafe { w::InvalidateRect(ui().preview, std::ptr::null(), 0); }
}

pub fn show_main(hwnd: w::HWND) {
    unsafe {
        if w::IsIconic(hwnd) != 0 {
            w::ShowWindow(hwnd, w::SW_RESTORE);
        }
        w::ShowWindow(hwnd, w::SW_SHOW);
        crate::outline::restore_with_main();
        w::SetForegroundWindow(hwnd);
        w::SetFocus(ui().edit);
    }
}

pub fn quit_app(hwnd: w::HWND) {
    IS_QUITTING.store(true, Ordering::SeqCst);
    fallible_commit_current();
    unsafe { w::DestroyWindow(hwnd); }
}

pub fn tray_new_note(hwnd: w::HWND, kind: &str) {
    show_main(hwnd);
    new_note(hwnd, kind);
}

pub fn message_loop(_ui: &MainUi) -> Result<(), String> {
    unsafe {
        w::SetTimer(ui().hwnd, C::TIMER_EXTERNAL_POLL, 1500, 0);
        w::SetTimer(ui().hwnd, C::TIMER_REMIND, C::REMIND_TICK_MS, 0);
        remind_tick();
        let mut msg: w::MSG = std::mem::zeroed();
        while w::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == w::WM_KEYDOWN && pretranslate_main_shortcut(&msg) {
                continue;
            }
            w::TranslateMessage(&msg);
            w::DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn pretranslate_main_shortcut(msg: &w::MSG) -> bool {
    unsafe {
        let root = w::GetAncestor(msg.hwnd, w::GA_ROOT);
        if root != ui().hwnd {
            return false;
        }
        let ctrl = (w::GetKeyState(w::VK_CONTROL as i32) & 0x8000u16 as i16) != 0;
        let shift = (w::GetKeyState(w::VK_SHIFT as i32) & 0x8000u16 as i16) != 0;
        let main_h = ui().hwnd;
        match msg.wParam as u32 {
            0x53 if ctrl => { fallible_commit_current(); true }
            0x4E if ctrl => { new_note(main_h, "md"); true }
            0x46 if ctrl && shift => {
                // Ctrl+Shift+F：跨笔记搜索（聚焦左侧搜索框）
                w::SetFocus(ui().search);
                w::send_msg(ui().search, w::EM_SETSEL, 0, -1isize);
                true
            }
            0x46 if ctrl => {
                // Ctrl+F：文内查找（在编辑器内定位词组）
                open_find_bar(main_h);
                true
            }
            0x45 if ctrl && shift => {
                let cur = app::with(|st| st.preview_mode);
                set_preview_mode(main_h, if cur == 2 { 0 } else { 2 });
                true
            }
            0x45 if ctrl => { cycle_preview(main_h); true }
            0x54 if ctrl && shift => { toggle_window_topmost(); true }
            0x50 if ctrl && shift => { sticker_flow(main_h); true }
            0x4F if ctrl && shift => { crate::outline::toggle(main_h); true }
            w::VK_F2 if !ctrl => { rename_flow(main_h); true }
            w::VK_F1 => { show_shortcuts_help(main_h); true }
            w::VK_ESCAPE if find_bar_visible() => {
                // 查找条开着时 Esc 先收起查找条，不要顺手清掉用户的搜索/标签筛选
                find_set_open(ui().hwnd, false);
                true
            }
            w::VK_ESCAPE => {
                let (has_tag, has_filter, mode, trash) = app::with(|st| (!st.selected_tags.is_empty(), !st.filter.trim().is_empty(), st.preview_mode, st.trash_view));
                if trash {
                    toggle_trash_view();
                    true
                } else if has_tag {
                    app::with(|st| st.clear_all_tags_filter());
                    ui().rebuild_list(true);
                    ui().rebuild_tags();
                    ui().redraw_all();
                    ui().set_status("已清除标签筛选");
                    true
                } else if has_filter {
                    clear_filter_keep_box(Some(String::new()));
                    app::with(|st| st.filter.clear());
                    ui().rebuild_list(true);
                    ui().redraw_all();
                    ensure_open_valid_note();
                    ui().set_status("已清除搜索关键词");
                    true
                } else if mode != 0 {
                    set_preview_mode(main_h, 0);
                    true
                } else {
                    // 没有可取消的状态时不吞 Esc，让编辑器/输入法（如中文候选词取消）正常收到
                    false
                }
            }
            _ => false,
        }
    }
}


