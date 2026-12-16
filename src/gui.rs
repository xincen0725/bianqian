// 主界面构建：主窗口 + 子控件 + 布局
// 无系统按钮：工具栏由主窗口客户区自绘
use crate::controls as C;
use crate::winapi_glue as w;

#[derive(Clone)]
pub struct MainUi {
    pub hwnd: w::HWND,
    pub search: w::HWND,
    pub list: w::HWND,
    pub tags: w::HWND,
    pub edit: w::HWND,
    pub preview: w::HWND,
    pub status: w::HWND,
}

pub const TOOLBAR_H: i32 = 40;
pub const SEARCH_H: i32 = 26;
pub const STATUS_H: i32 = 22;

static mut MAIN_UI_HWND: w::HWND = std::ptr::null_mut();
static mut UI_BOX: Option<Box<MainUi>> = None;

/// 供全局热键等无句柄上下文处取主窗
pub fn global_hwnd() -> Option<w::HWND> {
    unsafe {
        if MAIN_UI_HWND.is_null() {
            None
        } else {
            Some(MAIN_UI_HWND)
        }
    }
}

pub fn ensure_inputbox_helpers() {}

impl MainUi {
    /// 绝对定位：主窗口句柄唯一
    pub fn build() -> Result<(), String> {
        C::init();
        let hinst = unsafe { w::GetModuleHandleW(std::ptr::null()) };

        crate::wndproc::register_classes(hinst);

        let (wx, wy, ww, wh) = crate::app::with(|st| {
            (st.prefs.win_x, st.prefs.win_y, st.prefs.win_w, st.prefs.win_h)
        });

        let title = w::w("便签");
        let class = w::w("BIANQIAN_MAIN");
        let hwnd = unsafe {
            w::CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                w::WS_OVERLAPPEDWINDOW | w::WS_CLIPCHILDREN,
                wx,
                wy,
                ww.max(640),
                wh.max(420),
                w::NULL_HWND,
                w::NULL_MENU,
                hinst,
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            return Err("主窗口创建失败".into());
        }

        unsafe {
            UI_BOX = Some(Box::new(Self {
                hwnd,
                search: std::ptr::null_mut(),
                list: std::ptr::null_mut(),
                tags: std::ptr::null_mut(),
                edit: std::ptr::null_mut(),
                preview: std::ptr::null_mut(),
                status: std::ptr::null_mut(),
            }));
            MAIN_UI_HWND = hwnd;
        }

        ui().create_children(hinst);

        unsafe {
            w::ShowWindow(hwnd, w::SW_SHOW);
            w::UpdateWindow(hwnd);
        }
        ui().layout();
        ui().rebuild_list(false);
        ui().rebuild_tags();
        // 启动即打开第一条便签（否则首屏编辑器空白）
        let first = crate::app::with(|st| st.visible().first().map(|n| n.file.clone()));
        if let Some(f) = first {
            crate::app::with(|st| st.open_note(&f));
            let body = crate::app::with(|st| st.body.clone());
            unsafe {
                w::set_window_text(ui().edit, &body);
                w::send_msg(ui().list, w::LB_SETCURSEL, 0, 0);
            }
        }
        ui().sync_title();
        Ok(())
    }

    pub fn from_hwnd(_hwnd: w::HWND) -> &'static MainUi {
        ui()
    }

    fn create_children(&mut self, hinst: w::HINSTANCE) {
        let hwnd = self.hwnd;
        unsafe {
            // 搜索框（placeholder 提示）
            self.search = w::CreateWindowExW(
                w::WS_EX_CLIENTEDGE,
                w::w("EDIT").as_ptr(),
                std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_LEFT,
                0, 0, 10, 10,
                hwnd,
                C::ID_SEARCH as *mut std::ffi::c_void,
                hinst,
                std::ptr::null_mut(),
            );
            w::send_msg(self.search, 0x0030 /* WM_SETFONT */, C::font_ui() as usize, 1);
            w::send_msg(self.search, w::EM_SETCUEBANNER, 1, w::w("搜索标题或标签…").as_ptr() as isize);

            // 便签列表（主窗口自绘）
            self.list = w::CreateWindowExW(
                w::WS_EX_CLIENTEDGE,
                w::w("LISTBOX").as_ptr(),
                std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::LBS_NOTIFY | w::LBS_OWNERDRAWFIXED | w::LBS_NOINTEGRALHEIGHT | w::WS_VSCROLL,
                0, 0, 10, 10,
                hwnd,
                C::ID_LIST as *mut std::ffi::c_void,
                hinst,
                std::ptr::null_mut(),
            );
            w::send_msg(self.list, w::LB_SETITEMHEIGHT, 0, crate::draw::note_item_height() as isize);

            // 标签面板（自绘子窗口）
            self.tags = w::CreateWindowExW(
                0,
                w::w("BIANQIAN_PANEL").as_ptr(),
                std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_CLIPSIBLINGS,
                0, 0, 10, 10,
                hwnd,
                C::ID_TAGS as *mut std::ffi::c_void,
                hinst,
                std::ptr::null_mut(),
            );

            // 编辑器（纯 EDIT 多行）
            self.edit = w::CreateWindowExW(
                0,
                w::w("EDIT").as_ptr(),
                std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::WS_VSCROLL | w::ES_MULTILINE | w::WS_BORDER | w::ES_LEFT | w::ES_WANTRETURN,
                0, 0, 10, 10,
                hwnd,
                C::ID_EDIT as *mut std::ffi::c_void,
                hinst,
                std::ptr::null_mut(),
            );
            w::send_msg(self.edit, 0x0030, C::font_edit() as usize, 1);
            w::send_msg(self.edit, w::EM_LIMITTEXT, 0, 0);

            // 预览面板（自绘）
            self.preview = w::CreateWindowExW(
                0,
                w::w("BIANQIAN_PANEL").as_ptr(),
                std::ptr::null(),
                w::WS_CHILD | w::WS_CLIPSIBLINGS,
                0, 0, 10, 10,
                hwnd,
                C::ID_PREVIEW as *mut std::ffi::c_void,
                hinst,
                std::ptr::null_mut(),
            );

            // 状态栏
            self.status = w::CreateWindowExW(
                0,
                w::w("STATIC").as_ptr(),
                w::w("就绪").as_ptr(),
                w::WS_CHILD | w::WS_VISIBLE,
                0, 0, 10, 10,
                hwnd,
                C::ID_STATUS as *mut std::ffi::c_void,
                hinst,
                std::ptr::null_mut(),
            );
            w::send_msg(self.status, 0x0030, C::font_ui() as usize, 1);
        }
    }

    /// 依据客户区与 prefs 重排子控件
    pub fn layout(&self) {
        unsafe {
            let rc = w::client_rect(self.hwnd);
            let (list_w, tag_w) = crate::app::with(|st| (st.prefs.list_w, st.prefs.tag_w));
            let list_w = list_w.clamp(160, (rc.w() - 260).max(160));
            let tag_w2 = tag_w.clamp(0, 200);

            let ed_x = list_w + tag_w2;
            let ed_w = (rc.w() - ed_x).max(120);

            // 搜索框
            w::MoveWindow(self.search, 6, TOOLBAR_H + 2, list_w - 12, SEARCH_H, 1);
            // 列表
            w::MoveWindow(
                self.list,
                0,
                TOOLBAR_H + SEARCH_H + 6,
                list_w,
                (rc.h() - TOOLBAR_H - SEARCH_H - STATUS_H - 6).max(80),
                1,
            );
            // 标签
            if tag_w2 > 0 {
                w::ShowWindow(self.tags, w::SW_SHOW);
                w::MoveWindow(self.tags, list_w, TOOLBAR_H, tag_w2, (rc.h() - TOOLBAR_H - STATUS_H).max(80), 1);
            } else {
                w::ShowWindow(self.tags, w::SW_HIDE);
            }
            // 编辑 / 预览
            let previewing = crate::app::with(|st| st.previewing);
            if previewing {
                w::ShowWindow(self.edit, w::SW_HIDE);
                w::ShowWindow(self.preview, w::SW_SHOW);
                w::MoveWindow(self.preview, ed_x, TOOLBAR_H, ed_w, (rc.h() - TOOLBAR_H - STATUS_H).max(80), 1);
            } else {
                w::ShowWindow(self.preview, w::SW_HIDE);
                w::ShowWindow(self.edit, w::SW_SHOW);
                w::MoveWindow(self.edit, ed_x, TOOLBAR_H, ed_w, (rc.h() - TOOLBAR_H - STATUS_H).max(80), 1);
            }
            // 状态栏
            w::MoveWindow(self.status, 0, rc.h() - STATUS_H, rc.w(), STATUS_H, 1);
        }
    }

    pub fn rebuild_list(&self, keep_sel: bool) {
        crate::wndproc::refresh_list(self, keep_sel);
    }

    pub fn rebuild_tags(&self) {
        unsafe {
            w::InvalidateRect(self.tags, std::ptr::null(), 1);
        }
    }

    pub fn set_status(&self, s: &str) {
        crate::app::with(|st| st.status = s.to_string());
        unsafe {
            w::set_window_text(self.status, s);
        }
    }

    pub fn refresh_all(&self) {
        self.rebuild_list(false);
        self.rebuild_tags();
        self.layout();
        unsafe {
            w::InvalidateRect(self.hwnd, std::ptr::null(), 1);
        }
    }

    pub fn sync_title(&self) {
        let title = crate::app::with(|st| {
            st.open_file
                .as_ref()
                .and_then(|f| st.note_by_file(f))
                .map(|n| format!("便签 - {}", n.title))
                .unwrap_or_else(|| "便签".into())
        });
        unsafe {
            w::set_window_text(self.hwnd, &title);
        }
    }
}

pub fn ui() -> &'static mut MainUi {
    let p = std::ptr::addr_of_mut!(UI_BOX);
    unsafe {
        (*p)
            .as_mut()
            .expect("UI 未初始化")
    }
}