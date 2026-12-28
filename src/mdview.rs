// Markdown 解析为渲染块与行内 Span（纯 UTF-8 安全解析）

#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    /// ***粗斜体***
    BoldItalic(String),
    Strike(String),
    Code(String),
    Link(String, String), // 显示文字, URL
    /// [[目标笔记]]：笔记内链，点击在应用内跳转到同名便签
    WikiLink(String),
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
    /// GFM 表格：rows[0] 是表头行，其余是数据行；每个单元格为纯文本
    Table(Vec<Vec<String>>),
}

pub fn parse(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut code_lang = String::new();
    let mut in_code = false;

    let mut quote_buf: Vec<Vec<Span>> = Vec::new();
    let mut para_lines: Vec<String> = Vec::new();
    let mut indent_code: Vec<String> = Vec::new();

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
    fn flush_indent_code(out: &mut Vec<Block>, lines: &mut Vec<String>) {
        if !lines.is_empty() {
            out.push(Block::Code(std::mem::take(lines), String::new()));
        }
    }
    fn is_indented(line: &str) -> bool {
        line.starts_with("    ") || line.starts_with('\t')
    }
    /// 去掉缩进代码块的前 4 空格 / 1 个 Tab
    fn strip_indent(line: &str) -> String {
        if let Some(rest) = line.strip_prefix('\t') {
            rest.to_string()
        } else if let Some(rest) = line.strip_prefix("    ") {
            rest.to_string()
        } else {
            line.to_string()
        }
    }

    let all_lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < all_lines.len() {
        let raw = all_lines[i];
        i += 1;
        let line = raw.trim_end_matches('\r');

        if line.trim_start().starts_with("```") {
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            flush_indent_code(&mut out, &mut indent_code);
            if in_code {
                out.push(Block::Code(std::mem::take(&mut code_lines), std::mem::take(&mut code_lang)));
                in_code = false;
            } else {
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

        // 4 空格 / Tab 缩进代码块（内部不再解析任何 Markdown 语法）
        if is_indented(line) {
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            indent_code.push(strip_indent(line));
            continue;
        }
        flush_indent_code(&mut out, &mut indent_code);

        let t = line.trim();

        if t.is_empty() {
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            continue;
        }

        // Setext 标题：上一行普通文本 + 本行全 = 或全 -（必须早于 is_rule 判定）
        if !para_lines.is_empty() && is_setext_underline(t) {
            let level: u8 = if t.starts_with('=') { 1 } else { 2 };
            let joined = para_lines.join(" ");
            para_lines.clear();
            flush_quote(&mut out, &mut quote_buf);
            out.push(Block::Heading(level, inline(joined.trim())));
            continue;
        }

        if is_rule(t) {
            flush_para(&mut out, &mut para_lines);
            flush_quote(&mut out, &mut quote_buf);
            out.push(Block::Rule);
            continue;
        }

        // GFM 表格：当前行是表头（含 |），下一行是分隔行（|---|:--:|）→ 收集到连续的非空行
        if t.contains('|') && i < all_lines.len() {
            let sep = all_lines[i].trim_end_matches('\r').trim();
            if is_table_separator(sep) {
                if let Some(rows) = parse_table(&all_lines, i - 1, &mut i) {
                    flush_para(&mut out, &mut para_lines);
                    flush_quote(&mut out, &mut quote_buf);
                    out.push(Block::Table(rows));
                    continue;
                }
            }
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
    flush_indent_code(&mut out, &mut indent_code);
    flush_para(&mut out, &mut para_lines);
    flush_quote(&mut out, &mut quote_buf);

    out
}

/// GFM 表格分隔行：形如 `| --- | :---: | ---: |`，或 `--- | ---`。
/// 每个单元格必须是「可选冒号 + 至少一个短横 + 可选冒号」，至少一列。
fn is_table_separator(t: &str) -> bool {
    if !t.contains('|') && !t.contains('-') {
        return false;
    }
    if !t.contains('|') {
        return false;
    }
    let cells = split_table_row(t);
    if cells.is_empty() {
        return false;
    }
    cells.iter().all(|c| {
        let c = c.trim();
        if c.is_empty() {
            return false;
        }
        let c = c.strip_prefix(':').unwrap_or(c);
        let c = c.strip_suffix(':').unwrap_or(c);
        !c.is_empty() && c.chars().all(|ch| ch == '-')
    })
}

/// 按未转义的 `|` 切分一行表格，去掉首尾可选竖线，单元格 trim。
fn split_table_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for ch in t.chars() {
        if esc {
            cur.push(ch);
            esc = false;
            continue;
        }
        match ch {
            '\\' => {
                esc = true;
                cur.push(ch);
            }
            '|' => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    out.push(cur.trim().to_string());
    out
}

/// 解析一张 GFM 表格。
/// `header_idx` 指向表头行；`i` 指向分隔行（调用方已确认 all_lines[*i] 是分隔行）。
/// 成功后把 `i` 推进到表格之后，返回 Some(rows)；rows[0] 是表头。
fn parse_table(all_lines: &[&str], header_idx: usize, i: &mut usize) -> Option<Vec<Vec<String>>> {
    let _ = header_idx;
    let header = split_table_row(all_lines[*i - 1].trim_end_matches('\r'));
    if header.is_empty() {
        return None;
    }
    let ncols = header.len();
    // 消费分隔行
    *i += 1;
    let mut rows: Vec<Vec<String>> = vec![header];
    while *i < all_lines.len() {
        let raw = all_lines[*i].trim_end_matches('\r');
        let t = raw.trim();
        if t.is_empty() || !t.contains('|') {
            break;
        }
        let mut cells = split_table_row(t);
        // 行短了补空，长了截断（GFM 规范：多余单元格忽略，缺少的补空）
        cells.resize(ncols, String::new());
        rows.push(cells);
        *i += 1;
    }
    Some(rows)
}

/// Setext 下划线：整行只有 `=` 或只有 `-`（至少一个字符，允许行尾空白）
fn is_setext_underline(t: &str) -> bool {
    if t.is_empty() {
        return false;
    }
    let all_eq = t.chars().all(|c| c == '=');
    if all_eq {
        return true;
    }
    // 只含 '-' 且长度 >= 2 才当 Setext 下划线；单 '-' 更像分隔/列表残留
    t.len() >= 2 && t.chars().all(|c| c == '-')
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
        // 去掉尾部闭合 # 序列：按 CommonMark，只有「# 前紧邻空格」的尾部 # 才是闭合标记。
        // 因此 "# C#" 的正文是 "C#"，"## 标题 ##" 的正文是 "标题"。
        let trimmed = body.trim_end();
        let body = strip_closing_hashes(trimmed);
        Some((n as u8, body))
    } else {
        None
    }
}

/// 仅当尾部 `#` 串之前是空白时才剥掉它；否则原样返回（保住 C#、F# 这类正文）
fn strip_closing_hashes(s: &str) -> &str {
    let trimmed = s.trim_end();
    let without_hash = trimmed.trim_end_matches('#');
    if without_hash.len() == trimmed.len() {
        // 尾部没有 #
        return trimmed;
    }
    if without_hash.is_empty() {
        // 整行都是 #（例如 "###"）：不当作标题正文处理
        return trimmed;
    }
    let last = without_hash.chars().last();
    if last.map(|c| c.is_whitespace()).unwrap_or(false) {
        without_hash.trim_end()
    } else {
        trimmed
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
            if i + 2 < n && chars[i + 1] == '*' && chars[i + 2] == '*' {
                // ***粗斜体***
                if let Some(end) = find_seq(i + 3, &['*', '*', '*']) {
                    if end > i + 3 {
                        push_plain!();
                        let inner: String = chars[i + 3..end].iter().collect();
                        out.push(Span::BoldItalic(inner));
                        i = end + 3;
                        continue;
                    }
                }
            }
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
            // [[笔记标题]] 双链：整体作为一个 WikiLink span，供预览点击跳转
            if i + 1 < n && chars[i + 1] == '[' {
                let mut j = i + 2;
                let mut found = None;
                while j + 1 < n {
                    if chars[j] == ']' && chars[j + 1] == ']' {
                        found = Some(j);
                        break;
                    }
                    if chars[j] == '[' || chars[j] == '\n' {
                        break;
                    }
                    j += 1;
                }
                if let Some(close) = found {
                    let inner: String = chars[i + 2..close].iter().collect();
                    let target = inner.trim().to_string();
                    if !target.is_empty() {
                        push_plain!();
                        out.push(Span::WikiLink(target));
                        i = close + 2;
                        continue;
                    }
                }
            }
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
