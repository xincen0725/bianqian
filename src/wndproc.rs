// 窗口过程与消息分发：主窗口（自绘工具栏+列表）、面板、输入框
use crate::gui::{MainUi, ui, TOOLBAR_H};
use crate::app;
use crate::controls as C;
use crate::draw;
use crate::mdview;
use crate::winapi_glue as w;
use std::sync::atomic::{AtomicU32, AtomicI32, Ordering};

// 类名
const CLS_MAIN: &str = "BIANQIAN_MAIN";
const CLS_PANEL: &str = "BIANQIAN_PANEL";
const CLS_INPUTBOX: &str = "BIANQIAN_INPUTBOX";

// 悬停/选择态（UI 线程）
static TOOLBAR_HOVER: AtomicI32 = AtomicI32::new(-1);
static TOOLBAR_PRESSED: AtomicI32 = AtomicI32::new(-1);
static LIST_HOVER: AtomicI32 = AtomicI32::new(-1);
static NOTIFY_GATE: AtomicU32 = AtomicU32::new(0);

pub fn register_classes(hinst: w::HINSTANCE) {
    unsafe {
        let cursor = w::LoadCursorW(std::ptr::null_mut(), w::IDC_ARROW as *const u16);
        let _icon = w::LoadIconW(std::ptr::null_mut(), w::IDI_APPLICATION as *const u16);
        let sysbg = (w::COLOR_WINDOW as isize + 1) as w::HBRUSH;

        // 类名按进程生命周期泄露，避免悬垂
        let c_main: &'static [u16] = Box::leak(w::w(CLS_MAIN).into_boxed_slice());
        let c_panel: &'static [u16] = Box::leak(w::w(CLS_PANEL).into_boxed_slice());
        let c_input: &'static [u16] = Box::leak(w::w(CLS_INPUTBOX).into_boxed_slice());

        let mut cls: w::WNDCLASSW = std::mem::zeroed();
        cls.style = 0;
        cls.lpfnWndProc = Some(main_raw);
        cls.hInstance = hinst;
        cls.hCursor = cursor;
        cls.hbrBackground = sysbg;
        cls.lpszClassName = c_main.as_ptr();
        w::RegisterClassW(&cls);

        cls.lpfnWndProc = Some(panel_raw);
        cls.hbrBackground = std::ptr::null_mut();
        cls.lpszClassName = c_panel.as_ptr();
        w::RegisterClassW(&cls);

        cls.lpfnWndProc = Some(inputbox_raw);
        cls.hbrBackground = std::ptr::null_mut();
        cls.lpszClassName = c_input.as_ptr();
        w::RegisterClassW(&cls);
    }
}

unsafe extern "system" fn main_raw(
    hwnd: w::HWND,
    msg: u32,
    wp: w::WPARAM,
    lp: w::LPARAM,
) -> w::LRESULT {
    main_wndproc(hwnd, msg, wp, lp)
}

pub unsafe fn main_wndproc(hwnd: w::HWND, msg: u32, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    match msg {
        w::WM_COMMAND => return on_command(hwnd, wp, lp),
        w::WM_SIZE => {
            ui().layout();
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        w::WM_ERASEBKGND => 1,
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            paint_main(hwnd, hdc);
            w::EndPaint(hwnd, &ps);
            0
        }
        w::WM_DRAWITEM => {
            draw_list_item(lp);
            1
        }
        w::WM_MEASUREITEM => {
            let mi: *mut w::MEASUREITEMSTRUCT = lp as _;
            unsafe {
                (*mi).itemHeight = draw::note_item_height() as u32;
            }
            1
        }
        w::WM_MOUSEMOVE => {
            let x = ((lp as u32) & 0xFFFF) as i16 as i32;
            let y = ((lp as u32) >> 16) as i16 as i32;
            // 工具栏悬停
            let rc = w::client_rect(hwnd);
            if y < TOOLBAR_H {
                let edges = toolbar_edges_static();
                let hit = draw::toolbar_hit_index(&edges, x, y, &toolbar_rc_of(&rc));
                if hit != TOOLBAR_HOVER.load(Ordering::Relaxed) {
                    TOOLBAR_HOVER.store(hit, Ordering::Relaxed);
                    w::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                // 跟踪离场
                let mut tme: w::TRACKMOUSEEVENT = std::mem::zeroed();
                tme.cbSize = std::mem::size_of::<w::TRACKMOUSEEVENT>() as u32;
                tme.dwFlags = w::TME_LEAVE;
                tme.hwndTrack = hwnd;
                w::TrackMouseEvent(&tme);
            } else {
                if TOOLBAR_HOVER.load(Ordering::Relaxed) != -1 {
                    TOOLBAR_HOVER.store(-1, Ordering::Relaxed);
                    w::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        w::WM_MOUSELEAVE => {
            TOOLBAR_HOVER.store(-1, Ordering::Relaxed);
            LIST_HOVER.store(-1, Ordering::Relaxed);
            w::InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        w::WM_LBUTTONDOWN => {
            let x = ((lp as u32) & 0xFFFF) as i16 as i32;
            let y = ((lp as u32) >> 16) as i16 as i32;
            let rc = w::client_rect(hwnd);
            if y < TOOLBAR_H {
                let edges = toolbar_edges_static();
                let hit = draw::toolbar_hit_index(&edges, x, y, &toolbar_rc_of(&rc));
                TOOLBAR_PRESSED.store(hit, Ordering::Relaxed);
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        w::WM_LBUTTONUP => {
            let x = ((lp as u32) & 0xFFFF) as i16 as i32;
            let y = ((lp as u32) >> 16) as i16 as i32;
            let rc = w::client_rect(hwnd);
            if y < TOOLBAR_H {
                let edges = toolbar_edges_static();
                let hit = draw::toolbar_hit_index(&edges, x, y, &toolbar_rc_of(&rc));
                TOOLBAR_PRESSED.store(-1, Ordering::Relaxed);
                w::InvalidateRect(hwnd, std::ptr::null(), 0);
                if hit >= 0 {
                    toolbar_click(hwnd, hit);
                    return 0;
                }
            }
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        w::WM_CTLCOLOREDIT | w::WM_CTLCOLORLISTBOX => {
            let hdc = lp as w::HDC;
            w::SetTextColor(hdc, C::C_TEXT);
            w::SetBkColor(hdc, 0x00FFFFFF);
            draw::brush_of(0x00FFFFFF) as isize
        }
        w::WM_CTLCOLORSTATIC => {
            let hdc = lp as w::HDC;
            w::SetTextColor(hdc, C::C_DIM);
            w::SetBkColor(hdc, 0x00F0F0EC);
            draw::brush_of(0x00F0F0EC) as isize
        }
        w::WM_TIMER => {
            if wp == C::TIMER_AUTOSAVE {
                autosave_tick(hwnd);
            }
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        w::WM_HOTKEY => {
            if (wp as i32) == C::HK_NEW_NOTE {
                new_note(hwnd, "md");
                show_main(hwnd);
                unsafe { w::SetFocus(ui().edit); }
                return 0;
            }
            w::DefWindowProcW(hwnd, msg, wp, lp)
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
            w::DefWindowProcW(hwnd, msg, wp, lp)
        }
        w::WM_GETMINMAXINFO => {
            // 最小尺寸
            let mi: *mut w::MINMAXINFO = lp as _;
            unsafe {
                (*mi).ptMinTrackSize.x = 640;
                (*mi).ptMinTrackSize.y = 420;
            }
            0
        }
        w::WM_CLOSE => {
            let tray_on = app::with(|st| st.tray_on);
            if tray_on {
                w::ShowWindow(hwnd, w::SW_HIDE);
                0
            } else {
                w::DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        w::WM_DESTROY => {
            // 保存窗口位置
            let mut wr: w::RECT = std::mem::zeroed();
            w::GetWindowRect(hwnd, &mut wr);
            app::with(|st| {
                st.prefs.win_x = wr.left;
                st.prefs.win_y = wr.top;
                st.prefs.win_w = wr.right - wr.left;
                st.prefs.win_h = wr.bottom - wr.top;
                st.save_prefs();
            });
            w::PostQuitMessage(0);
            0
        }
        _ => w::DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn paint_main(hwnd: w::HWND, hdc: w::HDC) {
    let rc = w::client_rect(hwnd);
    // 背景
    draw::fill(hdc, &rc, C::brush_bg());
    // 工具栏
    let tbrc = toolbar_rc_of(&rc);
    draw::draw_toolbar(
        hdc,
        &tbrc,
        TOOLBAR_HOVER.load(Ordering::Relaxed),
        TOOLBAR_PRESSED.load(Ordering::Relaxed),
    );
    // 状态条分隔线
}

fn toolbar_rc_of(rc: &w::RECT) -> w::RECT {
    w::RECT {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: TOOLBAR_H,
    }
}

fn toolbar_edges_static() -> Vec<i32> {
    // 与 draw_toolbar 的按钮宽度公式保持一致（文本宽 + 22 且 ≥56，再加 6 间距）
    // 保守取固定最大近似值用于命中；真实绘制宽度在 draw_toolbar 内计算。
    // 由于测量需要 HDC，这里按固定字符宽度估算：中文约 18px/字。
    let labels = draw::toolbar_labels();
    let mut x = 10i32;
    let mut edges = Vec::new();
    for (i, (label, _)) in labels.iter().enumerate() {
        if i == 2 || i == 7 {
            // 分隔线占位计 1px 间隔（绘制时 x-2 处画线）
            x += 1;
        }
        let est = label.chars().count() as i32 * 15 + 22;
        let bw = est.max(56);
        x += bw + 6;
        edges.push(x);
    }
    edges
}

fn toolbar_click(hwnd: w::HWND, idx: i32) {
    let kind = match idx {
        0 => "md",
        1 => "txt",
        2 => "__delete",
        3 => "__pin",
        4 => "__color",
        5 => "__preview",
        6 => "__rename",
        7 => "__export",
        8 => "__import",
        _ => return,
    };
    match kind {
        "md" | "txt" => new_note(hwnd, kind),
        "__delete" => delete_open(hwnd),
        "__pin" => {
            app::with(|st| st.toggle_pin());
            ui().rebuild_list(false);
        }
        "__color" => color_menu(hwnd),
        "__preview" => toggle_preview(hwnd),
        "__rename" => rename_flow(hwnd),
        "__export" => export_flow(hwnd),
        "__import" => import_flow(hwnd),
        _ => {}
    }
}

// ---------------------------------------------------------------
// 列表绘制与消息
// ---------------------------------------------------------------

fn draw_list_item(lp: w::LPARAM) {
    unsafe {
        let di: *const w::DRAWITEMSTRUCT = lp as _;
        if (*di).CtlID as usize != C::ID_LIST {
            return;
        }
        let hdc = (*di).hDC;
        let rc = (*di).rcItem;
        let idx = (*di).itemID as usize;
        let selected = ((*di).itemState & 0x1) != 0;
        let hover = LIST_HOVER.load(Ordering::Relaxed) == idx as i32;
        draw::draw_note_item(hdc, &rc, idx, selected, hover);
    }
}

pub fn refresh_list(_ui: &MainUi, keep_sel: bool) {
    unsafe {
        NOTIFY_GATE.fetch_add(1, Ordering::SeqCst);
        let lst = ui().list;
        let prev = w::send_msg(lst, w::LB_GETCURSEL, 0, 0);
        w::send_msg(lst, w::LB_RESETCONTENT, 0, 0);
        let vis = app::with(|st| st.visible());
        for (i, _) in vis.iter().enumerate() {
            w::send_msg(lst, w::LB_ADDSTRING, 0, i as isize);
        }
        if keep_sel && prev >= 0 && prev < vis.len() as isize {
            w::send_msg(lst, w::LB_SETCURSEL, prev as usize, 0);
        }
        NOTIFY_GATE.fetch_sub(1, Ordering::SeqCst);
        w::InvalidateRect(lst, std::ptr::null(), 1);
    }
}

// ---------------------------------------------------------------
// 命令与动作
// ---------------------------------------------------------------

fn on_command(hwnd: w::HWND, wp: w::WPARAM, lp: w::LPARAM) -> w::LRESULT {
    let id = (wp & 0xFFFF) as usize;
    let code = ((wp >> 16) & 0xFFFF) as usize;

    match code {
        0x0300 /* EN_CHANGE */ => {
            if id == C::ID_SEARCH {
                on_search_changed(hwnd);
                return 0;
            }
            if id == C::ID_EDIT {
                on_editor_changed(hwnd);
                return 0;
            }
        }
        0x0100 /* EN_SETFOCUS */ => {
            if id == C::ID_EDIT {
                app::with(|st| st.focus_edit = true);
                return 0;
            }
        }
        0x0200 /* EN_KILLFOCUS */ => {
            if id == C::ID_EDIT {
                // 失焦即存
                if app::with(|st| st.body_dirty) {
                    fallible_read_editor_to_state();
                    app::with(|st| {
                        st.commit_body();
                    });
                    ui().rebuild_list(false);
                    ui().rebuild_tags();
                }
                return 0;
            }
        }
        1 /* LBN_SELCHANGE */ => {
            if id == C::ID_LIST && NOTIFY_GATE.load(Ordering::SeqCst) == 0 {
                on_list_selchange(hwnd);
                return 0;
            }
        }
        2 /* LBN_DBLCLK */ => {
            if id == C::ID_LIST {
                on_list_open(hwnd);
                return 0;
            }
        }
        _ => {}
    }
    unsafe {
        w::DefWindowProcW(hwnd, w::WM_COMMAND, wp, lp)
    }
}

fn new_note(hwnd: w::HWND, kind: &str) {
    // 先提交当前
    fallible_read_editor_to_state();
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
        st.new_note(kind)
    });
    let file = app::with(|st| st.open_file.clone().unwrap_or_default());
    fill_editor_from_state();
    app::with(|st| {
        let _ = &file;
    });
    ui().refresh_all();
    ui().sync_title();
    unsafe { w::SetFocus(ui().edit); }
}

fn delete_open(hwnd: w::HWND) {
    let title = app::with(|st| {
        st.open_file
            .as_ref()
            .and_then(|f| st.note_by_file(f).map(|n| n.title.clone()))
            .unwrap_or_default()
    });
    if title.is_empty() {
        ui().set_status("没有打开的便签");
        return;
    }
    if w::msgbox_yesno(hwnd, "删除", &format!("删除便签「{title}」？此操作不可撤销。")) {
        app::with(|st| st.delete_open());
        ui().refresh_all();
        ui().sync_title();
    }
}

fn on_editor_changed(hwnd: w::HWND) {
    app::with(|st| {
        st.body_dirty = true;
    });
    unsafe {
        let delay = app::with(|st| st.prefs.autosave_ms).max(300) as u32;
        w::SetTimer(hwnd, C::TIMER_AUTOSAVE, delay, 0);
    }
}

fn autosave_tick(hwnd: w::HWND) {
    unsafe {
        w::KillTimer(hwnd, C::TIMER_AUTOSAVE);
    }
    fallible_read_editor_to_state();
    app::with(|st| {
        st.commit_body();
    });
    ui().rebuild_list(false);
    ui().rebuild_tags();
    ui().sync_title();
}

fn on_search_changed(hwnd: w::HWND) {
    let f = w::get_window_text(ui().search);
    app::with(|st| st.filter = f);
    ui().rebuild_list(false);
    ui().rebuild_tags();
}

fn on_list_selchange(hwnd: w::HWND) {
    let idx = unsafe {
        let cur = w::send_msg(ui().list, w::LB_GETCURSEL, 0, 0);
        if cur >= 0 {
            Some(w::send_msg(ui().list, w::LB_GETITEMDATA, cur as usize, 0) as usize)
        } else {
            None
        }
    };
    let Some(idx) = idx else {
        return;
    };
    let file = app::with(|st| st.visible().get(idx).map(|n| n.file.clone()));
    let Some(file) = file else {
        return;
    };
    let same = app::with(|st| st.open_file.as_deref() == Some(file.as_str()));
    if same {
        return;
    }
    // 提交当前再切换
    fallible_read_editor_to_state();
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
        st.open_note(&file);
    });
    fill_editor_from_state();
    ui().rebuild_tags();
    ui().sync_title();
    unsafe { w::SetFocus(ui().edit); }
}

fn on_list_open(hwnd: w::HWND) {
    on_list_selchange(hwnd);
    unsafe { w::SetFocus(ui().edit); }
}

/// 编辑器 → state.body（保留脏标记）
fn fallible_read_editor_to_state() {
    let text = w::get_window_text(ui().edit);
    app::with(|st| st.body = text);
}

fn fill_editor_from_state() {
    let body = app::with(|st| st.body.clone());
    w::set_window_text(ui().edit, &body);
    unsafe {
        w::send_msg(ui().edit, w::EM_SETMODIFY, 0, 0);
    }
}

fn toggle_preview(hwnd: w::HWND) {
    let can = app::with(|st| {
        st.open_file
            .as_ref()
            .and_then(|f| st.note_by_file(f).map(|n| n.kind == "md"))
            .unwrap_or(false)
    });
    if !can {
        ui().set_status("纯文本便签没有预览");
        return;
    }
    fallible_read_editor_to_state();
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
        st.toggle_preview();
    });
    ui().layout();
    unsafe {
        w::InvalidateRect(ui().preview, std::ptr::null(), 1);
    }
    let _ = hwnd;
}

pub fn show_main(hwnd: w::HWND) {
    unsafe {
        w::ShowWindow(hwnd, w::SW_SHOW);
        w::SetForegroundWindow(hwnd);
        unsafe { w::SetFocus(ui().edit); }
    }
}

pub fn quit_app(hwnd: w::HWND) {
    fallible_read_editor_to_state();
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
    });
    unsafe {
        w::DestroyWindow(hwnd);
    }
}

pub fn tray_new_note(hwnd: w::HWND, kind: &str) {
    show_main(hwnd);
    new_note(hwnd, kind);
}

// ---------------------------------------------------------------
// 颜色菜单 / 重命名 / 导入导出
// ---------------------------------------------------------------

fn color_menu(hwnd: w::HWND) {
    unsafe {
        let menu = w::CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let names: [(usize, &str); 7] = [
            (2006, "无色"),
            (2000, "淡蓝"),
            (2001, "淡绿"),
            (2002, "淡紫"),
            (2003, "淡黄"),
            (2004, "淡红"),
            (2005, "灰"),
        ];
        for (i, (id, label)) in names.iter().enumerate() {
            let l = w::w(label);
            w::AppendMenuW(menu, w::MF_STRING, *id, l.as_ptr());
        }
        let rc = w::client_rect(hwnd);
        let mut pt: w::POINT = w::POINT { x: rc.left + 230, y: TOOLBAR_H + 4 };
        w::ClientToScreen(hwnd, &mut pt);
        let cmd = w::TrackPopupMenu(
            menu,
            w::TPM_RETURNCMD | w::TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        w::DestroyMenu(menu);
        if cmd >= 2000 && cmd <= 2006 {
            let color = if cmd == 2006 { -1 } else { (cmd - 2000) as i32 };
            app::with(|st| st.set_color(color));
            ui().rebuild_list(false);
        }
    }
}

fn rename_flow(hwnd: w::HWND) {
    let cur = app::with(|st| {
        st.open_file
            .as_ref()
            .and_then(|f| st.note_by_file(f).map(|n| n.title.clone()))
            .unwrap_or_default()
    });
    if cur.is_empty() {
        ui().set_status("没有打开的便签");
        return;
    }
    let Some(new) = input_box(hwnd, "重命名便签", "新标题：", &cur) else {
        return;
    };
    let new = new.trim();
    if new.is_empty() {
        return;
    }
    fallible_read_editor_to_state();
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
    });
    // md：把首行替换为 # 新标题
    app::with(|st| {
        let Some(file) = st.open_file.clone() else {
            return;
        };
        let Some(note) = st.note_by_file(&file).cloned() else {
            return;
        };
        if note.kind == "md" {
            let lines: Vec<&str> = st.body.lines().collect();
            let new_body = if lines.is_empty() {
                format!("# {new}")
            } else {
                let tail = if lines.len() > 1 { lines[1..].join("\n") } else { String::new() };
                if tail.trim().is_empty() {
                    format!("# {new}")
                } else {
                    format!("# {new}\n{tail}")
                }
            };
            st.body = new_body;
            st.body_dirty = true;
            st.commit_body();
        }
        st.rename_open(new);
        crate::io::save_index(&st.index);
    });
    fill_editor_from_state();
    ui().refresh_all();
    ui().sync_title();
}

fn export_flow(hwnd: w::HWND) {
    let default = crate::io::exe_dir()
        .join(format!("bianqian-backup-{}.json", crate::util::now_ms()));
    let path = save_dialog(
        hwnd,
        "导出全部便签",
        "JSON 备份 (*.json)\0*.json\0",
        &default.to_string_lossy(),
    );
    if path.is_empty() {
        return;
    }
    fallible_read_editor_to_state();
    app::with(|st| {
        if st.body_dirty {
            st.commit_body();
        }
    });
    match crate::io::export_to(std::path::Path::new(&path)) {
        Ok(()) => ui().set_status(&format!("已导出到 {path}")),
        Err(e) => w::msgbox_info(hwnd, "导出失败", &e),
    }
}

fn import_flow(hwnd: w::HWND) {
    let path = open_dialog(hwnd, "导入备份", "JSON 备份 (*.json)\0*.json\0");
    if path.is_empty() {
        return;
    }
    match crate::io::import_from(std::path::Path::new(&path)) {
        Ok(n) => {
            ui().refresh_all();
            ui().set_status(&format!("已导入 {n} 条便签"));
        }
        Err(e) => w::msgbox_info(hwnd, "导入失败", &e),
    }
}

// ---------------------------------------------------------------
// 文件对话框
// ---------------------------------------------------------------

fn open_dialog(hwnd: w::HWND, title: &str, filter: &str) -> String {
    unsafe {
        let mut ofn: w::OPENFILENAMEW = std::mem::zeroed();
        let mut buf = vec![0u16; 1024];
        let t = w::w(title);
        let f = w::w(filter);
        ofn.lStructSize = std::mem::size_of::<w::OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = f.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = 1024;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = w::OFN_FILEMUSTEXIST | w::OFN_PATHMUSTEXIST | w::OFN_EXPLORER | w::OFN_NOCHANGEDIR;
        if w::GetOpenFileNameW(&mut ofn) == 0 {
            return String::new();
        }
        w::from_w(buf.as_ptr())
    }
}

fn save_dialog(hwnd: w::HWND, title: &str, filter: &str, default: &str) -> String {
    unsafe {
        let mut ofn: w::OPENFILENAMEW = std::mem::zeroed();
        let mut buf: Vec<u16> = w::w(default);
        buf.resize(1024, 0);
        let t = w::w(title);
        let f = w::w(filter);
        ofn.lStructSize = std::mem::size_of::<w::OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = f.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = 1024;
        ofn.lpstrTitle = t.as_ptr();
        ofn.Flags = w::OFN_OVERWRITEPROMPT | w::OFN_PATHMUSTEXIST | w::OFN_EXPLORER | w::OFN_NOCHANGEDIR;
        let def: Vec<u16> = w::w("json");
        ofn.lpstrDefExt = def.as_ptr();
        if w::GetSaveFileNameW(&mut ofn) == 0 {
            return String::new();
        }
        w::from_w(buf.as_ptr())
    }
}

// ---------------------------------------------------------------
// 面板窗口（标签列 + 预览列）
// ---------------------------------------------------------------

unsafe extern "system" fn panel_raw(
    hwnd: w::HWND,
    msg: u32,
    wp: w::WPARAM,
    lp: w::LPARAM,
) -> w::LRESULT {
    match msg {
        w::WM_PAINT => {
            let mut ps: w::PAINTSTRUCT = std::mem::zeroed();
            let hdc = w::BeginPaint(hwnd, &mut ps);
            let id = w::GetDlgCtrlID(hwnd) as usize;
            if id == C::ID_TAGS {
                draw::draw_tags_panel(hdc, &ps.rcPaint);
            } else if id == C::ID_PREVIEW {
                let blocks = app::with(|st| mdview::parse(&st.body));
                draw::draw_markdown(hdc, &ps.rcPaint, &blocks, 0);
            }
            w::EndPaint(hwnd, &ps);
            0
        }
        w::WM_ERASEBKGND => 1,
        w::WM_LBUTTONUP => {
            let id = w::GetDlgCtrlID(hwnd) as usize;
            if id == C::ID_TAGS {
                let x = ((lp as u32) & 0xFFFF) as i16 as i32;
                let y = ((lp as u32) >> 16) as i16 as i32;
                on_tag_click(hwnd, x, y);
            }
            0
        }
        _ => w::DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn tag_count_list() -> Vec<(String, usize)> {
    app::with(|st| {
        let mut v: Vec<(String, usize)> = Vec::new();
        for t in st.all_tags() {
            let c = st.visible().iter().filter(|n| n.tags.contains(&t)).count();
            v.push((t, c));
        }
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    })
}

fn on_tag_click(_hwnd: w::HWND, _x: i32, y: i32) {
    let tags = tag_count_list();
    let hit = draw::tag_hit(y, tags.len());
    if hit < 0 {
        return;
    }
    let tag = tags[hit as usize].0.clone();
    app::with(|st| {
        if st.filter == format!("#{tag}") {
            st.filter.clear();
        } else {
            st.filter = format!("#{tag}");
        }
    });
    w::set_window_text(ui().search, "");
    ui().rebuild_list(false);
    ui().rebuild_tags();
}

// ---------------------------------------------------------------
// 输入框（重命名）
// ---------------------------------------------------------------

unsafe extern "system" fn inputbox_raw(
    hwnd: w::HWND,
    msg: u32,
    wp: w::WPARAM,
    lp: w::LPARAM,
) -> w::LRESULT {
    match msg {
        w::WM_COMMAND => {
            let id = (wp & 0xFFFF) as usize;
            let notify = ((wp >> 16) & 0xFFFF) as usize;
            if notify == 0 && id == 1 {
                // OK
                let ed = w::GetDlgItem(hwnd, 10);
                let text = w::get_window_text(ed);
                // 结果存到窗口属性（Box<Vec<u16>> 裸指针）
                let vu: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                let heap = Box::into_raw(Box::new(vu));
                w::SetWindowLongPtrW(hwnd, w::GWLP_USERDATA, heap as isize);
                w::DestroyWindow(hwnd);
                return 0;
            }
            if notify == 0 && id == 2 {
                w::DestroyWindow(hwnd);
                return 0;
            }
        }
        w::WM_KEYDOWN => {
            if wp == w::VK_ESCAPE as usize {
                w::DestroyWindow(hwnd);
                return 0;
            }
        }
        _ => {}
    }
    w::DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn input_box(parent: w::HWND, title: &str, prompt: &str, initial: &str) -> Option<String> {
    unsafe {
        let inst = w::GetModuleHandleW(std::ptr::null());
        let cls = w::w(CLS_INPUTBOX);
        let t = w::w(title);
        let hwnd = w::CreateWindowExW(
            0,
            cls.as_ptr(),
            t.as_ptr(),
            w::WS_OVERLAPPED | w::WS_CAPTION | w::WS_SYSMENU | w::WS_VISIBLE,
            220,
            200,
            440,
            150,
            parent,
            w::NULL_MENU,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        let p = w::w(prompt);
        let _ = w::CreateWindowExW(
            0,
            w::w("STATIC").as_ptr(),
            p.as_ptr(),
            w::WS_CHILD | w::WS_VISIBLE,
            12, 12, 400, 18,
            hwnd,
            std::ptr::null_mut(),
            inst,
            std::ptr::null_mut(),
        );
        let init = w::w(initial);
        let ed = w::CreateWindowExW(
            w::WS_EX_CLIENTEDGE,
            w::w("EDIT").as_ptr(),
            init.as_ptr(),
            w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_LEFT,
            12, 34, 404, 24,
            hwnd,
            10 as *mut std::ffi::c_void,
            inst,
            std::ptr::null_mut(),
        );
        for (id, label, x) in [(1usize, "确定", 224i32), (2usize, "取消", 324i32)] {
            let l = w::w(label);
            let _ = w::CreateWindowExW(
                0,
                w::w("BUTTON").as_ptr(),
                l.as_ptr(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP,
                x, 76, 96, 28,
                hwnd,
                id as *mut std::ffi::c_void,
                inst,
                std::ptr::null_mut(),
            );
        }
        w::SetFocus(ed);
        w::send_msg(ed, w::EM_SETSEL, 0, -1isize);

        // 模态循环
        let mut msg: w::MSG = std::mem::zeroed();
        while w::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == w::WM_KEYDOWN && msg.hwnd == hwnd {}
            w::TranslateMessage(&msg);
            w::DispatchMessageW(&msg);
            if w::IsWindow(hwnd) == 0 {
                break;
            }
        }
        let stored = w::GetWindowLongPtrW(hwnd, w::GWLP_USERDATA);
        if stored != 0 {
            let ptr = stored as *mut Vec<u16>;
            let v = unsafe { Box::from_raw(ptr) };
            let name = String::from_utf16_lossy(v.as_slice());
            return Some(name);
        }
        None
    }
}

// ---------------------------------------------------------------
// 消息循环
// ---------------------------------------------------------------

pub fn message_loop(_ui: &MainUi) -> Result<(), String> {
    unsafe {
        let mut msg: w::MSG = std::mem::zeroed();
        while w::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            w::TranslateMessage(&msg);
            w::DispatchMessageW(&msg);
        }
    }
    Ok(())
}

