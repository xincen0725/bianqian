// 极简 Markdown 预览：把 md 文本解析为渲染块，由控件自绘层画出来。
// 覆盖：标题 / 粗斜 / 行内代码 / 代码围栏 / 引用 / 无序与有序列表 / 分隔线 / 链接。

#[derive(Clone, Debug)]
pub enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Link(String, String), // 文字, url
}

#[derive(Clone, Debug)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    Code(Vec<String>, String), // 行, 语言标注
    Quote(Vec<Vec<Span>>),
    List(Vec<(usize, Vec<Span>)>), // 每个条目: 缩进级别, 内容
    Rule,
}

pub fn parse(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut code_lang = String::new();
    let mut in_code = false;

    let mut quote_buf: Vec<Vec<Span>> = Vec::new();
    let mut list_buf: Option<Vec<(usize, Vec<Span>)>> = None;
    let mut para_buf: Vec<Span> = Vec::new();

    macro_rules! flush_para {
        () => {
            if !para_buf.is_empty() {
                out.push(Block::Paragraph(std::mem::take(&mut para_buf)));
            }
        };
    }
    macro_rules! flush_quote {
        () => {
            if !quote_buf.is_empty() {
                out.push(Block::Quote(std::mem::take(&mut quote_buf)));
            }
        };
    }
    macro_rules! flush_list {
        () => {
            if let Some(l) = list_buf.take() {
                out.push(Block::List(l));
            }
        };
    }
    macro_rules! flush_all {
        () => {
            flush_para!();
            flush_quote!();
            flush_list!();
        };
    }

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');

        // 代码围栏
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            if in_code {
                out.push(Block::Code(std::mem::take(&mut code_lines), code_lang.clone()));
                in_code = false;
            } else {
                flush_all!();
                code_lang = rest.trim().to_string();
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_lines.push(line.to_string());
            continue;
        }

        let t = line.trim();

        if t.is_empty() {
            flush_all!();
            continue;
        }

        // 分隔线
        if t == "---" || t == "***" || t == "___" {
            flush_all!();
            out.push(Block::Rule);
            continue;
        }

        // 标题
        if let Some((level, body)) = parse_heading(t) {
            flush_all!();
            out.push(Block::Heading(level, inline(body)));
            continue;
        }

        // 引用
        if let Some(body) = t.strip_prefix('>') {
            flush_para!();
            flush_list!();
            quote_buf.push(inline(body.trim_start()));
            continue;
        }
        flush_quote!();

        // 列表（有序/无序）
        if let Some((indent, body)) = parse_list_item(t) {
            flush_para!();
            let entry = (indent, inline(body));
            match &mut list_buf {
                Some(l) => l.push(entry),
                None => list_buf = Some(vec![entry]),
            }
            continue;
        }
        flush_list!();

        // 普通段落行
        if para_buf.is_empty() {
            para_buf = inline(&line);
        } else {
            para_buf.push(Span::Text(" ".into()));
            para_buf.extend(inline(&line));
        }
    }

    if in_code {
        out.push(Block::Code(code_lines, code_lang));
    }
    flush_all!();

    out
}

fn parse_heading(t: &str) -> Option<(u8, &str)> {
    let n = t.chars().take_while(|c| *c == '#').count();
    if n >= 1 && n <= 6 && t.chars().nth(n) == Some(' ') {
        Some((n as u8, t[n + 1..].trim()))
    } else {
        None
    }
}

/// 列表项：返回缩进级别（按前导空格/制表符）与内容
fn parse_list_item(t: &str) -> Option<(usize, &str)> {
    let indent = t.len() - t.trim_start().len();
    let body = t.trim_start();
    if let Some(rest) = body.strip_prefix("- ") {
        return Some((indent / 2, rest));
    }
    if let Some(rest) = body.strip_prefix("* ") {
        return Some((indent / 2, rest));
    }
    if let Some(rest) = body.strip_prefix("+ ") {
        return Some((indent / 2, rest));
    }
    let digits = body.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && body[digits..].starts_with(". ") {
        return Some((indent / 2, &body[digits + 2..]));
    }
    None
}

/// 行内解析：**粗** *斜* `码` [文字](url)
fn inline(s: &str) -> Vec<Span> {
    let bytes = s.as_bytes();
    let mut out: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let n = bytes.len();
    let mut i = 0usize;

    macro_rules! push_plain {
        () => {
            if !plain.is_empty() {
                out.push(Span::Text(std::mem::take(&mut plain)));
            }
        };
    }

    while i < n {
        let c = bytes[i];
        if c == b'*' {
            // **bold**
            if i + 1 < n && bytes[i + 1] == b'*' {
                if let Some(end_rel) = s[i + 2..].find("**") {
                    let end = i + 2 + end_rel;
                    push_plain!();
                    out.push(Span::Bold(s[i + 2..end].to_string()));
                    i = end + 2;
                    continue;
                }
            } else if let Some(end_rel) = s[i + 1..].find('*') {
                let end = i + 1 + end_rel;
                push_plain!();
                out.push(Span::Italic(s[i + 1..end].to_string()));
                i = end + 1;
                continue;
            }
            plain.push('*');
            i += 1;
            continue;
        }
        if c == b'_' && i + 1 < n && bytes[i + 1] == b'_' {
            if let Some(end_rel) = s[i + 2..].find("__") {
                let end = i + 2 + end_rel;
                push_plain!();
                out.push(Span::Bold(s[i + 2..end].to_string()));
                i = end + 2;
                continue;
            }
            plain.push('_');
            i += 1;
            continue;
        }
        if c == b'`' {
            if let Some(end_rel) = s[i + 1..].find('`') {
                let end = i + 1 + end_rel;
                push_plain!();
                out.push(Span::Code(s[i + 1..end].to_string()));
                i = end + 1;
                continue;
            }
            plain.push('`');
            i += 1;
            continue;
        }
        if c == b'[' {
            if let Some(mid_rel) = s[i + 1..].find("](") {
                let text_end = i + 1 + mid_rel;
                if let Some(close_rel) = s[text_end + 2..].find(')') {
                    let url_end = text_end + 2 + close_rel;
                    push_plain!();
                    out.push(Span::Link(
                        s[i + 1..text_end].to_string(),
                        s[text_end + 2..url_end].to_string(),
                    ));
                    i = url_end + 1;
                    continue;
                }
            }
            plain.push('[');
            i += 1;
            continue;
        }
        plain.push(c as char);
        i += 1;
    }
    push_plain!();
    out
}