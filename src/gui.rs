// 主界面构建：主窗口 + 自绘卡片列表 + 标签抽屉 + 文档标题栏 + 编辑器/预览 + 自绘状态栏
use crate::controls as C;
use crate::winapi_glue as w;

#[derive(Clone)]
pub struct MainUi {
    pub hwnd: w::HWND,
    pub search: w::HWND,
    /// 自绘卡片列表面板（不再是原生 LISTBOX）
    pub list: w::HWND,
    pub tags: w::HWND,
    pub docbar: w::HWND,
    pub edit: w::HWND,
    pub preview: w::HWND,
    /// 文内查找条（默认隐藏，Ctrl+F 唤起）
    pub find_edit: w::HWND,
    pub find_prev: w::HWND,
    pub find_next: w::HWND,
    pub find_close: w::HWND,
}

pub const TOOLBAR_H: i32 = 44;
pub const SEARCH_H: i32 = 30;
pub const STATUS_H: i32 = 26;
pub const TAG_HEADER_H: i32 = 30;
/// 文内查找条高度（贴在文档标题栏右侧，展开时把文档栏撑高）
pub const FIND_H: i32 = 26;

/// 按主窗口当前 DPI 缩放逻辑像素（96 DPI 时 1:1）
// dpi_scale 使用 current_dpi() 统一定义见上方

pub fn toolbar_h() -> i32 { dpi_scale(TOOLBAR_H) }
pub fn status_h() -> i32 { dpi_scale(STATUS_H) }
pub fn tag_header_h() -> i32 { dpi_scale(TAG_HEADER_H) }
pub fn find_h() -> i32 { dpi_scale(FIND_H) }

static mut MAIN_UI_HWND: w::HWND = std::ptr::null_mut();
static mut UI_BOX: Option<Box<MainUi>> = None;
static CURRENT_DPI: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(96);

pub fn set_current_dpi(dpi: i32) {
    CURRENT_DPI.store(if dpi <= 0 { 96 } else { dpi }, std::sync::atomic::Ordering::SeqCst);
}

pub fn current_dpi() -> i32 {
    CURRENT_DPI.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn dpi_scale(v: i32) -> i32 {
    (v as i64 * current_dpi() as i64 / 96) as i32
}

pub fn global_hwnd() -> Option<w::HWND> {
    unsafe {
        if MAIN_UI_HWND.is_null() {
            None
        } else {
            Some(MAIN_UI_HWND)
        }
    }
}

impl MainUi {
    pub fn build() -> Result<(), String> {
        C::init();
        let hinst = unsafe { w::GetModuleHandleW(std::ptr::null()) };

        // 按偏好初始化深浅色主题
        let dark = crate::wndproc::resolve_dark_mode(crate::app::with(|st| st.prefs.dark_mode));
        C::set_dark_mode(dark);

        crate::wndproc::register_classes(hinst);
        crate::quicknote::register_class(hinst);
        crate::remindui::register_class(hinst);
        crate::sticker::register_class(hinst);
        crate::outline::register_class(hinst);

        let (wx, wy, ww, wh) = crate::app::with(|st| {
            crate::wndproc::sanitize_window_pos(st.prefs.win_x, st.prefs.win_y, st.prefs.win_w, st.prefs.win_h)
        });

        let title = w::w("便签");
        let class = w::w("BIANQIAN_MAIN");
        let hwnd = unsafe {
            w::CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                w::WS_OVERLAPPEDWINDOW | w::WS_CLIPCHILDREN,
                wx, wy, ww.max(680), wh.max(460),
                w::NULL_HWND, w::NULL_MENU, hinst, std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            return Err("主窗口创建失败".into());
        }
        let init_dpi = unsafe { w::GetDpiForWindow(hwnd) } as i32;
        set_current_dpi(if init_dpi > 0 { init_dpi } else { 96 });
        C::rebuild_fonts_for_dpi(current_dpi());

        unsafe {
            UI_BOX = Some(Box::new(Self {
                hwnd,
                search: std::ptr::null_mut(),
                list: std::ptr::null_mut(),
                tags: std::ptr::null_mut(),
                docbar: std::ptr::null_mut(),
                edit: std::ptr::null_mut(),
                preview: std::ptr::null_mut(),
                find_edit: std::ptr::null_mut(),
                find_prev: std::ptr::null_mut(),
                find_next: std::ptr::null_mut(),
                find_close: std::ptr::null_mut(),
            }));
            MAIN_UI_HWND = hwnd;
        }

        ui().create_children(hinst);
        // 启动即按偏好套用深色标题栏/编辑器主题（原先只在运行中切换主题时调用，导致深色偏好启动时标题栏发白）
        crate::wndproc::apply_theme_mode(hwnd);

        unsafe {
            w::ShowWindow(hwnd, w::SW_SHOW);
            w::UpdateWindow(hwnd);
        }
        crate::wndproc::subclass_controls();
        ui().layout();
        ui().rebuild_list(true);
        ui().rebuild_tags();

        let first = crate::app::with(|st| st.visible().first().map(|n| n.file.clone()));
        if let Some(f) = first {
            crate::app::with(|st| st.open_note(&f));
            let body = crate::app::with(|st| st.body.clone());
            unsafe {
                w::set_window_text(ui().edit, &crate::util::to_crlf(&body));
                w::send_msg(ui().edit, w::EM_SETMODIFY, 0, 0);
            }
        }
        ui().sync_title();
        ui().redraw_all();
        Ok(())
    }

    fn create_children(&mut self, hinst: w::HINSTANCE) {
        let hwnd = self.hwnd;
        unsafe {
            self.search = w::CreateWindowExW(
                0, w::w("EDIT").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::ES_LEFT,
                0, 0, 10, 10, hwnd, C::ID_SEARCH as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );
            w::send_msg(self.search, 0x0030, C::font_ui() as usize, 1);
            w::send_msg(self.search, w::EM_SETCUEBANNER, 1, w::w("搜索全文或 #标签…").as_ptr() as isize);
            w::send_msg(self.search, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (10 & 0xFFFF) | ((26 & 0xFFFF) << 16));

            self.list = w::CreateWindowExW(
                0, w::w("BIANQIAN_LISTVIEW").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::WS_CLIPSIBLINGS,
                0, 0, 10, 10, hwnd, C::ID_LIST as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );

            self.tags = w::CreateWindowExW(
                0, w::w("BIANQIAN_PANEL").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_CLIPSIBLINGS,
                0, 0, 10, 10, hwnd, C::ID_TAGS as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );

            self.docbar = w::CreateWindowExW(
                0, w::w("BIANQIAN_DOCBAR").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_CLIPSIBLINGS,
                0, 0, 10, 10, hwnd, C::ID_DOCBAR as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );

            self.edit = w::CreateWindowExW(
                0, w::w("EDIT").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_VISIBLE | w::WS_TABSTOP | w::WS_VSCROLL | w::WS_CLIPSIBLINGS | w::ES_MULTILINE | w::ES_LEFT | w::ES_WANTRETURN | w::ES_AUTOVSCROLL,
                0, 0, 10, 10, hwnd, C::ID_EDIT as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );
            w::send_msg(self.edit, 0x0030, C::font_edit() as usize, 1);
            w::send_msg(self.edit, w::EM_LIMITTEXT, 0, 0);
            w::send_msg(self.edit, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (16 & 0xFFFF) | ((16 & 0xFFFF) << 16));

            self.preview = w::CreateWindowExW(
                0, w::w("BIANQIAN_PREVIEW").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_CLIPSIBLINGS,
                0, 0, 10, 10, hwnd, C::ID_PREVIEW_PANEL as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );

            // 文内查找条：默认隐藏，Ctrl+F 唤起。放在文档标题栏右侧，不额外占正文高度。
            self.find_edit = w::CreateWindowExW(
                w::WS_EX_CLIENTEDGE, w::w("EDIT").as_ptr(), std::ptr::null(),
                w::WS_CHILD | w::WS_TABSTOP | w::ES_LEFT | w::ES_AUTOHSCROLL,
                0, 0, 10, 10, hwnd, C::ID_FIND_EDIT as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
            );
            if self.find_edit.is_null() {
                // 创建失败不阻塞启动，但要让上层知道查找条不可用
                w::set_window_text(hwnd, "便签【警告】文内查找控件创建失败");
            } else {
                w::send_msg(self.find_edit, w::WM_SETFONT, C::font_ui() as usize, 1);
                // cue banner 的字符串必须活到调用期间：先绑定到局部变量，不能依赖临时值
                let cue = w::w("查找正文… Enter 下一个");
                w::send_msg(self.find_edit, w::EM_SETCUEBANNER, 1, cue.as_ptr() as isize);
                w::send_msg(self.find_edit, w::EM_SETMARGINS, w::EC_LEFTMARGIN | w::EC_RIGHTMARGIN, (8 & 0xFFFF) | ((8 & 0xFFFF) << 16));
            }

            let mk_btn = |id: usize, label: &str| -> w::HWND {
                let b = w::CreateWindowExW(
                    0, w::w("BUTTON").as_ptr(), w::w(label).as_ptr(),
                    w::WS_CHILD | w::WS_TABSTOP | w::BS_PUSHBUTTON,
                    0, 0, 10, 10, hwnd, id as *mut std::ffi::c_void, hinst, std::ptr::null_mut(),
                );
                w::send_msg(b, w::WM_SETFONT, C::font_ui() as usize, 1);
                b
            };
            self.find_prev = mk_btn(C::ID_FIND_PREV, "上一个");
            self.find_next = mk_btn(C::ID_FIND_NEXT, "下一个");
            self.find_close = mk_btn(C::ID_FIND_CLOSE, "×");

            // 启动日志记录查找条四件套的创建结果，便于排查「控件不存在」这类问题
            crate::io::append_log(&crate::storage_models::LogLine {
                at: crate::util::now_ms(),
                kind: "findbar".into(),
                msg: format!(
                    "find_edit={:?} prev={:?} next={:?} close={:?} last_err={}",
                    self.find_edit, self.find_prev, self.find_next, self.find_close,
                    w::GetLastError()
                ),
            });
        }
    }

    /// 文内查找条是否展开（由 wndproc 用同一份状态判定，保证绘制与布局一致）
    fn find_bar_width(&self) -> i32 {
        dpi_scale(300)
    }

    pub fn layout(&self) {
        unsafe {
            let rc = w::client_rect(self.hwnd);
            let (list_w_pref, tag_h_pref, collapsed, preview_mode, trash_view) = crate::app::with(|st| {
                (st.prefs.list_w, st.prefs.tag_h, st.prefs.tags_collapsed, st.preview_mode, st.trash_view)
            });
            let toolbar_h = dpi_scale(TOOLBAR_H);
            let search_h = dpi_scale(SEARCH_H);
            let status_h = dpi_scale(STATUS_H);
            let tag_hdr_h = dpi_scale(TAG_HEADER_H);

            let list_w = list_w_pref.clamp(dpi_scale(210), (rc.w() - dpi_scale(300)).max(dpi_scale(210)));

            let tag_drawer_h = if collapsed {
                tag_hdr_h
            } else {
                dpi_scale(tag_h_pref).clamp(dpi_scale(76), (rc.h() / 3).max(dpi_scale(140)))
            };
            let search_top = toolbar_h + dpi_scale(6);
            let list_top = search_top + search_h + dpi_scale(6);
            let body_bottom = (rc.h() - status_h).max(list_top + dpi_scale(60));
            let list_bottom = (body_bottom - tag_drawer_h - dpi_scale(4)).max(list_top + dpi_scale(60));

            w::MoveWindow(self.search, dpi_scale(10), search_top, (list_w - dpi_scale(20)).max(40), search_h, 1);
            w::MoveWindow(self.list, 0, list_top, list_w, (list_bottom - list_top).max(40), 1);
            w::ShowWindow(self.tags, w::SW_SHOW);
            w::MoveWindow(self.tags, 0, list_bottom + 2, list_w, tag_drawer_h, 1);

            // 右栏顶部文档标题栏 + 编辑/预览
            let ed_x = list_w + 1;
            let ed_total_w = (rc.w() - ed_x).max(120);
            let doc_h = dpi_scale(crate::draw::DOCBAR_H);
            // 这里必须用缩放后的 toolbar_h，裸用 TOOLBAR_H 在高 DPI 下会把 docbar 叠进工具栏
            w::MoveWindow(self.docbar, ed_x, toolbar_h, ed_total_w, doc_h, 1);
            w::ShowWindow(self.docbar, w::SW_SHOW);

            // 文内查找条：贴在文档栏右侧，展开时显示，不占用正文高度
            let find_open = crate::wndproc::find_bar_visible();
            if find_open {
                let fh = find_h().min(doc_h - dpi_scale(4)).max(dpi_scale(18));
                let btn_w = dpi_scale(56);
                let close_w = dpi_scale(26);
                let edit_w = self.find_bar_width().max(dpi_scale(120));
                let total = edit_w + btn_w + btn_w + close_w + dpi_scale(4) * 3;
                let mut fx = (rc.right - dpi_scale(8) - total).max(ed_x + dpi_scale(120));
                let fy = toolbar_h + (doc_h - fh) / 2;
                w::MoveWindow(self.find_edit, fx, fy, edit_w, fh, 1);
                fx += edit_w + dpi_scale(4);
                w::MoveWindow(self.find_prev, fx, fy, btn_w, fh, 1);
                fx += btn_w + dpi_scale(4);
                w::MoveWindow(self.find_next, fx, fy, btn_w, fh, 1);
                fx += btn_w + dpi_scale(4);
                w::MoveWindow(self.find_close, fx, fy, close_w, fh, 1);
                for h in [self.find_edit, self.find_prev, self.find_next, self.find_close] {
                    w::ShowWindow(h, w::SW_SHOW);
                }
            } else {
                for h in [self.find_edit, self.find_prev, self.find_next, self.find_close] {
                    w::ShowWindow(h, w::SW_HIDE);
                }
            }

            let content_top = toolbar_h + doc_h;
            let ed_h = (rc.h() - content_top - status_h).max(60);
            let effective_mode = if trash_view { 0 } else { preview_mode };

            match effective_mode {
                1 => {
                    w::ShowWindow(self.edit, w::SW_HIDE);
                    w::ShowWindow(self.preview, w::SW_SHOW);
                    w::MoveWindow(self.preview, ed_x, content_top, ed_total_w, ed_h, 1);
                }
                2 => {
                    let ratio = crate::wndproc::current_split_ratio();
                    let half_w = ((ed_total_w as f32 * ratio) as i32).clamp(120, (ed_total_w - 124).max(120));
                    w::ShowWindow(self.edit, w::SW_SHOW);
                    w::ShowWindow(self.preview, w::SW_SHOW);
                    w::MoveWindow(self.edit, ed_x, content_top, half_w, ed_h, 1);
                    w::MoveWindow(self.preview, ed_x + half_w, content_top, (ed_total_w - half_w).max(60), ed_h, 1);
                }
                _ => {
                    w::ShowWindow(self.preview, w::SW_HIDE);
                    w::ShowWindow(self.edit, w::SW_SHOW);
                    w::MoveWindow(self.edit, ed_x, content_top, ed_total_w, ed_h, 1);
                }
            }
            // 布局变化后请求主窗口整窗重绘：配合类样式 CS_HREDRAW|CS_VREDRAW 彻底消除残影/双按钮
            w::InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    pub fn rebuild_list(&self, keep_sel: bool) {
        crate::wndproc::refresh_list(self, keep_sel);
    }

    pub fn rebuild_tags(&self) {
        unsafe { w::InvalidateRect(self.tags, std::ptr::null(), 0); }
    }

    pub fn set_status(&self, s: &str) {
        crate::app::with(|st| st.status = s.to_string());
        unsafe { w::InvalidateRect(self.hwnd, std::ptr::null(), 0); }
    }

    pub fn redraw_all(&self) {
        unsafe {
            for h in [self.hwnd, self.list, self.tags, self.docbar, self.preview] {
                if !h.is_null() && w::IsWindow(h) != 0 {
                    w::InvalidateRect(h, std::ptr::null(), 0);
                }
            }
        }
    }

    pub fn refresh_all(&self) {
        self.rebuild_list(true);
        self.rebuild_tags();
        self.layout();
        self.redraw_all();
        self.sync_title();
    }

    pub fn sync_title(&self) {
        let title = crate::app::with(|st| {
            if st.trash_view {
                return "便签 - 回收站".into();
            }
            st.open_file.as_ref().and_then(|f| st.note_by_file(f)).map(|n| {
                format!("便签 - {}{}", n.title, if st.body_dirty { " *" } else { "" })
            }).unwrap_or_else(|| "便签".into())
        });
        unsafe {
            w::set_window_text(self.hwnd, &title);
            w::InvalidateRect(self.docbar, std::ptr::null(), 0);
        }
    }
}

pub fn ui() -> &'static mut MainUi {
    let p = std::ptr::addr_of_mut!(UI_BOX);
    unsafe { (*p).as_mut().expect("UI 未初始化") }
}

pub fn try_ui() -> Option<&'static mut MainUi> {
    let p = std::ptr::addr_of_mut!(UI_BOX);
    unsafe { (*p).as_mut().map(|b| b.as_mut()) }
}
