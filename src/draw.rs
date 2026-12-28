// GDI 绘制层：统一缓存画刷（零句柄泄漏）、TRANSPARENT 文字背景、图标工具栏、卡片列表、标签面板、Markdown 预览
use crate::app;
use crate::controls as C;
use crate::mdview::{Block, Span};
use crate::winapi_glue as w;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

// ---------------------------------------------------------------
// 画刷缓存（纯色画刷缓存一次永久复用，杜绝 CreateSolidBrush 泄漏）
// ---------------------------------------------------------------

thread_local! {
    static BRUSH_CACHE: RefCell<HashMap<u32, w::HBRUSH>> = RefCell::new(HashMap::new());
}

pub fn solid_brush(color: u32) -> w::HBRUSH {
    BRUSH_CACHE.with(|c| {
        let mut m = c.borrow_mut();
        if let Some(b) = m.get(&color) {
            return *b;
        }
        let b = unsafe { w::CreateSolidBrush(color) };
        if !b.is_null() {
            m.insert(color, b);
        }
        b
    })
}

pub fn set_font(hdc: w::HDC, hfont: w::HFONT) {
    unsafe { w::SelectObject(hdc, hfont as w::HGDIOBJ); }
}

pub fn set_color(hdc: w::HDC, fg: w::COLORREF) {
    unsafe {
        w::SetBkMode(hdc, w::TRANSPARENT);
        w::SetTextColor(hdc, fg);
    }
}

pub fn fill(hdc: w::HDC, rc: &w::RECT, brush: w::HBRUSH) {
    unsafe { w::FillRect(hdc, rc, brush); }
}

pub fn fill_color(hdc: w::HDC, rc: &w::RECT, color: u32) {
    let b = solid_brush(color);
    if !b.is_null() {
        fill(hdc, rc, b);
    }
}

pub fn round_rect(hdc: w::HDC, rc: &w::RECT, r: i32, fill_col: u32, border_col: u32) {
    unsafe {
        let br = solid_brush(fill_col);
        let pen = w::CreatePen(w::PS_SOLID, 1, border_col);
        let old_b = w::SelectObject(hdc, br as w::HGDIOBJ);
        let old_p = w::SelectObject(hdc, pen);
        w::RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, r * 2, r * 2);
        w::SelectObject(hdc, old_p);
        w::SelectObject(hdc, old_b);
        w::DeleteObject(pen);
    }
}

pub fn ellipse(hdc: w::HDC, rc: &w::RECT, fill_col: u32, border_col: u32) {
    unsafe {
        let br = solid_brush(fill_col);
        let pen = w::CreatePen(w::PS_SOLID, 1, border_col);
        let old_b = w::SelectObject(hdc, br as w::HGDIOBJ);
        let old_p = w::SelectObject(hdc, pen);
        w::Ellipse(hdc, rc.left, rc.top, rc.right, rc.bottom);
        w::SelectObject(hdc, old_p);
        w::SelectObject(hdc, old_b);
        w::DeleteObject(pen);
    }
}

pub fn line(hdc: w::HDC, x1: i32, y1: i32, x2: i32, y2: i32, color: u32, width: i32) {
    unsafe {
        let pen = w::CreatePen(w::PS_SOLID, width, color);
        let old_p = w::SelectObject(hdc, pen);
        w::MoveToEx(hdc, x1, y1, std::ptr::null_mut());
        w::LineTo(hdc, x2, y2);
        w::SelectObject(hdc, old_p);
        w::DeleteObject(pen);
    }
}

fn frame_rect(hdc: w::HDC, rc: &w::RECT, color: u32) {
    line(hdc, rc.left, rc.top, rc.right - 1, rc.top, color, 1);
    line(hdc, rc.left, rc.bottom - 1, rc.right - 1, rc.bottom - 1, color, 1);
    line(hdc, rc.left, rc.top, rc.left, rc.bottom - 1, color, 1);
    line(hdc, rc.right - 1, rc.top, rc.right - 1, rc.bottom - 1, color, 1);
}

pub fn text_rect(hdc: w::HDC, rc: &w::RECT, s: &str, flags: u32) {
    let ws = w::w(s);
    unsafe {
        let mut r = *rc;
        w::DrawTextW(hdc, ws.as_ptr(), (ws.len() - 1) as i32, &mut r, flags | w::DT_NOPREFIX);
    }
}

pub fn text_rect_font(hdc: w::HDC, font: w::HFONT, rc: &w::RECT, s: &str, flags: u32, color: u32) {
    set_font(hdc, font);
    set_color(hdc, color);
    text_rect(hdc, rc, s, flags);
}

pub fn measure(hdc: w::HDC, font: w::HFONT, s: &str) -> i32 {
    set_font(hdc, font);
    let ws = w::w(s);
    unsafe {
        let mut size: w::SIZE = std::mem::zeroed();
        w::GetTextExtentPoint32W(hdc, ws.as_ptr(), (ws.len() - 1) as i32, &mut size);
        size.cx
    }
}

// ---------------------------------------------------------------
// 工具栏：图标 + 文本按钮，绘制与命中共用真实矩形
// ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolAction {
    NewMenu,
    NewMdQuick,
    Pin,
    Color,
    Delete,
    ModeEdit,
    ModeSplit,
    ModePreview,
    Topmost,
    MoreMenu,
}

#[derive(Clone)]
pub struct ToolRect {
    pub action: ToolAction,
    pub rect: w::RECT,
    pub tip: &'static str,
}

thread_local! {
    static TOOLBAR_RECTS: RefCell<Vec<ToolRect>> = RefCell::new(Vec::new());
    static CURRENT_TIP: RefCell<(&'static str, w::RECT)> = const { RefCell::new(("", w::RECT { left: 0, top: 0, right: 0, bottom: 0 })) };
}

pub fn current_toolbar_rects() -> Vec<ToolRect> {
    TOOLBAR_RECTS.with(|r| r.borrow().clone())
}

pub fn set_current_tooltip(text: &'static str, anchor: w::RECT) {
    CURRENT_TIP.with(|t| *t.borrow_mut() = (text, anchor));
}

pub fn current_tooltip() -> (&'static str, w::RECT) {
    CURRENT_TIP.with(|t| *t.borrow())
}

pub fn draw_tooltip(hdc: w::HDC, text: &str, pt: w::POINT) {
    let font = C::font_small();
    let tw = measure(hdc, font, text) + 20;
    let w_rect = w::RECT { left: pt.x, top: pt.y + 20, right: pt.x + tw, bottom: pt.y + 20 + 26 };
    round_rect(hdc, &w_rect, 4, if C::is_dark() { C::rgb(52, 56, 64) } else { C::rgb(32, 36, 44) }, if C::is_dark() { C::rgb(90, 96, 108) } else { C::rgb(32, 36, 44) });
    text_rect_font(hdc, font, &w_rect, text, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::rgb(245, 247, 250));
}

pub fn toolbar_hit_at(x: i32, y: i32) -> Option<(usize, ToolAction)> {
    if y < 0 || y >= crate::gui::toolbar_h() {
        return None;
    }
    TOOLBAR_RECTS.with(|r| {
        for (i, tr) in r.borrow().iter().enumerate() {
            if unsafe { w::PtInRect(&tr.rect, w::POINT { x, y }) } != 0 {
                return Some((i, tr.action));
            }
        }
        None
    })
}

fn draw_icon(hdc: w::HDC, action: ToolAction, cx: i32, cy: i32, color: u32) {
    match action {
        ToolAction::NewMenu | ToolAction::NewMdQuick => {
            line(hdc, cx - 6, cy, cx + 6, cy, color, 2);
            line(hdc, cx, cy - 6, cx, cy + 6, color, 2);
        }
        ToolAction::Pin => {
            // 图钉：头部横条 + 两侧收窄 + 针身 + 落地短横，比原来的漏斗形易辨认
            line(hdc, cx - 5, cy - 6, cx + 5, cy - 6, color, 2);
            line(hdc, cx - 5, cy - 6, cx - 2, cy, color, 1);
            line(hdc, cx + 5, cy - 6, cx + 2, cy, color, 1);
            line(hdc, cx - 2, cy, cx + 2, cy, color, 1);
            line(hdc, cx, cy, cx, cy + 7, color, 2);
            line(hdc, cx - 3, cy + 7, cx + 3, cy + 7, color, 1);
        }
        ToolAction::Color => {
            let r = w::RECT { left: cx - 6, top: cy - 6, right: cx + 6, bottom: cy + 6 };
            ellipse(hdc, &r, C::COLOR_DOTS[0], C::COLOR_DOTS[0]);
        }
        ToolAction::Delete => {
            line(hdc, cx - 6, cy - 5, cx + 6, cy - 5, color, 1);
            line(hdc, cx - 2, cy - 7, cx + 2, cy - 7, color, 1);
            line(hdc, cx - 4, cy - 4, cx - 3, cy + 6, color, 1);
            line(hdc, cx + 4, cy - 4, cx + 3, cy + 6, color, 1);
            line(hdc, cx - 3, cy + 6, cx + 3, cy + 6, color, 1);
        }
        ToolAction::ModeEdit => {
            line(hdc, cx - 4, cy + 5, cx + 5, cy - 4, color, 2);
            line(hdc, cx + 3, cy - 6, cx + 6, cy - 3, color, 2);
            line(hdc, cx - 6, cy + 7, cx - 2, cy + 7, color, 1);
        }
        ToolAction::ModeSplit => {
            let r = w::RECT { left: cx - 6, top: cy - 6, right: cx + 6, bottom: cy + 6 };
            frame_rect(hdc, &r, color);
            line(hdc, cx, cy - 6, cx, cy + 6, color, 1);
        }
        ToolAction::ModePreview => {
            line(hdc, cx - 7, cy, cx - 3, cy - 4, color, 1);
            line(hdc, cx - 3, cy - 4, cx + 3, cy - 4, color, 1);
            line(hdc, cx + 3, cy - 4, cx + 7, cy, color, 1);
            line(hdc, cx - 7, cy, cx - 3, cy + 4, color, 1);
            line(hdc, cx - 3, cy + 4, cx + 3, cy + 4, color, 1);
            line(hdc, cx + 3, cy + 4, cx + 7, cy, color, 1);
            let r = w::RECT { left: cx - 1, top: cy - 1, right: cx + 2, bottom: cy + 2 };
            ellipse(hdc, &r, color, color);
        }
        ToolAction::Topmost => {
            // 窗口置顶：矩形窗口轮廓 + 顶部加粗横条，表示压在最上层
            let r = w::RECT { left: cx - 6, top: cy - 5, right: cx + 6, bottom: cy + 5 };
            frame_rect(hdc, &r, color);
            line(hdc, cx - 6, cy - 5, cx + 6, cy - 5, color, 3);
        }
        ToolAction::MoreMenu => {
            for dx in [-6, 0, 6] {
                let r = w::RECT { left: cx + dx - 1, top: cy - 1, right: cx + dx + 2, bottom: cy + 2 };
                ellipse(hdc, &r, color, color);
            }
        }
    }
}

pub fn draw_toolbar(hdc: w::HDC, rc: &w::RECT, hover: i32, pressed: i32, note_pinned: bool) {
    draw_toolbar_scaled(hdc, rc, hover, pressed, note_pinned, crate::gui::current_dpi())
}

pub fn draw_toolbar_scaled(hdc: w::HDC, rc: &w::RECT, hover: i32, pressed: i32, note_pinned: bool, dpi: i32) {
    fill_color(hdc, rc, C::c_toolbar());
    let line_rc = w::RECT { left: rc.left, top: rc.bottom - 1, right: rc.right, bottom: rc.bottom };
    fill_color(hdc, &line_rc, C::c_border());

    let items: Vec<(&str, ToolAction, &'static str, bool)> = vec![
        ("新建 ▾", ToolAction::NewMenu, "新建便签：Markdown / 纯文本 (Ctrl+N)", false),
        ("置顶", ToolAction::Pin, "置顶当前便签", note_pinned),
        ("颜色", ToolAction::Color, "设置当前便签颜色", false),
        ("删除", ToolAction::Delete, "移入回收站（可恢复）", false),
        ("编辑", ToolAction::ModeEdit, "纯编辑模式 (Ctrl+E)", false),
        ("分栏", ToolAction::ModeSplit, "左右分栏：编辑 + Markdown 预览 (Ctrl+Shift+E)", false),
        ("预览", ToolAction::ModePreview, "Markdown 预览 (Ctrl+E)", false),
        ("窗口置顶", ToolAction::Topmost, "窗口保持在最前 (Ctrl+Shift+T)", false),
    ];

    let mut x = (8i64 * dpi as i64 / 96) as i32;
    let mut out: Vec<ToolRect> = Vec::new();
    let preview_mode = app::with(|st| st.preview_mode);
    let topmost_on = app::with(|st| st.prefs.window_topmost);
    let compact_mode = rc.w() < (dpi_scale_i(880, dpi));
    let sc = |v: i32| dpi_scale_i(v, dpi);

    for (i, (label, action, tip, n_pinned)) in items.iter().enumerate() {
        if *action == ToolAction::Pin || *action == ToolAction::ModeEdit || *action == ToolAction::Topmost {
            x += sc(4);
            line(hdc, x, sc(12), x, rc.bottom - sc(12), C::c_border(), 1);
            x += sc(5);
        }
        if *action == ToolAction::Topmost && rc.right - x < sc(160) {
            continue;
        }
        let show_text = !(compact_mode && matches!(action, ToolAction::Pin | ToolAction::Topmost));
        let bw = if *action == ToolAction::NewMenu {
            let tw = measure(hdc, C::font_ui(), label);
            (tw + sc(34)).max(sc(84))
        } else if show_text {
            let tw = measure(hdc, C::font_ui(), label);
            (tw + sc(34)).max(sc(52))
        } else {
            sc(32)
        };
        let b = w::RECT { left: x, top: sc(7), right: x + bw, bottom: rc.bottom - sc(7) };
        let active_toggle = match action {
            ToolAction::Pin => *n_pinned,
            ToolAction::ModeEdit => preview_mode == 0,
            ToolAction::ModeSplit => preview_mode == 2,
            ToolAction::ModePreview => preview_mode == 1,
            ToolAction::Topmost => topmost_on,
            _ => false,
        };
        let is_pressed = pressed == i as i32;
        let is_hover = hover == i as i32 && pressed < 0;
        let has_icon = matches!(
            action,
            ToolAction::Pin | ToolAction::ModeEdit | ToolAction::ModeSplit | ToolAction::ModePreview | ToolAction::Topmost
        );

        if is_pressed {
            round_rect(hdc, &b, 6, C::c_accent_border(), C::c_accent_border());
        } else if active_toggle {
            round_rect(hdc, &b, 6, C::c_accent_bg(), C::c_accent_border());
        } else if is_hover {
            round_rect(hdc, &b, 6, C::c_hover(), C::c_border());
        }

        let fg = if is_pressed || active_toggle { C::c_accent_dark() } else { C::c_text() };
        if *action == ToolAction::NewMenu {
            round_rect(hdc, &b, 6, C::rgb(26, 115, 232), C::rgb(26, 115, 232));
            draw_icon(hdc, ToolAction::NewMdQuick, b.left + sc(16), (b.top + b.bottom) / 2, C::c_white());
            let mut tr = b;
            tr.left += sc(25);
            tr.right -= sc(6);
            text_rect_font(hdc, C::font_ui(), &tr, label, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_white());
        } else if has_icon {
            let draw_cx = if show_text { b.left + sc(15) } else { (b.left + b.right) / 2 };
            draw_icon(hdc, *action, draw_cx, (b.top + b.bottom) / 2, fg);
            if show_text {
                let mut tr = b;
                tr.left += sc(25);
                tr.right -= sc(6);
                text_rect_font(hdc, C::font_ui(), &tr, label, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, fg);
            }
        } else {
            text_rect_font(hdc, C::font_ui(), &b, label, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, fg);
        }

        out.push(ToolRect { action: *action, rect: b, tip });
        x += bw + sc(4);
    }

    let more_w = sc(34);
    let mut more_rect = w::RECT { left: (rc.right - more_w - sc(8)).max(x + sc(4)), top: sc(7), right: 0, bottom: rc.bottom - sc(7) };
    more_rect.right = more_rect.left + more_w;
    round_rect(hdc, &more_rect, 6, C::c_toolbar(), C::c_border());
    draw_icon(hdc, ToolAction::MoreMenu, (more_rect.left + more_rect.right) / 2, (more_rect.top + more_rect.bottom) / 2, C::c_text());
    out.push(ToolRect { action: ToolAction::MoreMenu, rect: more_rect, tip: "更多功能：重命名 / 回收站 / 历史版本 / 导入导出 / 深色模式" });

    TOOLBAR_RECTS.with(|r| *r.borrow_mut() = out);
}

fn dpi_scale_i(v: i32, dpi: i32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

// ---------------------------------------------------------------
// 卡片列表：缓存视图数据，绘制与悬停不访问磁盘，支持空状态引导
// ---------------------------------------------------------------

#[derive(Clone)]
pub struct CardView {
    pub title: String,
    pub tags: Vec<String>,
    pub color: i32,
    pub pinned: bool,
    pub deleted: bool,
    pub summary: String,
    /// 待响的提醒摘要（如 "今天 14:30"），没有提醒时为空
    pub reminder: String,
    /// 到点未读
    pub rm_unread: bool,
}

thread_local! {
    static CARD_VIEWS: RefCell<Vec<CardView>> = const { RefCell::new(Vec::new()) };
    static CARD_ITEM_H: std::cell::Cell<i32> = const { std::cell::Cell::new(88) };
    /// 当前是否为紧凑密度。不能再用「缩放后的像素高 < 80」判断（125% DPI 下 ds(68)=85 会误判）
    static CARD_IS_COMPACT: std::cell::Cell<bool> = const { Cell::new(false) };
}

pub fn is_compact_list() -> bool {
    CARD_IS_COMPACT.with(|c| c.get())
}

pub fn rebuild_card_cache() {
    let (items, compact) = app::with(|st| {
        let list: Vec<CardView> = st.visible().into_iter().map(|n| {
            let (summary, reminder) = if n.deleted {
                (format!("移入于 {} · 30 天内可恢复", crate::util::format_when(n.deleted_at)), String::new())
            } else {
                let body = crate::io::read_body(&n);
                (crate::util::snippet(&body, 90), crate::remind::primary_display(&body).unwrap_or_default())
            };
            CardView {
                title: n.title,
                tags: n.tags,
                color: n.color,
                pinned: n.pinned,
                deleted: n.deleted,
                summary,
                reminder,
                rm_unread: n.rm_unread,
            }
        }).collect();
        (list, st.prefs.compact_list)
    });
    CARD_ITEM_H.with(|h| h.set(note_item_height(compact)));
    CARD_IS_COMPACT.with(|c| c.set(compact));
    CARD_VIEWS.with(|c| *c.borrow_mut() = items);
}

pub fn card_view_at(idx: usize) -> Option<CardView> {
    CARD_VIEWS.with(|c| c.borrow().get(idx).cloned())
}

pub fn card_views_len() -> usize {
    CARD_VIEWS.with(|c| c.borrow().len())
}

pub fn ds(v: i32) -> i32 {
    crate::gui::dpi_scale(v)
}

pub fn note_item_height(compact: bool) -> i32 {
    ds(if compact { 68 } else { 88 })
}

pub fn card_item_pitch() -> i32 {
    CARD_ITEM_H.with(|h| h.get()) + ds(6)
}

pub fn card_item_rect(idx: usize, list_w: i32, scroll_y: i32) -> w::RECT {
    let pitch = card_item_pitch();
    w::RECT {
        left: ds(6),
        top: ds(6) + idx as i32 * pitch - scroll_y,
        right: list_w - ds(6),
        bottom: ds(6) + idx as i32 * pitch + CARD_ITEM_H.with(|h| h.get()) - scroll_y,
    }
}

pub fn draw_card_list(hdc: w::HDC, client_rc: &w::RECT, selected_idx: i32, hover_idx: i32, scroll_y: i32) {
    fill_color(hdc, client_rc, C::c_list_bg());
    let count = card_views_len();
    let compact = is_compact_list();

    if count == 0 {
        draw_empty_state(hdc, client_rc);
        return;
    }
    // 列表横向滚动偏移同步在 card_item_rect 的 top 计算内，注意 card_item_rect 用的是 client_rc.h() 判断可见性 -> 传高度时换算为相对顶部偏移
    let rel_rect_adj = |mut r: w::RECT| {
        r.top -= client_rc.top;
        r.bottom -= client_rc.top;
        r
    };
    let _ = rel_rect_adj;

    let has_open_note = app::with(|st| st.open_file.is_some() && !st.trash_view);
    for idx in 0..count {
        let mut rc = card_item_rect(idx, client_rc.w(), scroll_y);
        rc.top -= client_rc.top;
        rc.bottom -= client_rc.top;
        if rc.bottom < 0 || rc.top > client_rc.h() {
            continue;
        }
        if let Some(cv) = card_view_at(idx) {
            draw_card_item(hdc, &rc, &cv, has_open_note && idx as i32 == selected_idx, idx as i32 == hover_idx, compact);
        }
    }

    // 列表右侧细滚动条提示
    let total_h = 12 + count as i32 * card_item_pitch();
    if total_h > client_rc.h() {
        let track_h = (client_rc.h() - 8).max(1);
        let thumb_h = ((track_h as f32 * client_rc.h() as f32 / total_h as f32) as i32).max(20);
        let max_s = (total_h - client_rc.h()).max(1);
        let pos = (scroll_y as f32 / max_s as f32).clamp(0.0, 1.0);
        let ty = 4 + ((track_h - thumb_h) as f32 * pos) as i32;
        let thumb = w::RECT { left: client_rc.w() - 4, top: ty, right: client_rc.w() - 1, bottom: ty + thumb_h };
        round_rect(hdc, &thumb, 2, C::c_border(), C::c_border());
    }
}

fn draw_empty_state(hdc: w::HDC, client_rc: &w::RECT) {
    let (trash_view, has_filter) = app::with(|st| {
        (st.trash_view, !st.filter.trim().is_empty() || !st.selected_tags.is_empty())
    });
    let cy = client_rc.h() / 2 - 30;
    let cx = client_rc.w() / 2;
    // 画一个简单的便签轮廓图标
    let box_rc = w::RECT { left: cx - 20, top: cy - 34, right: cx + 20, bottom: cy + 6 };
    round_rect(hdc, &box_rc, 6, C::c_card(), C::c_border());
    line(hdc, cx - 11, cy - 20, cx + 11, cy - 20, C::c_dim(), 1);
    line(hdc, cx - 11, cy - 12, cx + 6, cy - 12, C::c_dim(), 1);
    line(hdc, cx - 11, cy - 4, cx + 10, cy - 4, C::c_dim(), 1);

    let msg = if trash_view {
        "回收站是空的"
    } else if has_filter {
        "没有找到匹配的便签"
    } else {
        "还没有便签"
    };
    let r1 = w::RECT { left: 8, top: cy + 16, right: client_rc.w() - 8, bottom: cy + 40 };
    text_rect_font(hdc, C::font_ui_bold(), &r1, msg, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_text());

    let sub = if trash_view {
        "删除的便签会在这里保留 30 天"
    } else if has_filter {
        "按 Esc 清除搜索与标签筛选"
    } else {
        "点击左上角「新建」或按 Ctrl+N 开始记录"
    };
    let r2 = w::RECT { left: 6, top: cy + 44, right: client_rc.w() - 6, bottom: cy + 68 };
    text_rect_font(hdc, C::font_small(), &r2, sub, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_dim());
}

fn draw_card_item(hdc: w::HDC, card: &w::RECT, note: &CardView, selected: bool, hover: bool, compact: bool) {
    let sc = |v: i32| ds(v);
    let bg_col = if selected {
        C::c_sel()
    } else if hover {
        C::c_hover()
    } else {
        // 便签颜色着色卡片非常淡的背景 tint，让六色板真正可见！
        match note.color {
            0 => if C::is_dark() { C::rgb(36, 48, 64) } else { C::rgb(241, 247, 255) },
            1 => if C::is_dark() { C::rgb(32, 52, 38) } else { C::rgb(241, 252, 242) },
            2 => if C::is_dark() { C::rgb(44, 38, 64) } else { C::rgb(247, 244, 255) },
            3 => if C::is_dark() { C::rgb(56, 50, 30) } else { C::rgb(255, 251, 236) },
            4 => if C::is_dark() { C::rgb(58, 36, 38) } else { C::rgb(255, 244, 244) },
            5 => if C::is_dark() { C::rgb(48, 50, 54) } else { C::rgb(247, 248, 250) },
            _ => C::c_card(),
        }
    };
    let border = if selected { C::c_accent_border() } else { C::c_border() };
    round_rect(hdc, card, 7, bg_col, border);

    if selected {
        let strip = w::RECT { left: card.left, top: card.top + sc(8), right: card.left + sc(4), bottom: card.bottom - sc(8) };
        fill_color(hdc, &strip, C::c_accent());
    }

    // 颜色圆点（右上角）
    if note.color >= 0 && note.color < 6 && !note.deleted {
        let c = C::COLOR_DOTS[note.color as usize];
        let dot = w::RECT { left: card.right - sc(22), top: card.top + sc(12), right: card.right - sc(11), bottom: card.top + sc(23) };
        ellipse(hdc, &dot, c, c);
    }

    let pad_l = card.left + sc(14);
    let pad_r = card.right - (if note.color >= 0 && note.color < 6 && !note.deleted { sc(28) } else { sc(12) });

    let title_font = C::font_ui_bold();
    let small = C::font_small();
    let tr = w::RECT { left: pad_l, top: card.top + sc(5), right: pad_r, bottom: card.top + sc(27) };
    // 右侧提醒标记：待响的显示计划时间；到点未读的显示实心强调色圆点文字
    let mut tr_right = pad_r;
    if !note.deleted && !note.reminder.is_empty() {
        let label = format!("⏰ {}", note.reminder);
        let tw = measure(hdc, small, &label);
        let rr = w::RECT { left: (pad_r - tw - sc(4)).max(pad_l), top: card.top + sc(6), right: pad_r, bottom: card.top + sc(26) };
        if rr.left > pad_l + sc(60) {
            text_rect_font(
                hdc, small, &rr, &label, w::DT_RIGHT | w::DT_SINGLELINE | w::DT_VCENTER,
                if note.rm_unread { C::c_accent_dark() } else { C::c_dim() },
            );
            tr_right = rr.left - sc(6);
        }
    }
    let tr = w::RECT { left: tr.left, top: tr.top, right: tr_right.max(tr.left + sc(30)), bottom: tr.bottom };
    let mut title = note.title.clone();
    if note.deleted {
        title = format!("🗑 {}", title);
    } else if note.pinned {
        title = format!("◆ {title}");
    }
    text_rect_font(
        hdc, title_font, &tr, &title,
        w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS | w::DT_VCENTER,
        if selected { C::c_accent_dark() } else { C::c_text() },
    );

    // 第 2 行：标签胶囊。紧凑模式把标签当成摘要行的行内前缀（最多 1 个 + 计数），
    // 把整块竖直空间让给摘要，保证 68px 卡片里摘要仍能显示两行。
    let tag_top = card.top + sc(28);
    let mut px = pad_l;
    let mut inline_tag_prefix = String::new();
    if !note.deleted && !note.tags.is_empty() {
        if compact {
            inline_tag_prefix = if note.tags.len() == 1 {
                format!("#{}", note.tags[0])
            } else {
                format!("#{} +{}", note.tags[0], note.tags.len() - 1)
            };
        } else {
            let mut shown_count = 0usize;
            for (ti, t) in note.tags.iter().enumerate() {
                let tag_disp = format!("#{t}");
                let tw = measure(hdc, small, &tag_disp);
                let pw = tw + sc(12);
                let is_last = ti == note.tags.len() - 1;
                if px + pw > pad_r && (!is_last || note.tags.len() - shown_count > 1) {
                    break;
                }
                if px + pw > pad_r && is_last {
                    break;
                }
                let pill = w::RECT { left: px, top: tag_top, right: px + pw, bottom: tag_top + sc(20) };
                round_rect(hdc, &pill, sc(5), C::c_accent_bg(), C::c_accent_border());
                text_rect_font(hdc, small, &pill, &tag_disp, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());
                px += pw + sc(4);
                shown_count += 1;
                if px > pad_r - sc(28) {
                    break;
                }
            }
            if shown_count < note.tags.len() {
                let remain = note.tags.len() - shown_count;
                let s = format!("+{remain}");
                let pw = measure(hdc, small, &s) + sc(10);
                if px + pw <= pad_r + sc(8) {
                    let pill = w::RECT { left: px, top: tag_top, right: px + pw, bottom: tag_top + sc(20) };
                    round_rect(hdc, &pill, sc(5), C::c_panel(), C::c_border());
                    text_rect_font(hdc, small, &pill, &s, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
                }
            }
        }
    }

    // 第 3 行：摘要。紧凑模式最多两行（行高按小字号实际字高 + 行距算），
    // 舒适模式保持单行。标签在紧凑模式下作为摘要首行的行内前缀，不再单独占一行。
    let sr_top = if compact { card.top + sc(30) } else { tag_top + sc(23) };
    let inner_h = (card.bottom - sc(4) - sr_top).max(0);
    if inner_h > 8 {
        let line_h = (measure_line_h(hdc, small) + sc(2)).max(sc(11));
        let lines = if compact { ((inner_h / line_h).max(1)).min(2) } else { 1 };
        let sr = w::RECT { left: pad_l, top: sr_top, right: pad_r, bottom: sr_top + line_h * lines };
        let mut text = note.summary.clone();
        if !inline_tag_prefix.is_empty() {
            text = format!("{inline_tag_prefix}  {text}");
        }
        let flags = w::DT_LEFT | w::DT_TOP | w::DT_WORDBREAK | w::DT_END_ELLIPSIS | if lines <= 1 { w::DT_SINGLELINE } else { 0 };
        text_rect_font(hdc, small, &sr, &text, flags, C::c_dim());
    }
}

/// 量一行文字的实际像素高（不再靠常量猜，DPI 与字体会同步变化）
fn measure_line_h(hdc: w::HDC, font: w::HFONT) -> i32 {
    unsafe {
        let old = w::SelectObject(hdc, font as w::HGDIOBJ);
        let mut sz: w::SIZE = std::mem::zeroed();
        let probe: Vec<u16> = "国".encode_utf16().collect();
        w::GetTextExtentPoint32W(hdc, probe.as_ptr(), probe.len() as i32, &mut sz);
        if !old.is_null() {
            w::SelectObject(hdc, old);
        }
        if sz.cy > 0 { sz.cy } else { ds(13) }
    }
}

// ---------------------------------------------------------------
// 标签面板（左栏底部抽屉）：多标签叠加 AND/OR 切换、计数、清除按钮
// ---------------------------------------------------------------

thread_local! {
    static TAG_SCROLL: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static TAG_LAST_W: std::cell::Cell<i32> = const { std::cell::Cell::new(280) };
    static TAG_LAST_H: std::cell::Cell<i32> = const { std::cell::Cell::new(150) };
}

pub fn reset_tag_scroll() {
    TAG_SCROLL.with(|s| s.set(0));
}

pub fn tag_scroll_by(delta_px: i32) {
    TAG_SCROLL.with(|s| s.set((s.get() + delta_px).max(0)));
}

pub enum TagHitKind {
    Header,
    ClearButton,
    MatchModeToggle,
    Tag(String),
}

pub fn tag_at_point(x: i32, y: i32) -> Option<TagHitKind> {
    let sc = |v: i32| ds(v);
    let cw = TAG_LAST_W.with(|v| v.get());
    let ch = TAG_LAST_H.with(|v| v.get());
    let hdr = crate::gui::tag_header_h();
    if y >= sc(2) && y < hdr {
        let has_sel = app::with(|st| !st.selected_tags.is_empty());
        if has_sel && x >= cw - sc(60) {
            return Some(TagHitKind::ClearButton);
        }
        let m_left = if has_sel { cw - sc(132) } else { cw - sc(78) };
        if x >= m_left && x < m_left + sc(70) {
            return Some(TagHitKind::MatchModeToggle);
        }
        return Some(TagHitKind::Header);
    }
    if y < hdr || y >= ch {
        return None;
    }
    let (tags, collapsed) = app::with(|st| (st.tag_counts(), st.prefs.tags_collapsed));
    if collapsed {
        return None;
    }
    let mut top = hdr + sc(2) - TAG_SCROLL.with(|s| s.get());
    for (t, _) in tags.iter() {
        if y >= top && y < top + sc(30) && x >= sc(8) && x <= cw - sc(8) {
            return Some(TagHitKind::Tag(t.clone()));
        }
        top += sc(32);
    }
    None
}

pub fn draw_tags_panel(hdc: w::HDC, client_rc: &w::RECT) {
    let sc = |v: i32| ds(v);
    TAG_LAST_W.with(|v| v.set(client_rc.w()));
    TAG_LAST_H.with(|v| v.set(client_rc.h()));
    fill_color(hdc, client_rc, C::c_panel());
    let top_line = w::RECT { left: 0, top: 0, right: client_rc.w(), bottom: 1 };
    fill_color(hdc, &top_line, C::c_border());

    let (tags, collapsed, selected_tags, match_all) = app::with(|st| {
        (st.tag_counts(), st.prefs.tags_collapsed, st.selected_tags.clone(), st.prefs_tag_match_all())
    });

    let content_h = tags.len() as i32 * sc(32);
    let hdr_h = crate::gui::tag_header_h();
    let view_h = (client_rc.h() - hdr_h - sc(2)).max(0);
    let max_scroll = (content_h - view_h).max(0);
    if !collapsed {
        TAG_SCROLL.with(|s| s.set(s.get().clamp(0, max_scroll)));
    }

    let arrow = if collapsed { "▸" } else { "▾" };
    let hdr_title = format!("{arrow} 标签({})", tags.len());
    let right_reserved = if !selected_tags.is_empty() { sc(134) } else { sc(80) };
    let hr = w::RECT { left: sc(10), top: sc(2), right: (client_rc.w() - right_reserved).max(sc(86)), bottom: hdr_h - sc(1) };
    text_rect_font(hdc, C::font_ui_bold(), &hr, &hdr_title, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_text());

    let mode_left = if !selected_tags.is_empty() { client_rc.w() - sc(130) } else { client_rc.w() - sc(76) };
    let mode_rc = w::RECT { left: mode_left, top: sc(5), right: mode_left + sc(68), bottom: hdr_h - sc(5) };
    round_rect(hdc, &mode_rc, sc(4), if selected_tags.len() > 1 { C::c_accent_bg() } else { C::c_card() }, C::c_border());
    text_rect_font(hdc, C::font_small(), &mode_rc, if match_all { "全部满足" } else { "任一满足" }, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, if selected_tags.len() > 1 { C::c_accent_dark() } else { C::c_dim() });

    if !selected_tags.is_empty() {
        let cr = w::RECT { left: client_rc.w() - sc(58), top: sc(5), right: client_rc.w() - sc(6), bottom: hdr_h - sc(5) };
        round_rect(hdc, &cr, sc(4), C::c_accent_bg(), C::c_accent_border());
        text_rect_font(hdc, C::font_small(), &cr, "清除 ×", w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());
    }

    if collapsed {
        return;
    }

    unsafe {
        w::IntersectClipRect(hdc, 0, hdr_h, client_rc.w(), client_rc.h());
    }

    for (idx, (t, c)) in tags.iter().enumerate() {
        let top = hdr_h + sc(2) - TAG_SCROLL.with(|s| s.get()) + idx as i32 * sc(32);
        let item = w::RECT { left: sc(8), top, right: client_rc.w() - sc(12), bottom: top + sc(30) };
        if item.bottom < hdr_h || item.top > client_rc.h() {
            continue;
        }
        let active = selected_tags.iter().any(|st| st == t);
        if active {
            round_rect(hdc, &item, sc(5), C::c_accent_bg(), C::c_accent_border());
            let bar = w::RECT { left: item.left, top: item.top + sc(5), right: item.left + sc(3), bottom: item.bottom - sc(5) };
            fill_color(hdc, &bar, C::c_accent());
        } else {
            round_rect(hdc, &item, sc(5), C::c_card(), C::c_border());
        }
        let mut tr = item;
        tr.left += sc(10);
        tr.right -= sc(34);
        text_rect_font(
            hdc, C::font_ui(), &tr, &format!("#{t}"),
            w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
            if active { C::c_accent_dark() } else { C::c_text() },
        );
        let cr = w::RECT { left: item.right - sc(34), top: item.top, right: item.right - sc(6), bottom: item.bottom };
        text_rect_font(hdc, C::font_small(), &cr, &c.to_string(), w::DT_RIGHT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
    }

    if content_h > view_h {
        let track_top = hdr_h;
        let track_h = view_h.max(1);
        let thumb_h = ((track_h as f32 * view_h as f32 / content_h.max(1) as f32) as i32).max(16);
        let ms = (content_h - view_h).max(1);
        let pos = TAG_SCROLL.with(|s| s.get()).clamp(0, ms) as f32 / ms as f32;
        let ty = track_top + ((track_h - thumb_h) as f32 * pos) as i32;
        let thumb = w::RECT { left: client_rc.w() - 4, top: ty, right: client_rc.w() - 1, bottom: ty + thumb_h };
        round_rect(hdc, &thumb, 2, C::c_border(), C::c_border());
    }

    unsafe { w::SelectClipRgn(hdc, std::ptr::null_mut()); }
}

// ---------------------------------------------------------------
// 文档标题栏（右栏顶部）：显示当前便签标题/格式徽标/字数/更新时间/标签数
// ---------------------------------------------------------------

pub const DOCBAR_H: i32 = 40;

pub fn draw_docbar(hdc: w::HDC, rc: &w::RECT) {
    let sc = |v: i32| ds(v);
    fill_color(hdc, rc, C::c_toolbar());
    let line_rc = w::RECT { left: rc.left, top: rc.bottom - 1, right: rc.right, bottom: rc.bottom };
    fill_color(hdc, &line_rc, C::c_border());

    let info = app::with(|st| {
        st.open_file.as_ref().and_then(|f| st.note_by_file(f)).map(|n| {
            (n.title.clone(), n.kind.clone(), n.updated, st.body.chars().count(), n.tags.len(), st.trash_view)
        })
    });
    let Some((title, kind, updated, chars, tag_n, _)) = info else {
        text_rect_font(hdc, C::font_ui(), &w::RECT { left: sc(20), top: 0, right: rc.right - sc(16), bottom: rc.bottom }, "未打开便签 · 从左侧列表选择一条，或点击左上角「新建」开始记录 (Ctrl+N)", w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
        return;
    };

    let badge_text = if kind == "txt" { "TXT" } else { "MD" };
    let badge_rc = w::RECT { left: sc(16), top: (rc.h() / 2 - sc(10)).max(sc(4)), right: sc(48), bottom: (rc.h() / 2 + sc(10)).min(rc.h() - sc(4)) };
    round_rect(hdc, &badge_rc, sc(4), C::c_accent_bg(), C::c_accent_border());
    text_rect_font(hdc, C::font_small(), &badge_rc, badge_text, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::c_accent_dark());

    let rm = crate::remind::primary_display(&app::peek(|st| st.body.clone()).replace("\r\n", "\n"));
    let mut meta = format!("{} 字 · 更新于 {} · {} 个标签", chars, crate::util::format_when(updated), tag_n);
    if let Some(r) = rm {
        meta.push_str(&format!(" · 提醒 {r}"));
    }
    let meta_w = measure(hdc, C::font_small(), &meta) + sc(12);
    let tr = w::RECT { left: sc(56), top: 0, right: (rc.right - meta_w - sc(12)).max(sc(70)), bottom: rc.bottom };
    text_rect_font(hdc, C::font_doc_title(), &tr, &title, w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_text());
    let mr = w::RECT { left: (rc.right - meta_w - sc(12)).max(sc(70)), top: 0, right: rc.right - sc(12), bottom: rc.bottom };
    text_rect_font(hdc, C::font_small(), &mr, &meta, w::DT_RIGHT | w::DT_VCENTER | w::DT_SINGLELINE, C::c_dim());
}

// ---------------------------------------------------------------
// Markdown 预览
// ---------------------------------------------------------------

pub struct LinkRegion {
    pub rect: w::RECT,
    pub url: String,
}

pub fn heading_metrics(level: u8) -> (i32, i32, i32) {
    match level {
        1 => (36, 16, 10),
        2 => (31, 14, 8),
        _ => (28, 10, 6),
    }
}

pub const BODY_LINE_H: i32 = 26;

fn heading_font(level: u8) -> w::HFONT {
    match level {
        1 => C::font_title(),
        2 => C::font_h2(),
        _ => C::font_h3(),
    }
}

thread_local! {
    static LAST_LINKS: RefCell<Vec<LinkRegion>> = const { RefCell::new(Vec::new()) };
    static COLLECTED_LINKS: RefCell<Vec<LinkRegion>> = const { RefCell::new(Vec::new()) };
}

pub fn measure_blocks(hdc: w::HDC, content_w: i32, blocks: &[Block]) -> i32 {
    layout_blocks(hdc, content_w, blocks, 0, false, None)
}

pub struct TaskHitRegion {
    pub rect: w::RECT,
    pub line_index: usize,
    pub checked: bool,
}

thread_local! {
    static LAST_TASKS: RefCell<Vec<TaskHitRegion>> = const { RefCell::new(Vec::new()) };
    static NEXT_TASK_LINE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SOURCE_TASK_LINES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub fn task_at_point(x: i32, y: i32) -> Option<(usize, bool)> {
    LAST_TASKS.with(|t| {
        for tr in t.borrow().iter() {
            if unsafe { w::PtInRect(&tr.rect, w::POINT { x, y }) } != 0 {
                return Some((tr.line_index, tr.checked));
            }
        }
        None
    })
}

pub fn draw_markdown_ex(hdc: w::HDC, client_rc: &w::RECT, blocks: &[Block], scroll_y: i32, total_h: i32, view_h: i32) {
    fill_color(hdc, client_rc, C::c_card());
    unsafe { w::SetBkMode(hdc, w::TRANSPARENT); }

    let max_content_w = 820i32;
    let margin_x = 22i32;
    let avail_w = (client_rc.w() - margin_x * 2 - 12).max(80);
    let content_w = avail_w.min(max_content_w);
    let start_x = if avail_w > max_content_w {
        client_rc.left + (avail_w - max_content_w) / 2 + margin_x
    } else {
        client_rc.left + margin_x
    };

    // 清空上一次链接热区，本次重新收集可见区域
    COLLECTED_LINKS.with(|l| l.borrow_mut().clear());
    LAST_TASKS.with(|t| t.borrow_mut().clear());
    SOURCE_TASK_LINES.with(|st| {
        // 预计算正文中所有任务列表行的真实行号（跳过代码块），与 mdview 解析的任务顺序一一对应
        let body = app::with(|s| s.body.clone());
        let mut lines = Vec::new();
        let mut in_code = false;
        for (i, raw) in body.lines().enumerate() {
            let l = raw.trim_start();
            if l.starts_with("```") { in_code = !in_code; continue; }
            if in_code { continue; }
            let low = l.to_lowercase();
            if l.starts_with("- [ ] ") || l.starts_with("* [ ] ") || l.starts_with("+ [ ] ")
                || low.starts_with("- [x] ") || low.starts_with("* [x] ") || low.starts_with("+ [x] ")
            {
                lines.push(i);
            }
        }
        *st.borrow_mut() = lines;
    });
    NEXT_TASK_LINE.with(|c| c.set(0));
    layout_blocks(hdc, content_w, blocks, client_rc.top + ds(12) - scroll_y, true, Some((start_x, client_rc)));
    LAST_LINKS.with(|l| {
        let mut new_list = COLLECTED_LINKS.with(|cl| cl.borrow_mut().drain(..).collect::<Vec<_>>());
        new_list.retain(|lr| lr.rect.bottom > client_rc.top && lr.rect.top < client_rc.bottom);
        *l.borrow_mut() = new_list;
    });

    // 自绘主题自适应右侧滚动条（无原生白色滚动条）
    if total_h > view_h && view_h > 20 {
        let track_top = client_rc.top + ds(4);
        let track_h = (view_h - ds(8)).max(20);
        let thumb_h = ((track_h as f32 * view_h as f32 / total_h.max(1) as f32) as i32).max(ds(24));
        let max_s = (total_h - view_h).max(1);
        let pos = (scroll_y as f32 / max_s as f32).clamp(0.0, 1.0);
        let ty = track_top + ((track_h - thumb_h) as f32 * pos) as i32;
        let track_r = w::RECT { left: client_rc.right - ds(8), top: track_top, right: client_rc.right - ds(2), bottom: track_top + track_h };
        fill_color(hdc, &track_r, C::c_panel());
        let thumb = w::RECT { left: client_rc.right - ds(7), top: ty, right: client_rc.right - ds(3), bottom: ty + thumb_h };
        round_rect(hdc, &thumb, ds(2), C::c_dim(), C::c_dim());
    }
}

pub fn markdown_link_at(x: i32, y: i32) -> Option<String> {
    LAST_LINKS.with(|l| {
        for lr in l.borrow().iter() {
            if unsafe { w::PtInRect(&lr.rect, w::POINT { x, y }) } != 0 {
                return Some(lr.url.clone());
            }
        }
        None
    })
}

fn layout_blocks(hdc: w::HDC, content_w: i32, blocks: &[Block], start_y: i32, draw_enabled: bool, draw_ctx: Option<(i32, &w::RECT)>) -> i32 {
    let mut y = start_y;
    let (origin_x, client_rc) = match &draw_ctx {
        Some((sx, rc)) => (*sx, **rc),
        None => (20, w::RECT { left: 0, top: 0, right: content_w + 40, bottom: i32::MAX / 4 }),
    };

    for b in blocks {
        match b {
            Block::Heading(level, spans) => {
                let (lh, before, after) = heading_metrics(*level);
                y += before;
                draw_inline_lines(hdc, spans, origin_x, &mut y, content_w, &client_rc, heading_font(*level), lh, C::c_text(), draw_enabled);
                if *level == 1 && draw_enabled {
                    let r = w::RECT { left: origin_x, top: y + 2, right: origin_x + content_w, bottom: y + 3 };
                    fill_color(hdc, &r, C::c_divider());
                }
                y += after;
            }
            Block::Paragraph(spans) => {
                draw_inline_lines(hdc, spans, origin_x, &mut y, content_w, &client_rc, C::font_ui(), BODY_LINE_H, C::c_text(), draw_enabled);
                y += 8;
            }
            Block::Code(lines, lang) => {
                y += 6;
                let lh = 24i32;
                let header_h = if lang.is_empty() { 0 } else { 24 };
                let line_cnt = lines.len().max(1) as i32;
                let block_h = header_h + 16 + line_cnt * lh;
                if draw_enabled {
                    let bg = w::RECT { left: origin_x - 6, top: y, right: origin_x + content_w + 6, bottom: y + block_h };
                    round_rect(hdc, &bg, 6, C::c_code_bg(), C::c_border());
                    if !lang.is_empty() {
                        let lr = w::RECT { left: origin_x + 8, top: y + 2, right: origin_x + content_w - 8, bottom: y + header_h };
                        text_rect_font(hdc, C::font_small(), &lr, lang, w::DT_LEFT | w::DT_SINGLELINE, C::c_dim());
                    }
                }
                let base_y = y + header_h + 8;
                for (i, l) in lines.iter().enumerate() {
                    let ry = base_y + i as i32 * lh;
                    if draw_enabled && ry + lh > client_rc.top && ry < client_rc.bottom {
                        let r = w::RECT { left: origin_x + 8, top: ry, right: origin_x + content_w - 8, bottom: ry + lh };
                        text_rect_font(hdc, C::font_code(), &r, l, w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::c_text());
                    }
                }
                y += block_h + 12;
            }
            Block::Quote(groups) => {
                y += 4;
                for g in groups {
                    let old_y = y;
                    draw_inline_lines(hdc, g, origin_x + 16, &mut y, (content_w - 16).max(40), &client_rc, C::font_ui(), BODY_LINE_H, C::c_dim(), draw_enabled);
                    if draw_enabled && y > old_y {
                        let bar = w::RECT { left: origin_x + 2, top: old_y, right: origin_x + 5, bottom: y - 2 };
                        fill_color(hdc, &bar, C::rgb(168, 188, 214));
                    }
                }
                y += 8;
            }
            Block::ListItem(indent, prefix, spans) => {
                let ind = (*indent).min(10) as i32 * 22;
                let marker_x = origin_x + ind;
                let text_x = marker_x + 26;
                let text_w = (content_w - ind - 26).max(40);
                if draw_enabled && y + ds(BODY_LINE_H) > client_rc.top && y < client_rc.bottom {
                    let mr = w::RECT { left: marker_x, top: y, right: marker_x + ds(24), bottom: y + ds(BODY_LINE_H) };
                    let mc = if prefix == "☑" { C::c_ok() } else { C::c_accent_dark() };
                    text_rect_font(hdc, C::font_ui(), &mr, prefix, w::DT_LEFT | w::DT_SINGLELINE, mc);
                    if prefix == "☐" || prefix == "☑" {
                        // 记录该任务在原文中出现的行索引：通过 TASK_LINE_CURSOR 按顺序扫描匹配
                        let ord = NEXT_TASK_LINE.with(|c| c.get());
                        let line_idx = SOURCE_TASK_LINES.with(|st| st.borrow().get(ord).copied().unwrap_or(ord));
                        LAST_TASKS.with(|t| t.borrow_mut().push(TaskHitRegion {
                            rect: w::RECT { left: mr.left - 4, top: mr.top, right: mr.right + 4, bottom: mr.bottom },
                            line_index: line_idx,
                            checked: prefix == "☑",
                        }));
                        NEXT_TASK_LINE.with(|c| c.set(line_idx + 1));
                    }
                }
                draw_inline_lines(hdc, spans, text_x, &mut y, text_w, &client_rc, C::font_ui(), BODY_LINE_H, C::c_text(), draw_enabled);
                y += 3;
            }
            Block::Rule => {
                y += 10;
                if draw_enabled {
                    let r = w::RECT { left: origin_x, top: y, right: origin_x + content_w, bottom: y + 1 };
                    fill_color(hdc, &r, C::c_border());
                }
                y += 12;
            }
            Block::Table(rows) => {
                if rows.is_empty() {
                    continue;
                }
                let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(1);
                let col_w = (content_w / ncols as i32).max(40);
                let row_h = 30i32;
                y += 6;
                for (ri, row) in rows.iter().enumerate() {
                    let row_top = y;
                    let is_header = ri == 0;
                    if draw_enabled && row_top + row_h > client_rc.top && row_top < client_rc.bottom {
                        if is_header {
                            let hb = w::RECT { left: origin_x, top: row_top, right: origin_x + col_w * ncols as i32, bottom: row_top + row_h };
                            fill_color(hdc, &hb, C::c_code_bg());
                        }
                    }
                    for ci in 0..ncols {
                        let cell = row.get(ci).map(|s| s.as_str()).unwrap_or("");
                        let cell_pad = 8i32;
                        let r = w::RECT {
                            left: origin_x + ci as i32 * col_w + cell_pad,
                            top: row_top,
                            right: origin_x + (ci as i32 + 1) * col_w - cell_pad,
                            bottom: row_top + row_h,
                        };
                        if draw_enabled && row_top + row_h > client_rc.top && row_top < client_rc.bottom {
                            let spans = inline_text_spans(cell);
                            let font = if is_header { C::font_ui_bold() } else { C::font_ui() };
                            let mut cell_y = row_top + (row_h - 22) / 2;
                            draw_inline_lines(hdc, &spans, r.left, &mut cell_y, (r.right - r.left).max(10), &client_rc, font, 22, C::c_text(), draw_enabled);
                        }
                    }
                    if draw_enabled && row_top + row_h > client_rc.top && row_top < client_rc.bottom {
                        // 行分隔线
                        let sep = w::RECT { left: origin_x, top: row_top + row_h - 1, right: origin_x + col_w * ncols as i32, bottom: row_top + row_h };
                        fill_color(hdc, &sep, C::c_border());
                    }
                    y += row_h;
                }
                y += 8;
            }
        }
    }
    y - start_y
}

/// 把纯文本单元格转成单个 Text span（表格内不再解析行内语法，保持简洁可预期）
fn inline_text_spans(s: &str) -> Vec<Span> {
    if s.is_empty() {
        return Vec::new();
    }
    vec![Span::Text(s.to_string())]
}

fn draw_inline_lines(
    hdc: w::HDC,
    spans: &[Span],
    x: i32,
    y: &mut i32,
    width: i32,
    client_rc: &w::RECT,
    default_font: w::HFONT,
    lh: i32,
    default_color: u32,
    draw_enabled: bool,
) {
    struct ChStyle {
        ch: char,
        font: w::HFONT,
        color: u32,
        bg: bool,
        underline: bool,
        strike: bool,
        url: Option<String>,
    }
    let mut items: Vec<ChStyle> = Vec::new();
    for sp in spans {
        match sp {
            Span::Text(t) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: default_font, color: default_color, bg: false, underline: false, strike: false, url: None });
                }
            }
            Span::Bold(t) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: C::font_ui_bold(), color: default_color, bg: false, underline: false, strike: false, url: None });
                }
            }
            Span::Italic(t) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: C::font_italic(), color: C::c_dim(), bg: false, underline: false, strike: false, url: None });
                }
            }
            Span::BoldItalic(t) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: C::font_ui_bold_italic(), color: default_color, bg: false, underline: false, strike: false, url: None });
                }
            }
            Span::Strike(t) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: C::font_ui(), color: C::c_dim(), bg: false, underline: false, strike: true, url: None });
                }
            }
            Span::Code(t) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: C::font_code(), color: C::c_accent_dark(), bg: true, underline: false, strike: false, url: None });
                }
            }
            Span::Link(t, url) => {
                for ch in t.chars() {
                    items.push(ChStyle { ch, font: C::font_ui(), color: C::c_accent(), bg: false, underline: true, strike: false, url: Some(url.clone()) });
                }
            }
            Span::WikiLink(target) => {
                // 以 wiki: 前缀标记内链，点击时由预览窗口交给便签跳转逻辑而不是浏览器
                let disp = format!("[[{target}]]");
                let url = format!("wiki:{target}");
                for ch in disp.chars() {
                    items.push(ChStyle { ch, font: C::font_ui(), color: C::c_accent_dark(), bg: false, underline: true, strike: false, url: Some(url.clone()) });
                }
            }
        }
    }

    let flush_line = |line_items: &mut Vec<ChStyle>, yy: i32, draw_it: bool| {
        if line_items.is_empty() {
            return;
        }
        if draw_it && yy + lh > client_rc.top && yy < client_rc.bottom {
            let mut cx = x;
            let mut seg_start = 0usize;
            while seg_start < line_items.len() {
                let first = &line_items[seg_start];
                let mut seg_end = seg_start + 1;
                while seg_end < line_items.len() {
                    let a = &line_items[seg_end];
                    if a.font != first.font || a.color != first.color || a.bg != first.bg || a.underline != first.underline || a.strike != first.strike || a.url != first.url {
                        break;
                    }
                    seg_end += 1;
                }
                let seg_str: String = line_items[seg_start..seg_end].iter().map(|i| i.ch).collect();
                let seg_w = measure(hdc, first.font, &seg_str).max(1);
                if first.bg {
                    let bgr = w::RECT { left: cx - 2, top: yy + 2, right: cx + seg_w + 2, bottom: yy + lh - 2 };
                    round_rect(hdc, &bgr, 4, C::c_code_bg(), C::c_code_bg());
                }
                let tr = w::RECT { left: cx, top: yy, right: cx + seg_w + 12, bottom: yy + lh };
                text_rect_font(hdc, first.font, &tr, &seg_str, w::DT_LEFT | w::DT_SINGLELINE, first.color);
                if first.underline {
                    line(hdc, cx, yy + lh - 5, cx + seg_w, yy + lh - 5, first.color, 1);
                }
                if first.strike {
                    line(hdc, cx, yy + lh / 2, cx + seg_w, yy + lh / 2, first.color, 1);
                }
                if let Some(u) = &first.url {
                    COLLECTED_LINKS.with(|cl| {
                        cl.borrow_mut().push(LinkRegion {
                            rect: w::RECT { left: cx, top: yy, right: cx + seg_w, bottom: yy + lh },
                            url: u.clone(),
                        });
                    });
                }
                cx += seg_w;
                seg_start = seg_end;
            }
        }
        line_items.clear();
    };

    let mut line_items: Vec<ChStyle> = Vec::new();
    let mut line_w = 0i32;
    for it in items {
        let cw = char_width(hdc, it.font, it.ch);
        if line_w + cw > width && !line_items.is_empty() {
            flush_line(&mut line_items, *y, draw_enabled);
            *y += lh;
            line_w = 0;
        }
        line_w += cw;
        line_items.push(it);
    }
    flush_line(&mut line_items, *y, draw_enabled);
    *y += lh;
}

fn char_width(hdc: w::HDC, font: w::HFONT, ch: char) -> i32 {
    let mut buf = [0u16; 2];
    let s = ch.encode_utf16(&mut buf);
    let st: String = String::from_utf16(s).unwrap_or_default();
    measure(hdc, font, &st)
}
