// Markdown 解析为渲染块与行内 Span（纯 UTF-8 安全解析）

#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    Strike(String),
    Code(String),
    Link(String, String), // 显示文字, URL
}

#[derive(Clone, Debug)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    Code(Vec<String>, String), // 行, 语言标注
    Quote(Vec<Vec<Span>>),
    /// (缩进级别, 前缀符号字符串 [• / 1. / ☐ / ☑], 内容)
    ListItem(usize, String, Vec<Span>),
    Rule,
}

pub fn parse(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut code_lang = String::new();
    let mut in_code = false;

    let mut quote_buf: Vec<Vec<Span>> = Vec::new();
    let mut para_lines: Vec<String> = Vec::new();

    fn flush_para(out: &mut Vec<Block>, lines: &mut Vec<String>) {
        if !lines.is_empty() {
            let joined = lines.join(" ");
            out.push(Block::Paragraph(inline(&joined)));
            lines.clear();
        }
    }
    fn flush_quote(out: &mut Vec<Block>, q: &mut Vec<Vec<Span>>) {
        if !q.is_empty() {
            out.push(Block::Quote(std::mem::take(q)));
        }
    }

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');

        if line.trim_start().starts_with("```") {
            if in_code {
                out.push(Block::Code(std::mem::take(&mut code_lines), std::mem::take(&mut code_lang)));
                in_code = false;
            } else {
                flush_para(&mut out, &mut para_lines);
                flush_quote(&mut out, &mut quote_buf);
                let rest = line.trim_start().trim_start_matches('`');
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
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            continue;
        }

        if is_rule(t) {
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            out.push(Block::Rule);
            continue;
        }

        if let Some((level, body)) = parse_heading(line) {
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            out.push(Block::Heading(level, inline(body)));
            continue;
        }

        if let Some(body) = t.strip_prefix('>') {
            flush_para(&mut out, &mut para_lines);
            let stripped = body.trim_start();
            quote_buf.push(inline(stripped));
            continue;
        }
        flush_quote(&mut out, &mut quote_buf);

        if let Some((indent, prefix, body)) = parse_list_item(line) {
            flush_para(&mut out, &mut para_lines);
            out.push(Block::ListItem(indent, prefix, inline(body)));
            continue;
        }

        para_lines.push(t.to_string());
    }

    if in_code {
        out.push(Block::Code(code_lines, code_lang));
    }
    flush_para(&mut out, &mut para_lines);
    flush_quote(&mut out, &mut quote_buf);

    out
}

fn is_rule(t: &str) -> bool {
    let s = t.replace(' ', "");
    if s.len() >= 3 {
        s.chars().all(|c| c == '-') || s.chars().all(|c| c == '*') || s.chars().all(|c| c == '_')
    } else {
        false
    }
}

fn parse_heading(line: &str) -> Option<(u8, &str)> {
    let t = line.trim_start();
    let n = t.chars().take_while(|c| *c == '#').count();
    if n >= 1 && n <= 6 && t[n..].starts_with(' ') {
        let body = t[n..].trim();
        // 去掉可选的尾部闭合 #（标准 ATX 闭合序列，如 "# 标题 #"）
        let trimmed = body.trim_end();
        let body = trimmed.trim_end_matches('#').trim_end();
        Some((n as u8, body))
    } else {
        None
    }
}

fn parse_list_item(line: &str) -> Option<(usize, String, &str)> {
    let lead_bytes = line.len() - line.trim_start_matches([' ', '\t']).len();
    let lead = &line[..lead_bytes];
    let indent_cols: usize = lead.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let indent = indent_cols / 2;
    let body = &line[lead_bytes..];

    // GFM 任务列表 - [ ] / - [x]
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = body.strip_prefix(marker) {
            if let Some(task) = rest.strip_prefix("[ ] ") {
                return Some((indent, "☐".into(), task));
            }
            if rest.len() >= 4 {
                let lower = rest.to_lowercase();
                if lower.starts_with("[x] ") {
                    return Some((indent, "☑".into(), &rest[4..]));
                }
            }
            return Some((indent, "•".into(), rest));
        }
    }
    let digits = body.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && body[digits..].starts_with(". ") {
        let num = &body[..digits];
        return Some((indent, format!("{num}."), &body[digits + 2..]));
    }
    None
}

/// 行内解析：**粗体** __粗体__ *斜体* _斜体_ ~~删除线~~ `代码` [文字](url)。
/// 全程按字符边界推进 UTF-8，普通文本以 char 入串，杜绝按字节 push 产生乱码。
fn inline(s: &str) -> Vec<Span> {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut i = 0usize;

    macro_rules! push_plain {
        () => {
            if !plain.is_empty() {
                out.push(Span::Text(std::mem::take(&mut plain)));
            }
        };
    }

    let find_seq = |from: usize, seq: &[char]| -> Option<usize> {
        if seq.is_empty() || from >= n {
            return None;
        }
        let m = seq.len();
        let mut j = from;
        while j + m <= n {
            if chars[j..j + m] == *seq {
                return Some(j);
            }
            j += 1;
        }
        None
    };

    while i < n {
        let c = chars[i];
        // 转义 \* \_ \# \` \\ \[ 等
        if c == '\\' && i + 1 < n && matches!(chars[i + 1], '*' | '_' | '`' | '\\' | '[' | ']' | '#' | '~') {
            plain.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '*' {
            if i + 1 < n && chars[i + 1] == '*' {
                if let Some(end) = find_seq(i + 2, &['*', '*']) {
                    if end > i + 2 {
                        push_plain!();
                        let inner: String = chars[i + 2..end].iter().collect();
                        out.push(Span::Bold(inline_plain_bold(&inner)));
                        i = end + 2;
                        continue;
                    }
                }
            } else if let Some(end) = find_seq(i + 1, &['*']) {
                if end > i + 1 {
                    push_plain!();
                    let inner: String = chars[i + 1..end].iter().collect();
                    out.push(Span::Italic(inner));
                    i = end + 1;
                    continue;
                }
            }
            plain.push('*');
            i += 1;
            continue;
        }
        if c == '_' {
            if i + 1 < n && chars[i + 1] == '_' {
                if let Some(end) = find_seq(i + 2, &['_', '_']) {
                    if end > i + 2 {
                        push_plain!();
                        let inner: String = chars[i + 2..end].iter().collect();
                        out.push(Span::Bold(inner));
                        i = end + 2;
                        continue;
                    }
                }
            } else {
                // _斜体_ 要求两侧不为字母数字（避免变量名 a_b_c 误判）
                let prev_alnum = i > 0 && chars[i - 1].is_alphanumeric();
                if !prev_alnum {
                    if let Some(end) = find_seq(i + 1, &['_']) {
                        if end > i + 1 && !(end + 1 < n && chars[end + 1].is_alphanumeric()) {
                            push_plain!();
                            let inner: String = chars[i + 1..end].iter().collect();
                            out.push(Span::Italic(inner));
                            i = end + 1;
                            continue;
                        }
                    }
                }
            }
            plain.push('_');
            i += 1;
            continue;
        }
        if c == '~' && i + 1 < n && chars[i + 1] == '~' {
            if let Some(end) = find_seq(i + 2, &['~', '~']) {
                if end > i + 2 {
                    push_plain!();
                    let inner: String = chars[i + 2..end].iter().collect();
                    out.push(Span::Strike(inner));
                    i = end + 2;
                    continue;
                }
            }
        }
        if c == '`' {
            if let Some(end) = find_seq(i + 1, &['`']) {
                let inner: String = chars[i + 1..end].iter().collect();
                push_plain!();
                out.push(Span::Code(inner));
                i = end + 1;
                continue;
            }
            plain.push('`');
            i += 1;
            continue;
        }
        if c == '[' {
            // 找匹配的 ]（不嵌套超过一层）
            if let Some(close_b) = find_seq(i + 1, &[']']) {
                if close_b + 1 < n && chars[close_b + 1] == '(' {
                    // 解析 url，括号配对计数
                    let mut depth = 1usize;
                    let mut j = close_b + 2;
                    while j < n && depth > 0 {
                        if chars[j] == '(' {
                            depth += 1;
                        } else if chars[j] == ')' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        j += 1;
                    }
                    if depth == 0 && j <= n {
                        let label: String = chars[i + 1..close_b].iter().collect();
                        let mut url: String = chars[close_b + 2..j].iter().collect();
                        if url.starts_with('<') && url.ends_with('>') && url.len() >= 2 {
                            url = url[1..url.len() - 1].to_string();
                        }
                        push_plain!();
                        out.push(Span::Link(label, url));
                        i = j + 1;
                        continue;
                    }
                }
            }
            plain.push('[');
            i += 1;
            continue;
        }
        plain.push(c);
        i += 1;
    }
    push_plain!();
    out
}

fn inline_plain_bold(s: &str) -> String {
    // 粗体内简单去行内代码标记，保持可读
    s.replace('`', "")
}
