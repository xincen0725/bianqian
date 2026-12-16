// GDI 绘制：现代扁平风格
// 设计语言：白底卡片、浅灰暖背景、蓝色强调、圆角徽标、克制的分隔线
// 注意：GDI COLORREF 字节序为 0x00BBGGRR，所有颜色统一走 rgb() 生成
use crate::app;
use crate::controls as C;
use crate::mdview::Block;
use crate::winapi_glue as w;

const WHITE: u32 = C::rgb(255, 255, 255);
const DIVIDER: u32 = C::rgb(236, 239, 243);
const QUOTE_BAR: u32 = C::rgb(170, 190, 214);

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
        ("+ 新建 md", crate::controls::ButtonKind::NewMd),
        ("+ 新建 txt", crate::controls::ButtonKind::NewTxt),
        ("删除", crate::controls::ButtonKind::Delete),
        ("置顶", crate::controls::ButtonKind::Pin),
        ("颜色", crate::controls::ButtonKind::Color),
        ("预览", crate::controls::ButtonKind::Preview),
        ("重命名", crate::controls::ButtonKind::Rename),
        ("导出", crate::controls::ButtonKind::Export),
        ("导入", crate::controls::ButtonKind::Import),
    ]
}

pub fn draw_toolbar(hdc: w::HDC, rc: &w::RECT, hover: i32, pressed: i32) -> ToolbarHit {
    // 白底
    fill(hdc, rc, brush_of(WHITE));
    // 底部 1px 分隔阴影线
    let mut line = *rc;
    line.top = line.bottom - 1;
    fill(hdc, &line, brush_of(C::C_BORDER));

    let labels = toolbar_labels();
    let mut x = 10i32;
    let mut edges: Vec<i32> = Vec::new();

    for (i, (label, _)) in labels.iter().enumerate() {
        // 组别分隔：第 2、7 项前加竖线
        if i == 2 || i == 7 {
            let mut sep = *rc;
            sep.left = x - 2;
            sep.right = x;
            sep.top = 9;
            sep.bottom = rc.bottom - 9;
            fill(hdc, &sep, brush_of(C::C_BORDER));
        }
        let tw = measure(hdc, C::font_ui(), label);
        let bw = (tw + 20).max(56);
        let mut b = w::RECT {
            left: x,
            top: 8,
            right: x + bw,
            bottom: rc.bottom - 8,
        };
        let is_pressed = pressed == i as i32;
        let is_hover = hover == i as i32 && pressed < 0;
        if is_pressed {
            round_rect(hdc, &b, 8, C::C_ACCENT_BG, C::C_ACCENT_BORDER);
        } else if is_hover {
            round_rect(hdc, &b, 8, C::C_HOVER, C::C_ACCENT_BORDER);
        } else {
            round_rect(hdc, &b, 8, C::rgb(250, 251, 252), C::C_BORDER);
        }
        // 文字
        if is_pressed {
            b.top += 1;
            b.left += 1;
        }
        let fg = if is_pressed || is_hover {
            C::C_ACCENT_DARK
        } else {
            C::C_TEXT
        };
        text_rect_font(
            hdc,
            C::font_ui(),
            &b,
            label,
            w::DT_CENTER | w::DT_VCENTER | w::DT_SINGLELINE,
            fg,
        );
        x += bw + 6;
        edges.push(x);
    }

    // 右侧水印
    let mut wr = *rc;
    wr.left = x + 8;
    wr.right = rc.right - 12;
    text_rect_font(
        hdc,
        C::font_ui(),
        &wr,
        "便签",
        w::DT_RIGHT | w::DT_VCENTER | w::DT_SINGLELINE,
        C::rgb(168, 176, 186),
    );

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
    96
}

pub fn draw_note_item(hdc: w::HDC, rc: &w::RECT, idx: usize, selected: bool, hover: bool) {
    let notes = app::with(|st| st.visible());
    let Some(note) = notes.get(idx) else {
        return;
    };

    // 底色
    if selected {
        fill(hdc, rc, brush_of(C::C_ACCENT_BG));
    } else if hover {
        fill(hdc, rc, brush_of(C::C_HOVER));
    } else {
        fill(hdc, rc, brush_of(WHITE));
    }

    // 左侧颜色条：选中时用强调蓝加亮
    let mut strip = *rc;
    strip.right = strip.left + if selected { 5 } else { 4 };
    if selected {
        fill(hdc, &strip, brush_of(C::C_ACCENT));
    } else if note.color >= 0 && note.color < 6 {
        let c = C::COLOR_PALETTE[note.color as usize];
        let b = brush_of(c);
        fill(hdc, &strip, b);
        unsafe {
            w::DeleteObject(b as w::HGDIOBJ);
        }
    }

    let pad = 14i32;

    // 第 1 行：标题（+置顶标记）——矩形给足 24px，杜绝字形半截
    let mut tr = *rc;
    tr.left += pad;
    tr.top += 8;
    tr.right -= pad;
    tr.bottom = tr.top + 24;
    let mut title = note.title.clone();
    if note.pinned {
        title = format!("• {title}");
    }
    text_rect_font(
        hdc,
        C::font_ui_bold(),
        &tr,
        &title,
        w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
        if selected { C::C_ACCENT_DARK } else { C::C_TEXT },
    );

    // 第 2 行：标签 pills
    let mut yy = tr.bottom + 4;
    if !note.tags.is_empty() {
        let mut px = rc.left + pad;
        for t in note.tags.iter().take(3) {
            let tag_disp = format!("#{t}");
            let tw = measure(hdc, C::font_ui(), &tag_disp);
            let pw = tw + 16;
            let pill = w::RECT {
                left: px,
                top: yy,
                right: px + pw,
                bottom: yy + 22,
            };
            round_rect(hdc, &pill, 5, C::C_ACCENT_BG, C::C_ACCENT_BORDER);
            let mut pr = pill;
            pr.left += 7;
            pr.right -= 7;
            text_rect_font(
                hdc,
                C::font_ui(),
                &pr,
                &tag_disp,
                w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE,
                C::C_ACCENT_DARK,
            );
            px += pw + 6;
        }
        yy += 26;
    }

    // 第 3 行：摘要（浅灰）——矩形 22px 高
    let mut sr = *rc;
    sr.left += pad;
    sr.right -= pad;
    sr.top = yy + 2;
    sr.bottom = sr.top + 22;
    let body = crate::io::read_body(note);
    let summary = body
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_start_matches(|c| c == '-' || c == '*' || c == '>').trim())
        .unwrap_or("")
        .to_string();
    if !summary.is_empty() {
        text_rect_font(
            hdc,
            C::font_ui(),
            &sr,
            &summary,
            w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
            C::C_DIM,
        );
    }

    // 卡片底部细分隔线
    let mut div = *rc;
    div.top = rc.bottom - 1;
    fill(hdc, &div, brush_of(DIVIDER));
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
// 标签面板
// ---------------------------------------------------------------

pub fn draw_tags_panel(hdc: w::HDC, rc: &w::RECT) {
    // 微妙底色区分
    fill(hdc, rc, brush_of(C::C_PANEL));
    let mut hr = *rc;
    hr.left += 12;
    hr.top += 9;
    hr.right -= 12;
    hr.bottom = hr.top + 20;
    text_rect_font(
        hdc,
        C::font_ui_bold(),
        &hr,
        "标签",
        w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE,
        C::C_DIM,
    );

    let tags = app::with(|st| {
        let mut v: Vec<(String, usize)> = Vec::new();
        for t in st.all_tags() {
            let c = st.items.iter().filter(|n| n.tags.contains(&t) && !n.deleted).count();
            v.push((t, c));
        }
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    });
    for (i, (t, c)) in tags.iter().enumerate() {
        let top = 34 + i as i32 * 34;
        let item = w::RECT {
            left: rc.left + 6,
            top,
            right: rc.right - 6,
            bottom: top + 30,
        };
        let active = app::with(|st| st.filter == format!("#{t}"));
        if active {
            round_rect(hdc, &item, 5, C::C_ACCENT_BG, C::C_ACCENT_BORDER);
        } else {
            round_rect(hdc, &item, 5, WHITE, C::C_BORDER);
        }
        if active {
            let mut bar = item;
            bar.right = bar.left + 3;
            fill(hdc, &bar, brush_of(C::C_ACCENT));
        }
        let mut tr = item;
        tr.left += 12;
        tr.right -= 34;
        text_rect_font(
            hdc,
            C::font_ui(),
            &tr,
            t,
            w::DT_LEFT | w::DT_VCENTER | w::DT_SINGLELINE,
            if active { C::C_ACCENT_DARK } else { C::C_TEXT },
        );
        let mut cr = item;
        cr.right -= 10;
        cr.left = cr.right - 24;
        text_rect_font(
            hdc,
            C::font_ui(),
            &cr,
            &c.to_string(),
            w::DT_RIGHT | w::DT_VCENTER | w::DT_SINGLELINE,
            C::C_DIM,
        );
    }
}

// ---------------------------------------------------------------
// Markdown 预览
// ---------------------------------------------------------------

pub fn draw_markdown(hdc: w::HDC, rc: &w::RECT, blocks: &[Block], scroll_y: i32) {
    fill(hdc, rc, brush_of(WHITE));
    let mut y = rc.top + 12 - scroll_y;
    let x = rc.left + 16;
    let content_w = (rc.w() - 32).max(40);

    for b in blocks {
        match b {
            Block::Heading(level, spans) => {
                let h = match level {
                    1 => 30,
                    2 => 25,
                    _ => 21,
                };
                y += 6;
                let mut r = w::RECT {
                    left: x,
                    top: y,
                    right: x + content_w,
                    bottom: y + h,
                };
                if r.top < rc.bottom && r.bottom > rc.top {
                    text_rect_font(
                        hdc,
                        C::font_title(),
                        &r,
                        &flatten(spans),
                        w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
                        C::C_TEXT,
                    );
                }
                y += h;
            }
            Block::Paragraph(spans) => {
                y = draw_spans(hdc, spans, x, y, content_w, rc, C::C_TEXT);
                y += 8;
            }
            Block::Code(lines, lang) => {
                y += 4;
                let block_h = lines.len() as i32 * 18 + 10;
                let mut bg = w::RECT {
                    left: x - 4,
                    top: y - 2,
                    right: x + content_w + 4,
                    bottom: y + block_h,
                };
                round_rect(hdc, &bg, 5, C::C_CODE_BG, C::C_BORDER);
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
                        text_rect_font(
                            hdc,
                            C::font_edit(),
                            &r,
                            &disp,
                            w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS,
                            C::C_DIM,
                        );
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
                    fill(hdc, &bar, brush_of(QUOTE_BAR));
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
                        text_rect_font(hdc, C::font_ui(), &r, "•", w::DT_LEFT | w::DT_SINGLELINE, C::C_ACCENT);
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
                fill(hdc, &r, brush_of(C::C_BORDER));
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
            crate::mdview::Span::Code(t) => (t.clone(), C::C_ACCENT_DARK, C::font_edit()),
            crate::mdview::Span::Link(t, url) => {
                let mut r = w::RECT {
                    left: x + line_width,
                    top: yy,
                    right: x + width,
                    bottom: yy + lh,
                };
                let disp = format!("{t}");
                text_rect_font(hdc, C::font_ui(), &r, &disp, w::DT_LEFT | w::DT_SINGLELINE | w::DT_END_ELLIPSIS, C::C_ACCENT);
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
