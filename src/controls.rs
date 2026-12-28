// 控件 ID、共享字体、主题调色板与画刷缓存
use crate::winapi_glue as w;
use std::sync::atomic::{AtomicBool, Ordering};

pub const ID_LIST: usize = 100;
pub const ID_TAGS: usize = 101;
pub const ID_EDIT: usize = 102;
pub const ID_SEARCH: usize = 104;
pub const ID_PREVIEW_PANEL: usize = 1205;
pub const ID_DOCBAR: usize = 106;
/// 文内查找条：输入框与两个跳转按钮
pub const ID_FIND_EDIT: usize = 107;
pub const ID_FIND_PREV: usize = 108;
pub const ID_FIND_NEXT: usize = 109;
pub const ID_FIND_CLOSE: usize = 110;

pub const WM_SHOW_EXISTING: u32 = w::WM_APP + 50;

pub const TIMER_AUTOSAVE: usize = 1;
pub const TIMER_EXTERNAL_POLL: usize = 2;
pub const TIMER_TOOLTIP: usize = 3;
pub const TIMER_REMIND: usize = 4;
/// 提醒检查间隔（毫秒）：最长延迟一秒触发
pub const REMIND_TICK_MS: u32 = 1000;

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}


// 色点用饱和度更高的实心色，列表与编辑栏圆点清晰可见
pub const COLOR_DOTS: [u32; 6] = [
    rgb(26, 115, 232),
    rgb(52, 168, 83),
    rgb(128, 90, 213),
    rgb(242, 153, 74),
    rgb(234, 67, 53),
    rgb(120, 130, 140),
];

static DARK_MODE: AtomicBool = AtomicBool::new(false);

pub fn set_dark_mode(on: bool) {
    DARK_MODE.store(on, Ordering::SeqCst);
}

pub fn is_dark() -> bool {
    DARK_MODE.load(Ordering::SeqCst)
}

// 主题色（全部通过函数取值，支持运行时切换深浅色）
pub fn c_bg() -> u32 { if is_dark() { rgb(30, 32, 36) } else { rgb(248, 250, 252) } }
pub fn c_toolbar() -> u32 { if is_dark() { rgb(37, 39, 44) } else { rgb(255, 255, 255) } }
pub fn c_list_bg() -> u32 { if is_dark() { rgb(30, 32, 36) } else { rgb(248, 250, 252) } }
pub fn c_card() -> u32 { if is_dark() { rgb(43, 46, 52) } else { rgb(255, 255, 255) } }
pub fn c_panel() -> u32 { if is_dark() { rgb(37, 39, 44) } else { rgb(244, 247, 251) } }
pub fn c_text() -> u32 { if is_dark() { rgb(232, 234, 237) } else { rgb(28, 32, 38) } }
pub fn c_dim() -> u32 { if is_dark() { rgb(154, 160, 170) } else { rgb(104, 112, 122) } }
pub fn c_border() -> u32 { if is_dark() { rgb(62, 66, 74) } else { rgb(222, 228, 236) } }
pub fn c_divider() -> u32 { if is_dark() { rgb(50, 54, 62) } else { rgb(234, 238, 244) } }
pub fn c_hover() -> u32 { if is_dark() { rgb(54, 58, 66) } else { rgb(238, 243, 252) } }
pub fn c_sel() -> u32 { if is_dark() { rgb(40, 66, 108) } else { rgb(226, 238, 254) } }
pub fn c_accent() -> u32 { if is_dark() { rgb(82, 146, 248) } else { rgb(26, 115, 232) } }
pub fn c_accent_dark() -> u32 { if is_dark() { rgb(158, 200, 255) } else { rgb(20, 78, 165) } }
pub fn c_accent_bg() -> u32 { if is_dark() { rgb(38, 60, 92) } else { rgb(232, 240, 254) } }
pub fn c_accent_border() -> u32 { if is_dark() { rgb(72, 112, 172) } else { rgb(196, 218, 250) } }
pub fn c_code_bg() -> u32 { if is_dark() { rgb(25, 27, 31) } else { rgb(244, 246, 249) } }
pub fn c_input_bg() -> u32 { if is_dark() { rgb(42, 45, 52) } else { rgb(255, 255, 255) } }
pub fn c_white() -> u32 { rgb(255, 255, 255) }
pub fn c_ok() -> u32 { rgb(52, 168, 83) }
pub fn c_warn() -> u32 { rgb(234, 148, 34) }
pub fn c_err() -> u32 { rgb(220, 64, 54) }


pub struct Fonts {
    pub ui: w::HFONT,         // 10pt 正文/列表
    pub ui_small: w::HFONT,   // 9pt 次要说明/胶囊/状态栏
    pub ui_bold: w::HFONT,    // 10pt 粗体
    pub doc_title: w::HFONT,  // 12pt 粗体 文档栏标题
    pub edit: w::HFONT,       // 11pt 编辑器
    pub title: w::HFONT,      // 16pt 预览 H1
    pub h2: w::HFONT,         // 13pt 预览 H2
    pub h3: w::HFONT,         // 11pt 预览 H3
    pub code: w::HFONT,       // 10pt 等宽
    pub italic: w::HFONT,     // 斜体
    pub bold_italic: w::HFONT, // 10pt 粗斜体（***粗斜体***）
}

pub static mut FONTS: Option<Fonts> = None;

pub static mut OLD_EDIT_PROC: w::WNDPROC = None;
pub static mut OLD_SEARCH_PROC: w::WNDPROC = None;

pub fn init() {
    init_fonts();
}

fn init_fonts() {
    unsafe {
        FONTS = Some(Fonts {
            ui: make_font("Microsoft YaHei UI", 10, false, false, w::GetDpiForSystem() as i32),
            ui_small: make_font("Microsoft YaHei UI", 9, false, false, w::GetDpiForSystem() as i32),
            ui_bold: make_font("Microsoft YaHei UI", 10, true, false, w::GetDpiForSystem() as i32),
            doc_title: make_font("Microsoft YaHei UI", 12, true, false, w::GetDpiForSystem() as i32),
            edit: make_font("Microsoft YaHei UI", 11, false, false, w::GetDpiForSystem() as i32),
            title: make_font("Microsoft YaHei UI", 16, true, false, w::GetDpiForSystem() as i32),
            h2: make_font("Microsoft YaHei UI", 13, true, false, w::GetDpiForSystem() as i32),
            h3: make_font("Microsoft YaHei UI", 11, true, false, w::GetDpiForSystem() as i32),
            code: make_font("Consolas", 10, false, false, w::GetDpiForSystem() as i32),
            italic: make_font("Microsoft YaHei UI", 10, false, true, w::GetDpiForSystem() as i32),
            bold_italic: make_font("Microsoft YaHei UI", 10, true, true, w::GetDpiForSystem() as i32),
        });
    }
}

pub fn rebuild_fonts_for_dpi(dpi: i32) {
    let dpi = dpi.max(96);
    unsafe {
        let f = (*std::ptr::addr_of_mut!(FONTS)).replace(Fonts {
            ui: make_font("Microsoft YaHei UI", 10, false, false, dpi),
            ui_small: make_font("Microsoft YaHei UI", 9, false, false, dpi),
            ui_bold: make_font("Microsoft YaHei UI", 10, true, false, dpi),
            doc_title: make_font("Microsoft YaHei UI", 12, true, false, dpi),
            edit: make_font("Microsoft YaHei UI", 11, false, false, dpi),
            title: make_font("Microsoft YaHei UI", 16, true, false, dpi),
            h2: make_font("Microsoft YaHei UI", 13, true, false, dpi),
            h3: make_font("Microsoft YaHei UI", 11, true, false, dpi),
            code: make_font("Consolas", 10, false, false, dpi),
            italic: make_font("Microsoft YaHei UI", 10, false, true, dpi),
            bold_italic: make_font("Microsoft YaHei UI", 10, true, true, dpi),
        });
        if let Some(old) = f {
            for h in [old.ui, old.ui_small, old.ui_bold, old.doc_title, old.edit, old.title, old.h2, old.h3, old.code, old.italic, old.bold_italic] {
                if !h.is_null() { w::DeleteObject(h as w::HGDIOBJ); }
            }
        }
        // 同步把新字体设到系统 EDIT 控件（仅在 UI_BOX 已完成初始化时访问）
        refresh_control_fonts();
    }
}

/// 刷新子控件字体：搜索框用 10pt 界面字体，编辑器用 11pt 编辑字体，两者不能混用
pub fn refresh_control_fonts() {
    unsafe {
        if let Some(u) = crate::gui::try_ui() {
            if !u.search.is_null() && w::IsWindow(u.search) != 0 {
                w::send_msg(u.search, w::WM_SETFONT, font_ui() as usize, 1);
            }
            if !u.edit.is_null() && w::IsWindow(u.edit) != 0 {
                w::send_msg(u.edit, w::WM_SETFONT, font_edit() as usize, 1);
            }
        }
    }
}

fn make_font(face: &str, height_pt: i32, bold: bool, italic: bool, dpi: i32) -> w::HFONT {
    let h = unsafe { -(w::MulDiv(height_pt, dpi, 72)) };
    let f: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        w::CreateFontW(
            h, 0, 0, 0,
            if bold { w::FW_BOLD } else { w::FW_NORMAL },
            if italic { 1 } else { 0 },
            0, 0, w::DEFAULT_CHARSET as u32,
            w::OUT_DEFAULT_PRECIS as u32, w::CLIP_DEFAULT_PRECIS as u32, w::DEFAULT_QUALITY as u32,
            0, f.as_ptr(),
        )
    }
}

macro_rules! font_getter {
    ($name:ident, $field:ident) => {
        pub fn $name() -> w::HFONT {
            let p = std::ptr::addr_of!(FONTS);
            unsafe { (*p).as_ref().map(|f| f.$field).unwrap_or(std::ptr::null_mut()) }
        }
    };
}
font_getter!(font_ui, ui);
font_getter!(font_small, ui_small);
font_getter!(font_ui_bold, ui_bold);
font_getter!(font_doc_title, doc_title);
font_getter!(font_edit, edit);
font_getter!(font_title, title);
font_getter!(font_h2, h2);
font_getter!(font_h3, h3);
font_getter!(font_code, code);
font_getter!(font_italic, italic);
font_getter!(font_ui_bold_italic, bold_italic);

pub fn brush_bg() -> w::HBRUSH {
    crate::draw::solid_brush(c_bg())
}
pub fn brush_input() -> w::HBRUSH {
    crate::draw::solid_brush(c_input_bg())
}

pub const HK_NEW_NOTE: i32 = 9001;
pub const HK_SHOW_MAIN: i32 = 9002;

/// 把 "Ctrl+Alt+N" 这样的可读热键文本解析成 (修饰键掩码, 虚拟键码)。
/// 修饰键支持 Ctrl / Alt / Shift / Win；主键支持 A-Z、0-9、F1-F24。
/// 解析失败返回 None（调用方据此跳过注册并记日志，不静默乱注册）。
pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let mut mods: u32 = 0;
    let mut key: Option<u32> = None;
    for part in t.split('+') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= w::MOD_CONTROL,
            "alt" => mods |= w::MOD_ALT,
            "shift" => mods |= w::MOD_SHIFT,
            "win" | "meta" => mods |= w::MOD_WIN,
            _ => {
                if key.is_some() {
                    return None; // 出现第二个主键
                }
                let up = p.to_ascii_uppercase();
                if up.len() == 1 {
                    let c = up.chars().next().unwrap();
                    if c.is_ascii_alphabetic() {
                        key = Some(c as u32); // 'A'..'Z' 的虚拟键码与 ASCII 大写相同
                    } else if c.is_ascii_digit() {
                        key = Some(c as u32); // '0'..'9' 同理
                    } else {
                        return None;
                    }
                } else if let Some(rest) = up.strip_prefix('F') {
                    let n: u32 = rest.parse().ok()?;
                    if !(1..=24).contains(&n) {
                        return None;
                    }
                    key = Some(0x70 + n - 1); // VK_F1 = 0x70
                } else {
                    return None;
                }
            }
        }
    }
    key.map(|k| (mods | w::MOD_NOREPEAT, k))
}

/// 把 (修饰键掩码, 虚拟键码) 反向格式化成可读文本，用于偏好设置展示
pub fn format_hotkey(mods: u32, vk: u32) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if mods & w::MOD_CONTROL != 0 {
        parts.push("Ctrl");
    }
    if mods & w::MOD_ALT != 0 {
        parts.push("Alt");
    }
    if mods & w::MOD_SHIFT != 0 {
        parts.push("Shift");
    }
    if mods & w::MOD_WIN != 0 {
        parts.push("Win");
    }
    let mut out = parts.join("+");
    let key = if (0x41..=0x5A).contains(&vk) {
        ((vk as u8) as char).to_string()
    } else if (0x30..=0x39).contains(&vk) {
        ((vk as u8) as char).to_string()
    } else if (0x70..=0x87).contains(&vk) {
        format!("F{}", vk - 0x70 + 1)
    } else {
        format!("0x{vk:02X}")
    };
    if !out.is_empty() {
        out.push('+');
    }
    out.push_str(&key);
    out
}

/// 已注册成功的热键（供退出时反注册）。值 (id, 是否注册成功)。
pub fn registered_hotkeys() -> Vec<i32> {
    REGISTERED.with(|r| r.borrow().clone())
}

thread_local! {
    static REGISTERED: std::cell::RefCell<Vec<i32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 按当前偏好注册全局热键。返回失败的热键可读列表（供状态栏提示）。
/// 已注册过的先反注册，避免设置变更后重复注册失败。
pub fn register_hotkeys(hwnd: w::HWND) -> Vec<String> {
    unsafe {
        // 先反注册旧的
        for id in registered_hotkeys() {
            let _ = w::UnregisterHotKey(hwnd, id);
        }
        REGISTERED.with(|r| r.borrow_mut().clear());
        let (quick, show) = crate::app::peek(|st| (st.prefs.hotkey_quick.clone(), st.prefs.hotkey_show.clone()));
        let mut failed: Vec<String> = Vec::new();
        for (id, label, text) in [(HK_NEW_NOTE, "新建速记", quick.as_str()), (HK_SHOW_MAIN, "唤醒主窗口", show.as_str())] {
            if text.trim().is_empty() {
                continue; // 用户主动关闭了这个热键
            }
            match parse_hotkey(text) {
                Some((mods, vk)) => {
                    if w::RegisterHotKey(hwnd, id, mods, vk) != 0 {
                        REGISTERED.with(|r| r.borrow_mut().push(id));
                    } else {
                        failed.push(format!("{text}（{label}）"));
                    }
                }
                None => {
                    failed.push(format!("{text}（{label}，格式无法识别，请用 Ctrl+Alt+字母 这类写法）"));
                }
            }
        }
        if !failed.is_empty() {
            let msg = format!("全局热键被其它程序占用或无效：{}", failed.join("、"));
            crate::io::append_log(&crate::storage_models::LogLine {
                at: crate::util::now_ms(),
                kind: "hotkey".into(),
                msg: msg.clone(),
            });
            crate::app::with(|st| st.status = msg);
        }
        failed
    }
}

pub fn unregister_hotkeys_for(hwnd: w::HWND) {
    unsafe {
        for id in registered_hotkeys() {
            let _ = w::UnregisterHotKey(hwnd, id);
        }
        REGISTERED.with(|r| r.borrow_mut().clear());
    }
}

