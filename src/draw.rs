// GDI 绘制：现代扁平风格
// 设计语言：白底卡片、浅灰暖背景、蓝色强调、圆角徽标、克制的分隔线
use crate::app;
use crate::controls as C;
use crate::mdview::Block;
use crate::winapi_glue as w;

pub fn set_font(hdc: w::HDC, hfont: w::HFONT) {
    unsafe {
        w::SelectObject(hdc, hfont as w::HGDIOBJ);
    }
}

pub fn set_color(hdc: w::HDC, bg: Option<w::COLORREF>, fg: w::COLORREF) {
    unsafe {
        if let Some(b) = bg {
            w::SetBkColor(hdc, b);
        }
        w::SetTextColor(hdc, fg);
    }
}

pub fn fill(hdc: w::HDC, rc: &w::RECT, brush: w::HBRUSH) {
    unsafe {
        w::FillRect(hdc, rc, brush);
    }
}

pub fn brush_of(color: u32) -> w::HBRUSH {
    unsafe { w::CreateSolidBrush(color) }
}

pub fn pen_of(color: u32) -> w::HGDIOBJ {
    unsafe { w::CreatePen(0 /* PS_SOLID */, 1, color) }
}

pub fn round_rect(hdc: w::HDC, rc: &w::RECT, r: i32, fill_color: u32, border_color: u32) {
    unsafe {
        let br = brush_of(fill_color);
        let sel = w::SelectObject(hdc, br as w::HGDIOBJ);
        let pen = pen_of(border_color);
        let selp = w::SelectObject(hdc, pen);
        w::RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, r * 2, r * 2);
        w::SelectObject(hdc, selp);
        w::SelectObject(hdc, sel);
        w::DeleteObject(pen);
        w::DeleteObject(br as w::HGDIOBJ);
    }
}

pub fn text_rect(hdc: w::HDC, rc: &w::RECT, s: &str, flags: u32) {
    let ws = w::w(s);
    unsafe {
        let mut r = *rc;
        w::DrawTextW(hdc, ws.as_ptr(), (ws.len() - 1) as i32, &mut r, flags);
    }
}

pub fn text_rect_font(
    hdc: w::HDC,
    font: w::HFONT,
    rc: &w::RECT,
    s: &str,
    flags: u32,
    color: u32,
) {
    set_font(hdc, font);
    set_color(hdc, None, color);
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
// 工具栏
// ---------------------------------------------------------------

pub struct ToolbarHit {
    pub count: usize,
    pub edges: Vec<i32>,
}

/// 工具栏按钮定义：标签 → 语义
pub fn toolbar_labels() -> [(&'static str, crate::controls::ButtonKind); 9] {
    [
        ("＋ 新建 md", crate::controls::ButtonKind::NewMd),
        ("＋ 新建 txt", crate::controls::ButtonKind::NewTxt),
        ("🗑 删除", crate::controls::ButtonKind::Delete),
        ("📌 置顶", crate::controls::ButtonKind::Pin),
        ("◐ 颜色", crate::controls::ButtonKind::Color),
        ("👁 预览", crate::controls::ButtonKind::Preview),
        ("✎ 重命名", crate::controls::ButtonKind::Rename),
        ("⇩ 导出", crate::controls::ButtonKind::Export),
        ("⇧ 导入", crate::controls::ButtonKind::Import),
    ]
}

pub fn draw_toolbar(hdc: w::HDC, rc: &w::RECT, hover: i32, pressed: i32) -> ToolbarHit {
    // 白底
    fill(hdc, rc, brush_of(0x00FFFFFF));
    // 底部 1px 分隔阴影线
    let mut line = *rc;
    line.top = line.bottom - 1;
    fill(hdc, &line, brush_of(0x00E4E4E0));

    let labels = toolbar_labels();
    let mut x = 10i32;
    let mut edges: Vec<i32> = Vec::new();

    for (i, (label, _)) in labels.iter().enumerate() {
        // 组别分隔：第 2、7 项前加竖线
        if i == 2 || i == 7 {
            let mut sep = *rc;
            sep.left = x - 2;
            sep.right = x;
            sep.top = 10;
            sep.bottom = rc.bottom - 10;
            fill(hdc, &sep, brush_of(0x00E8E8E4));
        }
        let tw = measure(hdc, C::font_ui(), label);
        let bw = (tw + 22).max(56);
        let mut b = w::RECT {
            left: x,
            top: 8,
            right: x + bw,
            bottom: rc.bottom - 8,
        };
        let is_pressed = pressed == i as i32;
        let is_hover = hover == i as i32 && pressed < 0;
        if is_pressed {
            round_rect(hdc, &b, 6, 0x00E3EAF3, 0x00C8D2DC);
        } else if is_hover {
            round_rect(hdc, &b, 6, 0x00EEF2F7, 0x00DCE4EC);
        } else {
            round_rect(hdc, &b, 6, 0x00FAFAF8, 0x00EEEEEA);
        }
        // 文字
        if is_pressed {
            b.top += 1;
            b.left += 1;
        }
        text_rect_font(hdc, C::font_ui(), &b, label, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, C::C_TEXT);
        x += bw + 6;
        edges.push(x);
    }

    // 右侧水印
    let mut wr = *rc;
    wr.left = x + 8;
    wr.right = rc.right - 12;
    text_rect_font(hdc, C::font_ui(), &wr, "便签", w::DT_RIGHT | w::DT_VCENTER | w::DT_SINGLELINE, C::C_DIM);

    ToolbarHit {
        count: labels.len(),
        edges,
    }
}

pub fn toolbar_hit_index(edges: &[i32], x: i32, y: i32, toolbar_rc: &w::RECT) -> i32 {
    if y < toolbar_rc.top || y > toolbar_rc.bottom {
        return -1;
    }
    // 第一个按钮左边距为 10；按钮之间夹 6px 间隙归入左侧按钮
    let mut prev = 10;
    for (i, e) in edges.iter().enumerate() {
        if x >= prev && x < *e {
            return i as i32;
        }
        prev = *e;
    }
    -1
}

// ---------------------------------------------------------------
// 列表项
// ---------------------------------------------------------------

pub fn note_item_height() -> i32 {
    78
}

pub fn draw_note_item(hdc: w::HDC, rc: &w::RECT, idx: usize, selected: bool, hover: bool) {
    let notes = app::with(|st| st.visible());
    let Some(note) = notes.get(idx) else {
        return;
    };

    // 底色
    if selected {
        fill(hdc, rc, brush_of(0x00E8F0FE));
    } else if hover {
        fill(hdc, rc, brush_of(0x00F4F6F9));
    } else {
        fill(hdc, rc, brush_of(0x00FFFFFF));
    }

    // 左侧颜色条
    if note.color >= 0 && note.color < 6 {
        let c = C::COLOR_PALETTE[note.color as usize];
        let b = brush_of(c);
        let mut strip = *rc;
        strip.right = strip.left + 4;
        fill(hdc, &strip, b);
        unsafe {
            w::DeleteObject(b as w::HGDIOBJ);
        }
    }

    let pad = 12i32;

    // 第 1 行：标题（+置顶标记）
    let mut tr = *rc;
    tr.left += pad;
    tr.top += 10;
    tr.right -= pad;
    tr.bottom = tr.top + 22;
    let mut title = note.title.clone();
    if note.pinned {
        title = format!("📌 {title}");
    }
    text_rect_font(
        hdc,
        C::font_ui_bold(),
        &tr,
        &title,
        w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
        if selected { 0x00174EA6 } else { C::C_TEXT },
    );

    // 第 2 行：标签 pills
    let mut yy = tr.bottom + 4;
    if !note.tags.is_empty() {
        let mut px = rc.left + pad;
        for t in note.tags.iter().take(3) {
            let tag_disp = format!("#{t}");
            let tw = measure(hdc, C::font_ui(), &tag_disp);
            let pill = w::RECT {
                left: px,
                top: yy,
                right: px + tw + 14,
                bottom: yy + 20,
            };
            if pill.right < rc.right - 8 {
                round_rect(hdc, &pill, 9, 0x00E8F0FE, 0x00D2E3FC);
                let mut tr2 = pill;
                tr2.top += 1;
                text_rect_font(hdc, C::font_ui(), &tr2, &tag_disp, w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE, 0x001A73E8);
                px = pill.right + 6;
            } else {
                break;
            }
        }
        yy += 24;
    } else {
        yy += 4;
    }

    // 第 3 行：摘要
    let body = crate::io::read_body(note);
    let snippet = crate::util::snippet(&body, 42);
    let mut sr = *rc;
    sr.left += pad;
    sr.top = yy;
    sr.right -= pad;
    sr.bottom = rc.bottom - 8;
    text_rect_font(hdc, C::font_ui(), &sr, &snippet, w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::C_DIM);

    // 底部 1px 分隔（非选中）
    if !selected {
        let mut ln = *rc;
        ln.top = ln.bottom - 1;
        let b = brush_of(0x00EFEFEC);
        ln.left += pad;
        ln.right -= pad;
        fill(hdc, &ln, b);
        unsafe {
            w::DeleteObject(b as w::HGDIOBJ);
        }
    }
}

// ---------------------------------------------------------------
// 标签面板
// ---------------------------------------------------------------

pub fn draw_tags_panel(hdc: w::HDC, rc: &w::RECT) {
    // 浅灰底（与列表区区分）
    fill(hdc, rc, brush_of(0x00F7F7F5));

    // 标题
    let mut hr = *rc;
    hr.left += 14;
    hr.top += 10;
    hr.bottom = hr.top + 18;
    text_rect_font(hdc, C::font_ui_bold(), &hr, "标签", w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE, C::C_DIM);

    let mut y = hr.bottom + 6;
    let tags = app::with(|st| {
        let mut v: Vec<(String, usize)> = Vec::new();
        for t in st.all_tags() {
            let c = st.items.iter().filter(|n| n.tags.contains(&t)).count();
            v.push((t, c));
        }
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    });

    for (t, c) in &tags {
        let active = app::with(|st| st.filter == format!("#{t}"));
        let item = w::RECT {
            left: rc.left + 6,
            top: y,
            right: rc.right - 6,
            bottom: y + 30,
        };
        if active {
            round_rect(hdc, &item, 6, 0x00E8F0FE, 0x00D2E3FC);
        } else {
            fill(hdc, &item, brush_of(0x00FFFFFF));
        }
        // 激活竖条
        if active {
            let mut bar = item;
            bar.left += 0;
            bar.right = bar.left + 3;
            fill(hdc, &bar, brush_of(0x001A73E8));
        }
        let mut tr = item;
        tr.left += 12;
        tr.right -= 8;
        let disp = format!("{t}  {c}");
        text_rect_font(
            hdc,
            C::font_ui(),
            &tr,
            &disp,
            w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE,
            if active { 0x00174EA6 } else { C::C_TEXT },
        );
        y += 34;
    }
}

pub fn tag_hit(y: i32, tags_count: usize) -> i32 {
    let mut top = 34;
    for i in 0..tags_count {
        if y >= top && y < top + 30 {
            return i as i32;
        }
        top += 34;
    }
    -1
}

// ---------------------------------------------------------------
// Markdown 预览
// ---------------------------------------------------------------

pub fn draw_markdown(hdc: w::HDC, rc: &w::RECT, blocks: &[Block], scroll_y: i32) {
    fill(hdc, rc, brush_of(0x00FFFFFF));
    let mut y = rc.top + 10 - scroll_y;
    let x = rc.left + 14;
    let content_w = (rc.w() - 28).max(40);

    for b in blocks {
        match b {
            Block::Heading(level, spans) => {
                let h = match level {
                    1 => 28,
                    2 => 24,
                    _ => 20,
                };
                y += 6;
                let mut r = w::RECT {
                    left: x,
                    top: y,
                    right: x + content_w,
                    bottom: y + h,
                };
                if r.top < rc.bottom && r.bottom > rc.top {
                    text_rect_font(hdc, C::font_title(), &r, &flatten(spans), w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::C_TEXT);
                }
                y += h;
            }
            Block::Paragraph(spans) => {
                y = draw_spans(hdc, spans, x, y, content_w, rc, C::C_TEXT);
                y += 8;
            }
            Block::Code(lines, lang) => {
                y += 4;
                // 代码块浅底
                let block_h = lines.len() as i32 * 18 + 10;
                let mut bg = w::RECT {
                    left: x - 4,
                    top: y - 2,
                    right: x + content_w + 4,
                    bottom: y + block_h,
                };
                round_rect(hdc, &bg, 5, 0x00F6F6F4, 0x00ECECE8);
                for (i, l) in lines.iter().enumerate() {
                    let lh = 18;
                    let mut r = w::RECT {
                        left: x + 4,
                        top: y + 3 + i as i32 * lh,
                        right: x + content_w - 4,
                        bottom: y + 3 + i as i32 * lh + lh,
                    };
                    if r.top < rc.bottom && r.bottom > rc.top {
                        let disp = if i == 0 && !lang.is_empty() {
                            format!("[{}] {}", lang, l)
                        } else {
                            l.clone()
                        };
                        text_rect_font(hdc, C::font_edit(), &r, &disp, w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::C_DIM);
                    }
                }
                y += block_h + 8;
            }
            Block::Quote(groups) => {
                for g in groups {
                    let mut bar = w::RECT {
                        left: x,
                        top: y,
                        right: x + 3,
                        bottom: y + 18,
                    };
                    fill(hdc, &bar, brush_of(0x00C8C8C8));
                    y = draw_spans(hdc, g, x + 12, y, content_w - 12, rc, C::C_DIM);
                }
                y += 8;
            }
            Block::List(items) => {
                for (indent, spans) in items {
                    let ind = *indent as i32 * 16;
                    let mut r = w::RECT {
                        left: x + ind,
                        top: y,
                        right: x + ind + 16,
                        bottom: y + 18,
                    };
                    if r.top < rc.bottom && r.bottom > rc.top {
                        text_rect_font(hdc, C::font_ui(), &r, "•", w::DT_LEFT | w::DT_SINGLELINE, C::C_DIM);
                    }
                    y = draw_spans(hdc, spans, x + ind + 16, y, content_w - ind - 16, rc, C::C_TEXT);
                }
                y += 8;
            }
            Block::Rule => {
                y += 4;
                let mut r = w::RECT {
                    left: x,
                    top: y,
                    right: x + content_w,
                    bottom: y + 1,
                };
                fill(hdc, &r, brush_of(0x00E0E0DC));
                y += 10;
            }
        }
    }
}

fn draw_spans(
    hdc: w::HDC,
    spans: &[crate::mdview::Span],
    x: i32,
    y: i32,
    width: i32,
    rc: &w::RECT,
    default_color: u32,
) -> i32 {
    let mut yy = y;
    let lh = 18i32;
    let mut line = String::new();
    let mut line_width = 0i32;

    for span in spans {
        let (txt, color, font) = match span {
            crate::mdview::Span::Text(t) => (t.clone(), default_color, C::font_ui()),
            crate::mdview::Span::Bold(t) => (t.clone(), default_color, C::font_ui_bold()),
            crate::mdview::Span::Italic(t) => (t.clone(), C::C_DIM, C::font_ui()),
            crate::mdview::Span::Code(t) => (t.clone(), 0x00174EA6, C::font_edit()),
            crate::mdview::Span::Link(t, url) => {
                let mut r = w::RECT {
                    left: x + line_width,
                    top: yy,
                    right: x + width,
                    bottom: yy + lh,
                };
                let disp = format!("{t}");
                text_rect_font(hdc, C::font_ui(), &r, &disp, w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, 0x001A73E8);
                line_width += measure(hdc, C::font_ui(), &disp);
                let _ = url;
                continue;
            }
        };
        for ch in txt.chars() {
            let cw = measure_char(hdc, font, ch);
            if line_width + cw > width && !line.is_empty() {
                let mut r = w::RECT {
                    left: x,
                    top: yy,
                    right: x + width,
                    bottom: yy + lh,
                };
                if r.top < rc.bottom && r.bottom > rc.top {
                    text_rect_font(hdc, font, &r, &line, w::DT_LEFT | w::DT_SINGLELINE, color);
                }
                line.clear();
                line_width = 0;
                yy += lh;
            }
            line.push(ch);
            line_width += cw;
        }
    }
    if !line.is_empty() {
        let mut r = w::RECT {
            left: x,
            top: yy,
            right: x + width,
            bottom: yy + lh,
        };
        if r.top < rc.bottom && r.bottom > rc.top {
            text_rect_font(hdc, C::font_ui(), &r, &line, w::DT_LEFT | w::DT_SINGLELINE, default_color);
        }
        yy += lh;
    }
    yy
}

fn measure_char(hdc: w::HDC, font: w::HFONT, ch: char) -> i32 {
    let mut buf = [0u16; 2];
    let s = ch.encode_utf16(&mut buf);
    measure(hdc, font, &String::from_utf16_lossy(s))
}

fn flatten(spans: &[crate::mdview::Span]) -> String {
    let mut s = String::new();
    for sp in spans {
        match sp {
            crate::mdview::Span::Text(t)
            | crate::mdview::Span::Bold(t)
            | crate::mdview::Span::Italic(t)
            | crate::mdview::Span::Code(t) => s.push_str(t),
            crate::mdview::Span::Link(t, _url) => s.push_str(t),
        }
    }
    s
}