// 控件 ID、共享字体/画刷、编辑控件子类句柄
use crate::winapi_glue as w;

// 控件 ID
pub const ID_NEW_MD: usize = 1200;
pub const ID_NEW_TXT: usize = 1201;
pub const ID_DELETE: usize = 1202;
pub const ID_PIN: usize = 1203;
pub const ID_COLOR: usize = 1204;
pub const ID_PREVIEW: usize = 1205;
pub const ID_RENAME: usize = 1206;
pub const ID_EXPORT: usize = 1207;
pub const ID_IMPORT: usize = 1208;
pub const ID_DUMP_HISTORY: usize = 1209;
pub const ID_EXIT: usize = 1210;

pub const BTN_H: i32 = 30;

pub const ID_LIST: usize = 100;
pub const ID_TAGS: usize = 101;
pub const ID_EDIT: usize = 102;
pub const ID_SEARCH: usize = 104;
pub const ID_STATUS: usize = 105;

// 命令 ID（菜单/托盘）
pub const CMD_QUIT: usize = 0x2000;
pub const CMD_ABOUT: usize = 0x2001;

// 自定义消息
pub const WM_REFRESH_LIST: u32 = w::WM_APP + 1; // wParam=0 全量；1 保留选择
pub const WM_OPEN_ITEM: u32 = w::WM_APP + 2; // wParam 保留
pub const WM_SAVE_TIMER: u32 = w::WM_APP + 3; // 自动保存节流
pub const WM_STATUS: u32 = w::WM_APP + 4;
pub const WM_MAYBE_TITLE: u32 = w::WM_APP + 5;

pub const TIMER_AUTOSAVE: usize = 1;

/// RGB 宏：红绿蓝（低字节 R，GDI COLORREF 为 0x00BBGGRR）
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

// 共享颜色画刷索引（调色板统一走 rgb()，避免手写 0x00BBGGRR 错位）
pub const COLOR_PALETTE: [u32; 6] = [
    rgb(212, 232, 255), // 淡蓝
    rgb(208, 244, 208), // 淡绿
    rgb(230, 224, 255), // 淡紫
    rgb(255, 244, 204), // 淡黄
    rgb(255, 224, 224), // 淡红
    rgb(234, 234, 234), // 灰
];

// 主界面颜色
pub const C_BG: u32 = rgb(250, 250, 249);
pub const C_TOOLBAR: u32 = rgb(252, 252, 251);
pub const C_LIST: u32 = rgb(255, 255, 255);
pub const C_TEXT: u32 = rgb(32, 36, 42);
pub const C_DIM: u32 = rgb(112, 120, 130);
pub const C_SEL: u32 = rgb(232, 240, 254);
pub const C_HAS_TAG: u32 = rgb(26, 115, 232);

// 设计系统强调色（#1A73E8 系）
pub const C_ACCENT: u32 = rgb(26, 115, 232);
pub const C_ACCENT_DARK: u32 = rgb(23, 78, 166);
pub const C_ACCENT_BG: u32 = rgb(232, 240, 254);
pub const C_ACCENT_BORDER: u32 = rgb(210, 227, 252);
pub const C_BORDER: u32 = rgb(226, 230, 235);
pub const C_HOVER: u32 = rgb(242, 246, 251);
pub const C_PANEL: u32 = rgb(248, 250, 252);
pub const C_CODE_BG: u32 = rgb(246, 248, 251);

pub struct Fonts {
    pub ui: w::HFONT,      // 微软雅黑 9pt
    pub ui_bold: w::HFONT,
    pub edit: w::HFONT,    // Consolas 10pt（等宽编辑）
    pub title: w::HFONT,   // 15pt 标题
}

pub struct Brushes {
    pub bg: w::HBRUSH,
    pub toolbar: w::HBRUSH,
    pub list: w::HBRUSH,
    pub sel: w::HBRUSH,
    pub palette: [w::HBRUSH; 6],
}

pub static mut FONTS: Option<Fonts> = None;
pub static mut BRUSHES: Option<Brushes> = None;
pub static mut WND_PROC_EDIT_OLD: w::WNDPROC = None;

pub fn init() {
    unsafe {
        let ui = make_font("Microsoft YaHei UI", 15, false, false);
        let ui_bold = make_font("Microsoft YaHei UI", 15, true, false);
        let edit_f = make_font("Consolas", 17, false, false);
        let title_f = make_font("Microsoft YaHei UI", 20, true, false);
        FONTS = Some(Fonts {
            ui,
            ui_bold,
            edit: edit_f,
            title: title_f,
        });
        let mut pal = [std::ptr::null_mut(); 6];
        for (i, c) in COLOR_PALETTE.iter().enumerate() {
            pal[i] = w::CreateSolidBrush(*c);
        }
        BRUSHES = Some(Brushes {
            bg: w::CreateSolidBrush(C_BG),
            toolbar: w::CreateSolidBrush(C_TOOLBAR),
            list: w::CreateSolidBrush(C_LIST),
            sel: w::CreateSolidBrush(C_SEL),
            palette: pal,
        });
    }
}

fn make_font(face: &str, height_pt: i32, bold: bool, italic: bool) -> w::HFONT {
    let dpi;
    unsafe {
        dpi = w::GetDpiForSystem();
    }
    let h = unsafe { -(w::MulDiv(height_pt, dpi as i32, 72)) };
    let f: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        w::CreateFontW(
            h,
            0,
            0,
            0,
            if bold { w::FW_BOLD } else { w::FW_NORMAL },
            if italic { 1 } else { 0 },
            0,
            0,
            w::DEFAULT_CHARSET as u32,
            w::OUT_DEFAULT_PRECIS as u32,
            w::CLIP_DEFAULT_PRECIS as u32,
            w::DEFAULT_QUALITY as u32,
            0,
            f.as_ptr(),
        )
    }
}

pub fn font_ui() -> w::HFONT {
    let p = std::ptr::addr_of!(FONTS);
    unsafe { (*p).as_ref().map(|f| f.ui).unwrap_or(std::ptr::null_mut()) }
}
pub fn font_ui_bold() -> w::HFONT {
    let p = std::ptr::addr_of!(FONTS);
    unsafe { (*p).as_ref().map(|f| f.ui_bold).unwrap_or(std::ptr::null_mut()) }
}
pub fn font_edit() -> w::HFONT {
    let p = std::ptr::addr_of!(FONTS);
    unsafe { (*p).as_ref().map(|f| f.edit).unwrap_or(std::ptr::null_mut()) }
}
pub fn font_title() -> w::HFONT {
    let p = std::ptr::addr_of!(FONTS);
    unsafe { (*p).as_ref().map(|f| f.title).unwrap_or(std::ptr::null_mut()) }
}
pub fn brush_bg() -> w::HBRUSH {
    let p = std::ptr::addr_of!(BRUSHES);
    unsafe { (*p).as_ref().map(|b| b.bg).unwrap_or(std::ptr::null_mut()) }
}
pub fn brush_toolbar() -> w::HBRUSH {
    let p = std::ptr::addr_of!(BRUSHES);
    unsafe { (*p).as_ref().map(|b| b.toolbar).unwrap_or(std::ptr::null_mut()) }
}
pub fn brush_list() -> w::HBRUSH {
    let p = std::ptr::addr_of!(BRUSHES);
    unsafe { (*p).as_ref().map(|b| b.list).unwrap_or(std::ptr::null_mut()) }
}
pub fn brush_sel() -> w::HBRUSH {
    let p = std::ptr::addr_of!(BRUSHES);
    unsafe { (*p).as_ref().map(|b| b.sel).unwrap_or(std::ptr::null_mut()) }
}
pub fn brush_palette(i: usize) -> w::HBRUSH {
    let p = std::ptr::addr_of!(BRUSHES);
    unsafe {
        (*p)
            .as_ref()
            .and_then(|b| b.palette.get(i))
            .copied()
            .unwrap_or(std::ptr::null_mut())
    }
}

pub const HK_NEW_NOTE: i32 = 9001;
pub const HK_SHOW_MAIN: i32 = 9002;

/// 工具栏按钮语义（自绘层用）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    NewMd,
    NewTxt,
    Delete,
    Pin,
    Color,
    Preview,
    Rename,
    Export,
    Import,
}

/// Ctrl+Alt+N 新建便签；Ctrl+Alt+B 显示主窗口
pub fn register_hotkeys(_hwnd: w::HWND) {
    unsafe {
        let _ = w::RegisterHotKey(std::ptr::null_mut(), HK_NEW_NOTE, w::MOD_CONTROL | w::MOD_ALT | w::MOD_NOREPEAT, 0x4E /* N */);
    }
}

pub fn unregister_hotkeys() {
    unsafe {
        let _ = w::UnregisterHotKey(std::ptr::null_mut(), HK_NEW_NOTE);
        let _ = w::UnregisterHotKey(std::ptr::null_mut(), HK_SHOW_MAIN);
    }
}
