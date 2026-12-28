pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

pub fn local_parts(ms: i64) -> Option<crate::winapi_glue::SYSTEMTIME> {
    use crate::winapi_glue as w;
    if ms <= 0 {
        return None;
    }
    let total_secs = (ms / 1000) as u64;
    let ft = ((total_secs * 10_000_000) + 116_444_736_000_000_000u64) as u64;
    let mut st_utc: w::SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut filetime: u64 = ft;
    let ft_ptr = &mut filetime as *mut u64 as *mut u32;
    let ok = unsafe {
        w::FileTimeToSystemTime(ft_ptr, &mut st_utc)
    };
    if ok == 0 {
        return None;
    }
    let mut st_local: w::SYSTEMTIME = unsafe { std::mem::zeroed() };
    let ok2 = unsafe {
        w::SystemTimeToTzSpecificLocalTime(std::ptr::null_mut(), &st_utc, &mut st_local)
    };
    if ok2 == 0 { Some(st_utc) } else { Some(st_local) }
}

pub fn format_when(ms: i64) -> String {
    let Some(st) = local_parts(ms) else {
        return "未知".into();
    };
    format!("{:02}-{:02} {:02}:{:02}", st.wMonth, st.wDay, st.wHour, st.wMinute)
}

pub fn format_clock(ms: i64) -> String {
    let Some(st) = local_parts(ms) else {
        return "--:--".into();
    };
    format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
}

/// 把 CRLF / CR 统一规范化为 LF（应用内部与磁盘正文统一使用 LF）
pub fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// 转为 Win32 多行 EDIT 所需的 CRLF
pub fn to_crlf(s: &str) -> String {
    let lf = normalize_newlines(s);
    if lf.contains('\n') {
        lf.replace('\n', "\r\n")
    } else {
        lf
    }
}

fn is_valid_kind(kind: &str) -> &'static str {
    if kind == "txt" {
        "txt"
    } else {
        "md"
    }
}

/// 生成磁盘文件名（仅在创建时调用一次，之后标题变化不改文件名）。
/// 文件名内的标题只用于在资源管理器里好辨认，含 Windows 非法字符与首尾空白清理。
pub fn make_filename(title: &str, kind: &str, now: i64) -> String {
    let ext = is_valid_kind(kind);
    let mut t: String = title
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                ' '
            } else if c == ' ' || c == '\u{3000}' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    // 连续空格合并，去掉 # 避免文件名视觉噪音
    t = t.replace('#', " ");
    while t.contains("  ") {
        t = t.replace("  ", " ");
    }
    let t = t.trim().trim_end_matches('.').trim();
    let base = if t.is_empty() { "note" } else { t };
    let base: String = base.chars().take(40).collect();
    let base = base.trim_end_matches([' ', '.']);
    format!("{now}_{base}.{ext}")
}

fn is_tag_token_char_boundary(token: &str) -> bool {
    let Some(rest) = token.strip_prefix('#') else {
        return false;
    };
    if rest.is_empty() || rest.starts_with('#') {
        return false;
    }
    true
}

fn clean_tag(raw: &str) -> Option<String> {
    // 去掉尾部中英文标点（常见误粘连）
    let trimmed = raw.trim_end_matches(|c: char| {
        matches!(
            c,
            ',' | '.' | ';' | ':' | '!' | '?' | '，' | '。' | '、' | '；' | '：' | '！' | '？'
                | '）' | ')' | ']' | '】' | '”' | '’' | '\''
        )
    });
    if trimmed.is_empty() || trimmed.starts_with('#') {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// 一行是否属于缩进代码块（4 空格或 Tab 起头）
fn is_indented_code_line(line: &str) -> bool {
    line.starts_with("    ") || line.starts_with('\t')
}

/// 把行内代码片段（成对反引号）替换为等长空格，保证字节下标不变，便于后续按位置扫描标签
fn mask_inline_code(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out: Vec<char> = line.chars().collect();
    let mut ticks: Vec<usize> = Vec::new();
    for (ci, ch) in line.chars().enumerate() {
        if ch == '`' {
            ticks.push(ci);
        }
    }
    if ticks.len() < 2 {
        return line.to_string();
    }
    let _ = bytes;
    let mut i = 0usize;
    while i + 1 < ticks.len() {
        let (a, b) = (ticks[i], ticks[i + 1]);
        for slot in out.iter_mut().take(b).skip(a + 1) {
            if *slot != ' ' {
                *slot = ' ';
            }
        }
        i += 2;
    }
    out.into_iter().collect()
}

/// 从正文中解析 #标签（支持行内任意位置、中文标点分隔；# 后带空格的是 Markdown 标题，不算标签）。
/// 跳过围栏代码块、4 空格缩进代码块与行内代码，最多返回 64 个标签。
pub fn parse_tags_from_body(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw_line in text.lines() {
        let line = raw_line.trim_start();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || is_indented_code_line(raw_line) {
            continue;
        }
        let masked_line = mask_inline_code(raw_line);
        scan_tags_in_line(&masked_line, &mut out);
        if out.len() >= 64 {
            return out;
        }
    }
    let _ = is_tag_token_char_boundary;
    out
}

fn scan_tags_in_line(raw_line: &str, out: &mut Vec<String>) {
    let chars: Vec<(usize, char)> = raw_line.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let (byte_pos, ch) = chars[i];
        let prev_ok = if i == 0 {
            true
        } else {
            let p = chars[i - 1].1;
            p.is_whitespace()
                || matches!(
                    p,
                    '(' | '（' | '[' | '【' | '，' | '。' | '、' | ',' | '.' | '；' | ';' | '：' | ':' | '>' | '|'
                )
        };
        if ch == '#' && prev_ok {
            let after_pos = byte_pos + ch.len_utf8();
            let rest_str = &raw_line[after_pos..];
            let end_rel = rest_str
                .find(|c: char| {
                    c.is_whitespace()
                        || matches!(
                            c,
                            ',' | '，' | '.' | '。' | '、' | ';' | '；' | '!' | '！' | '?' | '？'
                                | ')' | '）' | ']' | '】' | '|' | ':'
                        )
                })
                .unwrap_or(rest_str.len());
            let candidate = &rest_str[..end_rel];
            if !candidate.is_empty() && !candidate.starts_with('#') {
                // Markdown 标题（如 "# 标题"）在 # 后紧跟空格，已被 end_rel=0 排除
                if let Some(t) = clean_tag(candidate) {
                    if !out.contains(&t) {
                        out.push(t);
                        if out.len() >= 64 {
                            return;
                        }
                    }
                }
            }
        }
        i += 1;
    }
}

/// 兼容首行标签解析的入口
pub fn parse_tags(line: &str) -> Vec<String> {
    parse_tags_from_body(line)
}

/// 在一行内定位 `#tag` token 的字符区间（返回 (hash 字符下标, 结束字符下标 exclusive)）
fn find_tag_token(line: &str, tag: &str) -> Option<(usize, usize)> {
    let masked = mask_inline_code(line);
    let chars: Vec<(usize, char)> = masked.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let (byte_pos, ch) = chars[i];
        let prev_ok = if i == 0 {
            true
        } else {
            let p = chars[i - 1].1;
            p.is_whitespace()
                || matches!(
                    p,
                    '(' | '（' | '[' | '【' | '，' | '。' | '、' | ',' | '.' | '；' | ';' | '：' | ':' | '>' | '|'
                )
        };
        if ch == '#' && prev_ok {
            let after_pos = byte_pos + ch.len_utf8();
            let rest_str = &masked[after_pos..];
            let end_rel = rest_str
                .find(|c: char| {
                    c.is_whitespace()
                        || matches!(
                            c,
                            ',' | '，' | '.' | '。' | '、' | ';' | '；' | '!' | '！' | '?' | '？'
                                | ')' | '）' | ']' | '】' | '|' | ':'
                        )
                })
                .unwrap_or(rest_str.len());
            let candidate = &rest_str[..end_rel];
            if let Some(t) = clean_tag(candidate) {
                if t == tag {
                    let hash_char = i;
                    let end_char = i + 1 + rest_str[..end_rel].chars().count();
                    return Some((hash_char, end_char));
                }
            }
        }
        i += 1;
    }
    None
}

/// 精确移除正文中的 `#tag` token：只删 token 本身与紧邻的一段空白，绝不重排其它字符
/// （行首缩进、行内连续空格、列表对齐全部原样保留）。返回 (新正文, 是否有改动)。
pub fn remove_tags_tokens(body: &str, tags: &[String]) -> (String, bool) {
    if tags.is_empty() {
        return (body.to_string(), false);
    }
    let had_trailing_nl = body.ends_with('\n');
    let mut changed = false;
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw_line in body.split('\n') {
        let trimmed_start = raw_line.trim_start();
        if trimmed_start.starts_with("```") {
            in_code = !in_code;
            out_lines.push(raw_line.to_string());
            continue;
        }
        if in_code || is_indented_code_line(raw_line) {
            out_lines.push(raw_line.to_string());
            continue;
        }
        let mut line_chars: Vec<char> = raw_line.chars().collect();
        let mut line_changed = false;
        // 同一行可能多次出现，逐个类别删除
        for tag in tags {
            loop {
                let cur: String = line_chars.iter().collect();
                let Some((hs, he)) = find_tag_token(&cur, tag) else { break };
                // 依次删除 he-1 ..= hs；若 token 前是空白且后面还有内容，顺手吃掉一个前置空格
                let mut start = hs;
                let mut end = he;
                if end < line_chars.len() && line_chars[end] == ' ' {
                    end += 1;
                } else if start > 0 && line_chars[start - 1] == ' ' {
                    start -= 1;
                }
                line_chars.drain(start..end);
                line_changed = true;
                changed = true;
            }
        }
        if line_changed {
            let new_line: String = line_chars.into_iter().collect();
            // 该行只剩空白且原本就是纯标签行时，整行删掉，避免留下空行
            if new_line.trim().is_empty() {
                continue;
            }
            out_lines.push(new_line);
        } else {
            out_lines.push(raw_line.to_string());
        }
    }
    let mut joined = out_lines.join("\n");
    if had_trailing_nl && !joined.ends_with('\n') {
        joined.push('\n');
    }
    (joined, changed)
}

/// 去掉标签 token 后的纯标题文字
fn strip_tag_tokens(s: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for piece in s.split_whitespace() {
        if piece.starts_with('#') && !piece.starts_with("##") {
            let rest = &piece[1..];
            if !rest.is_empty() {
                // 像 #标签，或 #工作， 这种纯标签片段剔除
                let clean = clean_tag(rest).unwrap_or_default();
                if !clean.is_empty() && rest == format!("{clean}{}", &rest[clean.len()..]) {
                    if rest.len() - clean.len() <= 3 {
                        continue;
                    }
                }
            }
        }
        kept.push(piece);
    }
    kept.join(" ")
}

/// 标题 = 第一个非空且非纯标签行的文字，去掉前导 # 与行尾标签
pub fn derive_title(text: &str) -> String {
    let mut in_code = false;
    for raw in text.lines() {
        if raw.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let l = raw.trim();
        if l.is_empty() {
            continue;
        }
        let l_no_hash = l.trim_start_matches('#').trim_start();
        if l_no_hash.is_empty() {
            continue;
        }
        let cleaned = strip_tag_tokens(l_no_hash);
        let t = cleaned.trim();
        if t.is_empty() {
            continue;
        }
        let s: String = t.chars().take(60).collect();
        if !s.is_empty() {
            return s;
        }
    }
    "未命名便签".to_string()
}

/// UTF-8 → null 结尾 UTF-16
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// null 结尾 UTF-16 → String（容忍中间截断）
#[allow(dead_code)]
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

/// 摘要：只在首行确实是标题行（`#` 开头）或与卡片标题相同时跳过它，其余情况取首行正文。
pub fn snippet(body: &str, cap: usize) -> String {
    let mut in_code = false;
    let title = derive_title(body);
    let mut skipped_title = false;
    for line in body.lines() {
        let l = line.trim();
        if l.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if l.is_empty() || in_code || is_indented_code_line(line) {
            continue;
        }
        if l.chars().all(|c| c == '-' || c == '=') && l.len() >= 3 {
            continue;
        }
        if l.split_whitespace().all(|p| p.starts_with('#') && p.len() > 1) {
            continue;
        }
        if !skipped_title {
            skipped_title = true;
            let is_heading = l.starts_with('#');
            let plain = strip_tag_tokens(l.trim_start_matches('#').trim_start());
            if is_heading || plain.trim() == title {
                continue;
            }
        }
        let l_clean_head = l.trim_start_matches('#').trim_start();
        let cleaned = strip_tag_tokens(l_clean_head);
        let cleaned = cleaned
            .replace("- [x] ", "")
            .replace("- [X] ", "")
            .replace("- [ ] ", "")
            .replace("[x] ", "")
            .replace("[ ] ", "")
            .replace("**", "")
            .replace('*', "")
            .replace('`', "")
            .replace("](", " (");
        let cleaned = cleaned.trim_start_matches(|c: char| {
            c == '-' || c == '+' || c == '>' || c == '[' || c == ']' || c.is_ascii_digit() || c == '.' || c.is_whitespace()
        });

        let cleaned = cleaned.trim();
        if cleaned.is_empty() {
            continue;
        }
        let mut chars = cleaned.chars();
        let mut s = String::new();
        for _ in 0..cap {
            match chars.next() {
                Some(c) => s.push(c),
                None => break,
            }
        }
        if chars.next().is_some() {
            s.push('…');
        }
        return s;
    }
    "（打开查看详情）".into()
}

pub fn open_in_browser(url: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    if url.chars().any(|c| c == '"' || c.is_control()) {
        return;
    }
    let wu = w(url);
    let op = w("open");
    unsafe {
        crate::winapi_glue::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            wu.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            5,
        );
    }
}
