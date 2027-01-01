// 直接链接 Windows 系统 DLL 的自声明绑定（不经任何第三方包装）
#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type HDROP = HANDLE;
pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HMENU = *mut c_void;
pub type HDC = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HFONT = *mut c_void;
pub type HICON = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type HACCEL = *mut c_void;
pub type LPARAM = isize;
pub type WPARAM = usize;
pub type LRESULT = isize;
pub type BOOL = i32;
pub type DWORD = u32;
pub type LONG = i32;
pub type UINT = u32;
pub type ATOM = u16;
pub type COLORREF = u32;

pub const NULL_HWND: HWND = std::ptr::null_mut();
pub const NULL_MENU: HMENU = std::ptr::null_mut();
pub const NULL_INST: HINSTANCE = std::ptr::null_mut();

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MINMAXINFO {
    pub ptReserved: POINT,
    pub ptMaxSize: POINT,
    pub ptMaxPosition: POINT,
    pub ptMinTrackSize: POINT,
    pub ptMaxTrackSize: POINT,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn w(&self) -> i32 {
        self.right - self.left
    }
    pub fn h(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

impl Default for MSG {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: UINT,
    pub CtlID: UINT,
    pub itemID: UINT,
    pub itemAction: UINT,
    pub itemState: UINT,
    pub hwndItem: HWND,
    pub hDC: HDC,
    pub rcItem: RECT,
    pub itemData: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MEASUREITEMSTRUCT {
    pub CtlType: UINT,
    pub CtlID: UINT,
    pub itemID: UINT,
    pub itemWidth: UINT,
    pub itemHeight: UINT,
    pub itemData: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NMHDR {
    pub hwndFrom: HWND,
    pub idFrom: usize,
    pub code: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CHARRANGE {
    pub cpMin: LONG,
    pub cpMax: LONG,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ENLINK {
    pub nmhdr: NMHDR,
    pub msg: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub chrg: CHARRANGE,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TEXTRANGEW {
    pub chrg: CHARRANGE,
    pub lpstrText: *mut u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WNDCLASSW {
    pub style: UINT,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}

impl Default for WNDCLASSW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

pub type WNDPROC = Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CREATESTRUCTW {
    pub lpCreateParams: *mut c_void,
    pub hInstance: HINSTANCE,
    pub hMenu: HMENU,
    pub hwndParent: HWND,
    pub cy: i32,
    pub cx: i32,
    pub y: i32,
    pub x: i32,
    pub style: LONG,
    pub lpszName: *const u16,
    pub lpszClass: *const u16,
    pub dwExStyle: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LOGFONTW {
    pub lfHeight: i32,
    pub lfWidth: i32,
    pub lfEscapement: i32,
    pub lfOrientation: i32,
    pub lfWeight: i32,
    pub lfItalic: u8,
    pub lfUnderline: u8,
    pub lfStrikeOut: u8,
    pub lfCharSet: u8,
    pub lfOutPrecision: u8,
    pub lfClipPrecision: u8,
    pub lfQuality: u8,
    pub lfPitchAndFamily: u8,
    pub lfFaceName: [u16; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ACCEL {
    pub fVirt: u8,
    pub key: u16,
    pub cmd: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NOTIFYICONDATAW {
    pub cbSize: DWORD,
    pub hWnd: HWND,
    pub uID: UINT,
    pub uFlags: UINT,
    pub uCallbackMessage: UINT,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: DWORD,
    pub dwStateMask: DWORD,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: UINT,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: DWORD,
    pub guidItem: [u8; 16],
    pub hBalloonIcon: HICON,
}

impl Default for NOTIFYICONDATAW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OPENFILENAMEW {
    pub lStructSize: DWORD,
    pub hwndOwner: HWND,
    pub hInstance: HINSTANCE,
    pub lpstrFilter: *const u16,
    pub lpstrCustomFilter: *mut u16,
    pub nMaxCustFilter: DWORD,
    pub nFilterIndex: DWORD,
    pub lpstrFile: *mut u16,
    pub nMaxFile: DWORD,
    pub lpstrFileTitle: *mut u16,
    pub nMaxFileTitle: DWORD,
    pub lpstrInitialDir: *const u16,
    pub lpstrTitle: *const u16,
    pub Flags: DWORD,
    pub nFileOffset: u16,
    pub nFileExtension: u16,
    pub lpstrDefExt: *const u16,
    pub lCustData: isize,
    pub lpfnHook: usize,
    pub lpTemplateName: *const u16,
    pub pvReserved: *mut c_void,
    pub dwReserved: DWORD,
    pub FlagsEx: DWORD,
}

impl Default for OPENFILENAMEW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SETTEXTEX {
    pub flags: DWORD,
    pub codepage: UINT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EDITSTREAM {
    pub dwCookie: usize,
    pub dwError: DWORD,
    pub pfnCallback: EDITSTREAMCALLBACK,
}

impl Default for EDITSTREAM {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

pub type EDITSTREAMCALLBACK =
    Option<unsafe extern "system" fn(usize, *mut u8, i32, *mut i32) -> DWORD>;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CHARFORMATW {
    pub cbSize: UINT,
    pub dwMask: DWORD,
    pub dwEffects: DWORD,
    pub yHeight: LONG,
    pub yOffset: LONG,
    pub crTextColor: COLORREF,
    pub bCharSet: u8,
    pub bPitchAndFamily: u8,
    pub szFaceName: [u16; 32],
}

// ---------- 消息常量 ----------
pub const WM_NULL: UINT = 0;
pub const WM_CREATE: UINT = 1;
pub const WM_DESTROY: UINT = 2;
pub const WM_SIZE: UINT = 5;
pub const WM_ACTIVATE: UINT = 6;
pub const WM_SETFOCUS: UINT = 7;
pub const WM_KILLFOCUS: UINT = 8;
pub const WM_PAINT: UINT = 0x000F;
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_ERASEBKGND: UINT = 0x0014;
pub const WM_DRAWITEM: UINT = 0x002B;
pub const WM_MEASUREITEM: UINT = 0x002C;
pub const WM_SHOWWINDOW: UINT = 0x0018;
pub const WM_CTLCOLORSTATIC: UINT = 0x0138;
pub const WM_CTLCOLOREDIT: UINT = 0x0133;
pub const WM_CTLCOLORLISTBOX: UINT = 0x0134;
pub const WM_CTLCOLORBTN: UINT = 0x0135;
pub const WM_SETCURSOR: UINT = 0x0020;
pub const WM_GETMINMAXINFO: UINT = 0x0024;
pub const WM_NOTIFY: UINT = 0x004E;
pub const WM_INPUTLANGCHANGE: UINT = 0x0051;
pub const WM_WINDOWPOSCHANGING: UINT = 0x0046;
pub const WM_NCHITTEST: UINT = 0x0084;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_KEYUP: UINT = 0x0101;
pub const WM_CHAR: UINT = 0x0102;
pub const WM_SYSKEYDOWN: UINT = 0x0104;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_COMMAND: UINT = 0x0111;
pub const WM_SYSCOMMAND: UINT = 0x0112;
pub const WM_INITMENUPOPUP: UINT = 0x0117;
pub const WM_HSCROLL: UINT = 0x0114;
pub const WM_VSCROLL: UINT = 0x0115;
pub const WM_LBUTTONDOWN: UINT = 0x0201;
pub const WM_LBUTTONUP: UINT = 0x0202;
pub const WM_LBUTTONDBLCLK: UINT = 0x0203;
pub const WM_RBUTTONDOWN: UINT = 0x0204;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_MOUSEMOVE: UINT = 0x0200;
pub const WM_MOUSEWHEEL: UINT = 0x020A;
pub const WM_MOUSEHWHEEL: UINT = 0x020E;
pub const WM_SETTINGCHANGE: UINT = 0x001A;
pub const WM_PRINTCLIENT: UINT = 0x0318;
pub const PRF_CLIENT: u32 = 0x00000004;
pub const WM_CAPTURECHANGED: UINT = 0x0215;
pub const WM_CONTEXTMENU: UINT = 0x007B;
pub const WM_HOTKEY: UINT = 0x0312;
pub const WM_MOUSELEAVE: UINT = 0x02A3;
pub const WM_QUERYENDSESSION: UINT = 0x0011;
pub const WM_ENDSESSION: UINT = 0x0016;
pub const ENDSESSION_CLOSEAPP: u32 = 0x1;
pub const WM_SETREDRAW: UINT = 0x000B;
pub const WM_DROPFILES: UINT = 0x0233;
pub const WM_GETFONT: UINT = 0x0031;
pub const WM_SETFONT: UINT = 0x0030;

// DrawItem 状态
pub const ODS_SELECTED: u32 = 0x0001;
pub const ODS_GRAYED: u32 = 0x0002;
pub const ODS_DISABLED: u32 = 0x0004;
pub const ODS_CHECKED: u32 = 0x0008;
pub const ODS_FOCUS: u32 = 0x0010;
pub const ODS_HOTLIGHT: u32 = 0x0040;
pub const ODT_BUTTON: u32 = 4;
pub const ODT_LISTBOX: u32 = 2;

// 编辑控件
pub const EM_SETCUEBANNER: UINT = 0x1501;
pub const BS_OWNERDRAW: UINT = 0x0000000B;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: DWORD,
    pub dwFlags: DWORD,
    pub hwndTrack: HWND,
    pub dwHoverTime: DWORD,
}

pub const TME_LEAVE: DWORD = 0x00000002;
pub const WM_DPICHANGED: UINT = 0x02E0;
pub const WM_ENTERIDLE: UINT = 0x0121;
pub const WM_CANCELMODE: UINT = 0x001F;
pub const WM_NEXTDLGCTL: UINT = 0x0028;
pub const WM_GETDLGCODE: UINT = 0x0087;
pub const WM_NCDESTROY: UINT = 0x0082;
pub const WM_APP: UINT = 0x8000;
pub const WM_USER: UINT = 0x0400;

// 热键消息内自定义动作
pub const HK_SHOW: UINT = 0xB100;
pub const HK_NEW_NOTE: UINT = 0xB101;

// ---------- 窗口样式 ----------
pub const WS_OVERLAPPED: UINT = 0x00000000;
pub const WS_POPUP: UINT = 0x80000000;
pub const WS_CHILD: UINT = 0x40000000;
pub const WS_VISIBLE: UINT = 0x10000000;
pub const WS_CLIPSIBLINGS: UINT = 0x04000000;
pub const WS_CLIPCHILDREN: UINT = 0x02000000;
pub const WS_BORDER: UINT = 0x00800000;
pub const WS_CAPTION: UINT = 0x00C00000;
pub const WS_SYSMENU: UINT = 0x00080000;
pub const WS_THICKFRAME: UINT = 0x00040000;
pub const WS_MINIMIZEBOX: UINT = 0x00020000;
pub const WS_MAXIMIZEBOX: UINT = 0x00010000;
pub const WS_VSCROLL: UINT = 0x00200000;
pub const WS_HSCROLL: UINT = 0x00100000;
pub const WS_TABSTOP: UINT = 0x00010000;
pub const WS_GROUP: UINT = 0x00020000;
pub const WS_OVERLAPPEDWINDOW: UINT =
    WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;

pub const WS_EX_CLIENTEDGE: UINT = 0x00000200;
pub const WS_EX_STATICEDGE: UINT = 0x00020000;
pub const WS_EX_CONTROLPARENT: UINT = 0x00010000;

// ---------- Edit / ListBox / Button / Static 样式 ----------
pub const ES_LEFT: UINT = 0x0000;
pub const ES_MULTILINE: UINT = 0x0004;
pub const ES_AUTOVSCROLL: UINT = 0x0040;
pub const ES_AUTOHSCROLL: UINT = 0x0080;
pub const ES_WANTRETURN: UINT = 0x1000;
pub const ES_READONLY: UINT = 0x0800;
pub const ES_NOHIDESEL: UINT = 0x0100;

pub const LBS_NOTIFY: UINT = 0x0001;
pub const LBS_OWNERDRAWFIXED: UINT = 0x0010;
pub const LBS_HASSTRINGS: UINT = 0x0040;
pub const LBS_NOINTEGRALHEIGHT: UINT = 0x0100;

pub const BS_PUSHBUTTON: UINT = 0x0000;
pub const BS_FLAT: UINT = 0x8000;

pub const SS_LEFT: UINT = 0x0000;
pub const SS_EDITCONTROL: UINT = 0x2000;
pub const SS_OWNERDRAW: UINT = 0x0000000B;
pub const SS_SUNKEN: UINT = 0x1000;

// ---------- 编辑控件消息 ----------
pub const EM_SETTEXTEX: UINT = WM_USER + 97;
pub const EM_GETTEXTLENGTHEX: UINT = WM_USER + 95;
pub const EM_SETEVENTMASK: UINT = WM_USER + 69;
pub const EM_AUTOURLDETECT: UINT = WM_USER + 91;
pub const EM_STREAMIN: UINT = WM_USER + 73;
pub const EM_STREAMOUT: UINT = WM_USER + 74;
pub const EM_GETTEXTRANGE: UINT = WM_USER + 75;
pub const EM_GETSEL: UINT = 0x00B0;
pub const EM_SETSEL: UINT = 0x00B1;
pub const EM_SCROLLCARET: UINT = 0x00B7;
pub const EM_LINEINDEX: UINT = 0x00BB;
pub const EM_LINELENGTH: UINT = 0x00C1;
pub const EM_GETLINE: UINT = 0x00C4;
pub const EM_SETSEL_EX: UINT = WM_USER + 55;
pub const EM_SETREADONLY: UINT = 0x00CF;
pub const EM_SETBKGNDCOLOR: UINT = WM_USER + 67;
pub const EM_LIMITTEXT: UINT = 0x00C5;
pub const EM_SETCHARFORMAT: UINT = WM_USER + 68;
pub const EM_SETMARGINS: UINT = 0x00D3;
pub const EM_LINESCROLL: UINT = 0x00B6;
pub const EM_GETLINECOUNT: UINT = 0x00BA;
pub const EM_GETFIRSTVISIBLELINE: UINT = 0x00CE;
pub const EM_SETHANDLE: UINT = 0x00BC;
pub const EM_GETMODIFY: UINT = 0x00B8;
pub const EM_REPLACESEL: UINT = 0x00C2;
pub const EM_SETMODIFY: UINT = 0x00B9;

pub const ST_DEFAULT: UINT = 0;
pub const ST_KEEPUNDO: UINT = 1;
pub const ST_SELECTION: UINT = 2;
pub const GTL_DEFAULT: UINT = 0;
pub const GTL_USECRLF: UINT = 1;
pub const GTL_PRECISE: UINT = 2;

pub const SF_TEXT: UINT = 0x0001;
pub const SF_RTF: UINT = 0x0002;
pub const SFF_PLAINRTF: UINT = 0x4000;
pub const SFF_SELECTION: UINT = 0x8000;

pub const ENM_LINK: UINT = 0x04000000;
pub const EN_LINK: UINT = 1803;

pub const SCF_ALL: UINT = 0x0004;
pub const CFM_FACE: UINT = 0x20000000;
pub const CFM_SIZE: UINT = 0x80000000;
pub const CFM_COLOR: UINT = 0x40000000;
pub const CFM_CHARSET: UINT = 0x08000000;
pub const CFM_BOLD: UINT = 0x00000001;
pub const CFE_BOLD: UINT = 0x00000001;

// ---------- ListBox 消息 ----------
pub const LB_ADDSTRING: UINT = 0x0180;
pub const LB_INSERTSTRING: UINT = 0x0181;
pub const LB_DELETESTRING: UINT = 0x0182;
pub const LB_RESETCONTENT: UINT = 0x0184;
pub const LB_SETCURSEL: UINT = 0x0186;
pub const LB_GETCURSEL: UINT = 0x0188;
pub const LB_GETTEXT: UINT = 0x0189;
pub const LB_GETCOUNT: UINT = 0x018B;
pub const LB_SETITEMDATA: UINT = 0x019A;
pub const LB_GETITEMDATA: UINT = 0x0199;
pub const LB_SETITEMHEIGHT: UINT = 0x01A0;
pub const LB_ITEMFROMPOINT: UINT = 0x01A9;
pub const LB_SETTOPINDEX: UINT = 0x0197;
pub const LB_GETCARETINDEX: UINT = 0x019F;
pub const LB_SETCARETINDEX: UINT = 0x019E;
pub const LB_SELITEMRANGE: UINT = 0x019B;

pub const LBN_SELCHANGE: u16 = 1;
pub const LBN_DBLCLK: u16 = 2;

// ---------- 通知 ----------
pub const EN_CHANGE: u16 = 0x0300;
pub const EN_UPDATE: u16 = 0x0400;
pub const EN_SETFOCUS: u16 = 0x0100;
pub const EN_KILLFOCUS: u16 = 0x0200;

// ---------- 通用 ----------
pub const GWLP_WNDPROC: i32 = -4;
pub const GWLP_ID: i32 = -12;
pub const GWLP_USERDATA: i32 = -21;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SW_SHOW: i32 = 5;
pub const SW_RESTORE: i32 = 9;
pub const SW_SHOWNOACTIVATE: i32 = 4;

pub const SWP_NOSIZE: UINT = 0x0001;
pub const SWP_NOMOVE: UINT = 0x0002;
pub const SWP_NOZORDER: UINT = 0x0004;
pub const SWP_NOACTIVATE: UINT = 0x0010;
pub const SWP_SHOWWINDOW: UINT = 0x0040;
pub const SWP_FRAMECHANGED: UINT = 0x0020;

pub const HWND_TOP: HWND = null_hwnd_const(0);

const fn null_hwnd_const(_: usize) -> HWND {
    std::ptr::null_mut()
}

pub const SC_RESTORE: usize = 0xF120;
pub const SC_MINIMIZE: usize = 0xF020;
pub const SC_CLOSE: usize = 0xF060;

pub const MF_STRING: UINT = 0x0000;
pub const MF_SEPARATOR: UINT = 0x0800;
pub const MF_POPUP: UINT = 0x0010;
pub const MF_GRAYED: UINT = 0x0001;
pub const MF_CHECKED: UINT = 0x0008;
pub const MF_BYCOMMAND: UINT = 0x0000;

pub const TPM_RIGHTBUTTON: UINT = 0x0002;
pub const TPM_LEFTALIGN: UINT = 0x0000;
pub const TPM_TOPALIGN: UINT = 0x0000;
pub const TPM_NONOTIFY: UINT = 0x0080;
pub const TPM_RETURNCMD: UINT = 0x0100;

pub const MOD_ALT: UINT = 0x0001;
pub const MOD_CONTROL: UINT = 0x0002;
pub const MOD_SHIFT: UINT = 0x0004;
pub const MOD_WIN: UINT = 0x0008;
pub const MOD_NOREPEAT: UINT = 0x4000;

pub const FVIRTKEY: u8 = 0x01;
pub const FCONTROL: u8 = 0x08;
pub const FSHIFT: u8 = 0x04;
pub const FALT: u8 = 0x10;

pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_UP: u32 = 0x26;
pub const VK_DOWN: u32 = 0x28;
pub const VK_LEFT: u32 = 0x25;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_F1: u32 = 0x70;
pub const VK_F2: u32 = 0x71;
pub const VK_F3: u32 = 0x72;
pub const VK_F5: u32 = 0x74;
pub const VK_F11: u32 = 0x7A;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_APPS: u32 = 0x5D;

// ---------- 绘制 ----------
pub const DT_LEFT: UINT = 0x00000000;
pub const DT_TOP: UINT = 0x00000000;
pub const DT_CENTER: UINT = 0x00000001;
pub const DT_RIGHT: UINT = 0x00000002;
pub const DT_VCENTER: UINT = 0x00000004;
pub const DT_SINGLELINE: UINT = 0x00000020;
pub const DT_NOPREFIX: UINT = 0x00000800;
pub const DT_WORDBREAK: UINT = 0x00000010;
pub const DT_CALCRECT: UINT = 0x00000400;
pub const DT_END_ELLIPSIS: UINT = 0x00008000;
pub const DT_NOCLIP: UINT = 0x00000100;

pub const CS_VREDRAW: UINT = 0x0001;
pub const CS_HREDRAW: UINT = 0x0002;
pub const CS_DBLCLKS: UINT = 0x0008;

pub const TRANSPARENT: i32 = 1;
pub const OPAQUE: i32 = 2;

pub const COLOR_WINDOW: i32 = 5;
pub const COLOR_WINDOWTEXT: i32 = 8;
pub const COLOR_HIGHLIGHT: i32 = 13;
pub const COLOR_HIGHLIGHTTEXT: i32 = 14;
pub const COLOR_BTNFACE: i32 = 15;
pub const COLOR_GRAYTEXT: i32 = 17;
pub const COLOR_BTNSHADOW: i32 = 16;

pub const IDI_APPLICATION: usize = 32512;
pub const IDC_ARROW: usize = 32512;
pub const IDC_IBEAM: usize = 32513;
pub const IDC_SIZE: usize = 32640;

pub const WHITE_BRUSH: i32 = 0;
pub const LTGRAY_BRUSH: i32 = 1;
pub const BLACK_BRUSH: i32 = 4;
pub const NULL_BRUSH: i32 = 5;
pub const GRAY_BRUSH: i32 = 2;
pub const DEFAULT_GUI_FONT: i32 = 17;

pub const FW_NORMAL: i32 = 400;
pub const FW_BOLD: i32 = 700;

pub const DEFAULT_CHARSET: u8 = 1;
pub const OUT_DEFAULT_PRECIS: u8 = 0;
pub const CLIP_DEFAULT_PRECIS: u8 = 0;
pub const DEFAULT_QUALITY: u8 = 0;
pub const VARIABLE_PITCH: u8 = 2;
pub const FIXED_PITCH: u8 = 1;
pub const FF_DONTCARE: u8 = 0;

pub const SRCCOPY: UINT = 0x00CC0020;
pub const PATCOPY: UINT = 0x00F00021;
pub const BLACKNESS: UINT = 0x00000042;
pub const PS_SOLID: i32 = 0;

// ---------- GetOpenFileName ----------
pub const OFN_PATHMUSTEXIST: DWORD = 0x00000800;
pub const OFN_FILEMUSTEXIST: DWORD = 0x00001000;
pub const OFN_OVERWRITEPROMPT: DWORD = 0x00000002;
pub const OFN_EXPLORER: DWORD = 0x00080000;
pub const OFN_NOCHANGEDIR: DWORD = 0x00000008;

// ---------- 托盘 ----------
pub const NIM_ADD: UINT = 0;
pub const NIM_MODIFY: UINT = 1;
pub const NIM_DELETE: UINT = 2;
pub const NIF_MESSAGE: UINT = 0x00000001;
pub const NIF_ICON: UINT = 0x00000002;
pub const NIF_TIP: UINT = 0x00000004;
pub const NIF_SHOWTIP: UINT = 0x00000080;
pub const NIM_SETVERSION: UINT = 4;
pub const NOTIFYICON_VERSION_4: UINT = 4;
pub const WM_TRAYICON: UINT = WM_APP + 1;
pub const WM_LBUTTONDBLCLK_TRAY: UINT = 0x0203;
pub const WS_EX_TOPMOST: DWORD = 0x00000008;
pub const WS_EX_TOOLWINDOW: DWORD = 0x00000080;

// ---------- 常见错误码 ----------
pub const ERROR_ALREADY_EXISTS: DWORD = 183;

// =====================================================
// extern 声明
// =====================================================

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HMODULE;
    pub fn CreateMutexW(
        lpMutexAttributes: *mut c_void,
        bInitialOwner: BOOL,
        lpName: *const u16,
    ) -> HANDLE;
    pub fn GetLastError() -> DWORD;
    pub fn GetTickCount() -> DWORD;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
    pub fn MulDiv(nNumber: i32, nNumerator: i32, nDenominator: i32) -> i32;
    pub fn OpenProcess(dwDesiredAccess: DWORD, bInheritHandle: BOOL, dwProcessId: DWORD) -> HANDLE;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn QueryFullProcessImageNameW(
        hProcess: HANDLE,
        dwFlags: DWORD,
        lpExeName: *mut u16,
        lpdwSize: *mut DWORD,
    ) -> BOOL;
}

pub const PROCESS_QUERY_LIMITED_INFORMATION: DWORD = 0x1000;

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> ATOM;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn LoadIconW(hInstance: HINSTANCE, lpIconName: *const u16) -> HICON;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    pub fn SetCursor(hCursor: HCURSOR) -> HCURSOR;
    pub fn SetWindowTextA(hWnd: HWND, lpString: *const u8) -> BOOL;
    pub fn SendMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn PostMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn MoveWindow(hWnd: HWND, X: i32, Y: i32, W: i32, H: i32, bRepaint: BOOL) -> BOOL;
    pub fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        X: i32,
        Y: i32,
        cx: i32,
        cy: i32,
        uFlags: UINT,
    ) -> BOOL;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    pub fn IsWindowVisible(hWnd: HWND) -> BOOL;
    pub fn SetFocus(hWnd: HWND) -> HWND;
    pub fn GetFocus() -> HWND;
    pub fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> BOOL;
    pub fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    pub fn GetWindowTextLengthW(hWnd: HWND) -> i32;
    pub fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
    pub fn GetAncestor(hWnd: HWND, gaFlags: u32) -> HWND;
    pub fn SetParent(hWndChild: HWND, hWndNewParent: HWND) -> HWND;
    pub fn GetParent(hWnd: HWND) -> HWND;
    pub fn GetDlgItem(hDlg: HWND, nIDDlgItem: i32) -> HWND;
    pub fn IsWindow(hWnd: HWND) -> BOOL;
    pub fn DestroyWindow(hWnd: HWND) -> BOOL;
    pub fn EnableWindow(hWnd: HWND, bEnable: BOOL) -> BOOL;
    pub fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: UINT, lpTimerFunc: usize) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
    pub fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
    pub fn UpdateWindow(hWnd: HWND) -> BOOL;
    pub fn GetDlgCtrlID(hWnd: HWND) -> i32;
    pub fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: UINT) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: UINT, uIDNewItem: usize, lpNewItem: *const u16) -> BOOL;
    pub fn InsertMenuW(
        hMenu: HMENU,
        uPosition: UINT,
        uFlags: UINT,
        uIDNewItem: usize,
        lpNewItem: *const u16,
    ) -> BOOL;
    pub fn TrackPopupMenu(
        hMenu: HMENU,
        uFlags: UINT,
        x: i32,
        y: i32,
        nReserved: i32,
        hWnd: HWND,
        prcRect: *const RECT,
    ) -> BOOL;
    pub fn DestroyMenu(hMenu: HMENU) -> BOOL;
    pub fn CheckMenuItem(hMenu: HMENU, uIDCheckItem: UINT, uCheck: UINT) -> DWORD;
    pub fn CreateMenu() -> HMENU;
    pub fn SetMenu(hWnd: HWND, hMenu: HMENU) -> BOOL;
    pub fn DrawMenuBar(hWnd: HWND) -> BOOL;
    pub fn RegisterHotKey(hWnd: HWND, id: i32, fsModifiers: UINT, vk: UINT) -> BOOL;
    pub fn UnregisterHotKey(hWnd: HWND, id: i32) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn GetKeyboardLayout(idThread: DWORD) -> isize;
    pub fn GetKeyboardLayoutNameW(pwszKLID: *mut u16) -> BOOL;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn ScreenToClient(hWnd: HWND, lpPoint: *mut POINT) -> BOOL;
    pub fn ClientToScreen(hWnd: HWND, lpPoint: *mut POINT) -> BOOL;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn TrackMouseEvent(lpEventTrack: *const TRACKMOUSEEVENT) -> BOOL;
    pub fn SetCapture(hWnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> BOOL;
    pub fn GetCapture() -> HWND;
    pub fn MessageBeep(uType: UINT) -> BOOL;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn GetSysColorBrush(nIndex: i32) -> HBRUSH;
    pub fn GetSysColor(nIndex: i32) -> DWORD;
    pub fn CreatePopupMenuW() -> HMENU;
    pub fn SetWindowLongW(hWnd: HWND, nIndex: i32, dwNewLong: i32) -> i32;
    pub fn GetWindowLongW(hWnd: HWND, nIndex: i32) -> i32;
    pub fn IsZoomed(hWnd: HWND) -> BOOL;
    pub fn WaitMessage() -> BOOL;
    pub fn GetDpiForWindow(hWnd: HWND) -> UINT;
    pub fn GetDpiForSystem() -> UINT;
    pub fn SetProcessDpiAwarenessContext(value: isize) -> BOOL;
    pub fn PeekMessageW(
        lpMsg: *mut MSG,
        hWnd: HWND,
        wMsgFilterMin: UINT,
        wMsgFilterMax: UINT,
        wRemoveMsg: UINT,
    ) -> BOOL;
    pub fn RedrawWindow(hWnd: HWND, lprcUpdate: *const RECT, hrgnUpdate: *mut std::ffi::c_void, flags: UINT) -> BOOL;
    pub fn MapWindowPoints(
        hWndFrom: HWND,
        hWndTo: HWND,
        lpPoints: *mut POINT,
        cPoints: UINT,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    pub fn GetStockObject(i: i32) -> HGDIOBJ;
    pub fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: DWORD,
        bUnderline: DWORD,
        bStrikeOut: DWORD,
        iCharSet: DWORD,
        iOutPrecision: DWORD,
        iClipPrecision: DWORD,
        iQuality: DWORD,
        iPitchAndFamily: DWORD,
        pszFaceName: *const u16,
    ) -> HFONT;
    pub fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    pub fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    pub fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    pub fn FrameRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    pub fn Rectangle(hDC: HDC, left: i32, top: i32, right: i32, bottom: i32) -> BOOL;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn GetBkColor(hdc: HDC) -> COLORREF;
    pub fn GetTextColor(hdc: HDC) -> COLORREF;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn TextOutW(hdc: HDC, x: i32, y: i32, lpString: *const u16, c: i32) -> BOOL;
    pub fn DrawTextW(
        hdc: HDC,
        lpchText: *const u16,
        cchText: i32,
        lpRect: *mut RECT,
        format: UINT,
    ) -> i32;
    pub fn GetTextExtentPoint32W(hdc: HDC, lpString: *const u16, c: i32, lpSize: *mut SIZE) -> BOOL;
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, cx: i32, cy: i32) -> HBITMAP;
    pub fn BitBlt(
        hdc: HDC,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: HDC,
        x1: i32,
        y1: i32,
        rop: UINT,
    ) -> BOOL;
    pub fn PatBlt(hdc: HDC, x: i32, y: i32, w: i32, h: i32, rop: UINT) -> BOOL;
    pub fn MoveToEx(hdc: HDC, x: i32, y: i32, lppt: *mut POINT) -> BOOL;
    pub fn LineTo(hdc: HDC, x: i32, y: i32) -> BOOL;
    pub fn CreatePen(iStyle: i32, cWidth: i32, color: COLORREF) -> HGDIOBJ;
    pub fn CreateFontIndirectW(lplf: *const LOGFONTW) -> HFONT;
    pub fn GetObjectW(h: HGDIOBJ, c: i32, pv: *mut c_void) -> i32;
    pub fn RoundRect(
        hdc: HDC,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> BOOL;
    pub fn CreatePenIndirect(plpen: *const LOGPEN) -> HGDIOBJ;
    pub fn SelectBrush(hdc: HDC, hbr: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn Ellipse(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> BOOL;
    pub fn GetClipBox(hdc: HDC, lprc: *mut RECT) -> i32;
    pub fn IntersectClipRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    pub fn SelectClipRgn(hdc: HDC, hrgn: *mut c_void) -> i32;
    pub fn SetScrollInfo(hwnd: HWND, fnBar: i32, lpsi: *const SCROLLINFO, fRedraw: BOOL) -> i32;
    pub fn GetScrollInfo(hwnd: HWND, fnBar: i32, lpsi: *mut SCROLLINFO) -> BOOL;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SCROLLINFO {
    pub cbSize: u32,
    pub fMask: u32,
    pub nMin: i32,
    pub nMax: i32,
    pub nPage: u32,
    pub nPos: i32,
    pub nTrackPos: i32,
}

pub const SB_VERT: i32 = 1;
pub const SB_LINEUP: u32 = 0;
pub const SB_LINEDOWN: u32 = 1;
pub const SB_PAGEUP: u32 = 2;
pub const SB_PAGEDOWN: u32 = 3;
pub const SB_THUMBTRACK: u32 = 5;
pub const SB_BOTTOM: u32 = 7;
pub const SB_ENDSCROLL: u32 = 8;
pub const SIF_RANGE: u32 = 0x0001;
pub const SIF_PAGE: u32 = 0x0002;
pub const SIF_POS: u32 = 0x0004;
pub const SIF_TRACKPOS: u32 = 0x0010;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LOGPEN {
    pub lopnStyle: u32,
    pub lopnWidth: POINT,
    pub lopnColor: COLORREF,
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: DWORD, lpData: *const NOTIFYICONDATAW) -> BOOL;
    pub fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> isize;
    pub fn ExtractIconExW(
        lpszFile: *const u16,
        nIconIndex: i32,
        phiconLarge: *mut HICON,
        phiconSmall: *mut HICON,
        nIcons: UINT,
    ) -> UINT;
    pub fn DragAcceptFiles(hWnd: HWND, fAccept: BOOL);
    pub fn DragQueryFileW(hDrop: HDROP, iFile: UINT, lpszFile: *mut u16, cch: UINT) -> UINT;
    pub fn DragFinish(hDrop: HDROP);
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    pub fn GetOpenFileNameW(lpofn: *mut OPENFILENAMEW) -> BOOL;
    pub fn GetSaveFileNameW(lpofn: *mut OPENFILENAMEW) -> BOOL;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    pub fn InitCommonControlsEx(picce: *const INITCOMMONCONTROLSEX) -> BOOL;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct INITCOMMONCONTROLSEX {
    pub dwSize: DWORD,
    pub dwICC: DWORD,
}

pub const ICC_WIN95_CLASSES: u32 = 0x000000FF;

// ---------- GetWindow 子窗口 ----------
pub const GW_CHILD: u32 = 5;

// ---------- DPI ----------
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

// =====================================================
// 便捷包装
// =====================================================

static mut SINGLE_MUTEX: HANDLE = std::ptr::null_mut();

/// 单实例互斥：锁名由 exe 所在目录的规范化路径决定，不同文件夹的便携副本可同时运行。
/// 拿不到（本目录已有实例）返回 false。
pub fn take_single_instance_mutex(key: &str) -> bool {
    unsafe {
        let name: Vec<u16> = crate::util::w(key);
        let h = CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr());
        if h.is_null() {
            return true; // 创建失败不阻塞启动
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return false;
        }
        SINGLE_MUTEX = h;
        true
    }
}

/// 取某个窗口所属进程的可执行文件全路径（用于确认唤醒目标确实是同一份便携副本）
pub fn window_exe_path(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid: DWORD = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut sz: DWORD = buf.len() as DWORD;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut sz);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        buf.truncate(sz as usize);
        Some(String::from_utf16_lossy(&buf))
    }
}

pub fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let p = std::path::Path::new(s);
        let d = p.parent().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        std::fs::canonicalize(&d).map(|c| c.to_string_lossy().to_lowercase()).unwrap_or(d)
    };
    norm(a) == norm(b)
}

/// UTF-8 → null 结尾 UTF-16
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// null 结尾 UTF-16 → String
pub fn from_w(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let mut len = 0isize;
        while *ptr.offset(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len as usize))
    }
}

pub fn get_window_text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (n + 1) as usize];
        let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), n + 1);
        String::from_utf16_lossy(&buf[..got as usize])
    }
}

pub fn set_window_text(hwnd: HWND, s: &str) {
    let w = w(s);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

pub fn client_rect(hwnd: HWND) -> RECT {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut r);
        r
    }
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }
}

pub fn msgbox_yesno(hwnd: HWND, title: &str, text: &str) -> bool {
    unsafe {
        let t = w(title);
        let b = w(text);
        MessageBoxW(hwnd, b.as_ptr(), t.as_ptr(), 0x00000004 /* MB_YESNO */) == 6 /* IDYES */
    }
}

pub fn msgbox_info(hwnd: HWND, title: &str, text: &str) {
    unsafe {
        let t = w(title);
        let b = w(text);
        MessageBoxW(hwnd, b.as_ptr(), t.as_ptr(), 0x00000040 /* MB_ICONINFORMATION */);
    }
}

pub fn send_msg(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { SendMessageW(hwnd, msg, wp, lp) }
}

pub fn post_msg(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> bool {
    unsafe { PostMessageW(hwnd, msg, wp, lp) != 0 }
}

// ---------- 追加 Win32 声明（数据与核心功能修复） ----------
pub const MOVEFILE_REPLACE_EXISTING: DWORD = 0x00000001;
pub const MOVEFILE_WRITE_THROUGH: DWORD = 0x00000008;
pub const CP_ACP: UINT = 0;
pub const CP_UTF8: UINT = 65001;

pub const WM_GETTEXT: UINT = 0x000D;
pub const WM_GETTEXTLENGTH: UINT = 0x000E;
pub const WM_NCCREATE: UINT = 0x0081;
pub const EM_UNDO: UINT = 0x00C7;
pub const EC_LEFTMARGIN: WPARAM = 1;
pub const EC_RIGHTMARGIN: WPARAM = 2;

pub const VK_BACK: u32 = 0x08;
pub const VK_SHIFT: u32 = 0x10;
pub const MB_YESNO: UINT = 0x00000004;
pub const MB_YESNOCANCEL: UINT = 0x00000003;
pub const MB_ICONWARNING: UINT = 0x00000030;
pub const MB_ICONQUESTION: UINT = 0x00000020;
pub const MB_DEFBUTTON2: UINT = 0x00000100;
pub const BS_DEFPUSHBUTTON: UINT = 0x00000001;
pub const IDC_SIZEWE: usize = 32644;
pub const IDC_HAND: usize = 32649;
pub const IDC_SIZENS: usize = 32645;
pub const EM_EMPTYUNDOBUFFER: UINT = 0x045B;
pub const IDOK: WPARAM = 1;
pub const IDCANCEL: WPARAM = 2;
pub const IDYES: WPARAM = 6;
pub const IDNO: WPARAM = 7;
pub const GWL_STYLE: i32 = -16;
pub const CW_USEDEFAULT: i32 = -2147483648i32;
pub const GWL_WNDPROC: i32 = -4;
pub const ODA_DRAWENTIRE: u32 = 0x0001;
pub const OFN_ALLOWMULTISELECT: DWORD = 0x00000200;
pub const OFN_HIDEREADONLY: DWORD = 0x00000004;
pub const DLGC_WANTALLKEYS: UINT = 0x0004;
pub const MF_POPUP_FLAGS: UINT = 0x0010;
pub const TF_SFTAG: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct WINDOWPLACEMENT {
    pub length: UINT,
    pub flags: UINT,
    pub showCmd: UINT,
    pub ptMinPosition: POINT,
    pub ptMaxPosition: POINT,
    pub rcNormalPosition: RECT,
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetWindowPlacement(hWnd: HWND, lpwndpl: *mut WINDOWPLACEMENT) -> BOOL;
    pub fn SetWindowPlacement(hWnd: HWND, lpwndpl: *const WINDOWPLACEMENT) -> BOOL;
    pub fn EnumChildWindows(
        hWndParent: HWND,
        lpEnumFunc: Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>,
        lParam: LPARAM,
    ) -> BOOL;
    pub fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
    pub fn SystemParametersInfoW(uiAction: UINT, uiParam: UINT, pvParam: *mut std::ffi::c_void, fWinIni: UINT) -> BOOL;
}

pub const GA_ROOT: u32 = 2;
pub const BS_AUTOCHECKBOX: UINT = 0x00000003;
pub const BS_AUTORADIOBUTTON: UINT = 0x00000009;
pub const BM_SETCHECK: UINT = 0x00F1;
pub const BM_GETCHECK: UINT = 0x00F0;
pub const BST_CHECKED: WPARAM = 1;
pub const CB_ADDSTRING: UINT = 0x0143;
pub const CB_SETCURSEL: UINT = 0x014E;
pub const CB_GETCURSEL: UINT = 0x0147;
pub const CBN_SELCHANGE: usize = 1;
pub const CBS_DROPDOWNLIST: UINT = 0x0003;

#[link(name = "uxtheme")]
unsafe extern "system" {
    pub fn SetWindowTheme(hwnd: HWND, pszSubAppName: *const u16, pszSubIdList: *const u16) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    pub fn DwmSetWindowAttribute(
        hwnd: HWND,
        dwAttribute: DWORD,
        pvAttribute: *const c_void,
        cbAttribute: DWORD,
    ) -> i32;
}

pub const DWMWA_USE_IMMERSIVE_DARK_MODE: DWORD = 20;
pub const HKEY_CURRENT_USER: HANDLE = (-2147483647isize) as HANDLE;
pub const KEY_READ: DWORD = 0x20019;
pub const REG_SZ: DWORD = 1;

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegOpenKeyExW(
        hKey: HANDLE,
        lpSubKey: *const u16,
        ulOptions: DWORD,
        samDesired: DWORD,
        phkResult: *mut HANDLE,
    ) -> i32;
    pub fn RegQueryValueExW(
        hKey: HANDLE,
        lpValueName: *const u16,
        lpReserved: *mut DWORD,
        lpType: *mut DWORD,
        lpData: *mut u8,
        lpcbData: *mut DWORD,
    ) -> i32;
    pub fn RegCloseKey(hKey: HANDLE) -> i32;
}
pub const WS_EX_CONTROLPARENT_BITS: u32 = 0x00010000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MONITORINFO {
    pub cbSize: DWORD,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: DWORD,
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn MonitorFromRect(lprc: *const RECT, dwFlags: DWORD) -> *mut c_void;
    pub fn GetMonitorInfoW(hMonitor: *mut c_void, lpmi: *mut MONITORINFO) -> BOOL;
    pub fn EnumDisplayMonitors(
        hdc: HDC,
        lprcClip: *const RECT,
        lpfnEnum: unsafe extern "system" fn(*mut c_void, HDC, *mut RECT, isize) -> BOOL,
        dwData: isize,
    ) -> BOOL;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn Beep(dwFreq: DWORD, dwDuration: DWORD) -> BOOL;
    pub fn MoveFileExW(
        lpExistingFileName: *const u16,
        lpNewFileName: *const u16,
        dwFlags: DWORD,
    ) -> BOOL;
    pub fn MultiByteToWideChar(
        CodePage: UINT,
        dwFlags: DWORD,
        lpMultiByteStr: *const u8,
        cbMultiByte: i32,
        lpWideCharStr: *mut u16,
        cchWideChar: i32,
    ) -> i32;
    pub fn SystemTimeToTzSpecificLocalTime(
        lpTimeZoneInformation: *mut c_void,
        lpUniversalTime: *const SYSTEMTIME,
        lpLocalTime: *mut SYSTEMTIME,
    ) -> BOOL;
    pub fn FileTimeToSystemTime(
        lpFileTime: *const u32,
        lpSystemTime: *mut SYSTEMTIME,
    ) -> BOOL;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FILETIME {
    pub dwLowDateTime: u32,
    pub dwHighDateTime: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn TzSpecificLocalTimeToSystemTime(
        lpTimeZoneInformation: *mut c_void,
        lpLocalTime: *const SYSTEMTIME,
        lpUniversalTime: *mut SYSTEMTIME,
    ) -> BOOL;
    pub fn SystemTimeToFileTime(lpSystemTime: *const SYSTEMTIME, lpFileTime: *mut FILETIME) -> BOOL;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn CallWindowProcW(
        lpPrevWndFunc: isize,
        hWnd: HWND,
        Msg: UINT,
        wParam: WPARAM,
        lParam: LPARAM,
    ) -> LRESULT;
    pub fn GetKeyState(nVirtKey: i32) -> i16;
    pub fn IsDialogMessageW(hDlg: HWND, lpMsg: *mut MSG) -> BOOL;
    pub fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> HWND;
    pub fn FindWindowExW(hWndParent: HWND, hWndChildAfter: HWND, lpszClass: *const u16, lpszWindow: *const u16) -> HWND;
    pub fn RegisterWindowMessageW(lpString: *const u16) -> UINT;
    pub fn PtInRect(lprc: *const RECT, pt: POINT) -> BOOL;
    pub fn IsIconic(hWnd: HWND) -> BOOL;
    pub fn EnumWindows(lpEnumFunc: Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>, lParam: LPARAM) -> BOOL;
    pub fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut DWORD) -> DWORD;
}


