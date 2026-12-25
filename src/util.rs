pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

fn local_parts(ms: i64) -> Option<crate::winapi_glue::SYSTEMTIME> {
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

/// 从正文中解析 #标签（支持行内任意位置、中文标点分隔；# 后带空格的是 Markdown 标题，不算标签）。
/// 跳过围栏代码块，最多返回 64 个标签。
pub fn parse_tags_from_body(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw_line in text.lines() {
        let line = raw_line.trim_start();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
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
                                return out;
                            }
                        }
                    }
                }
            }
            i += 1;
        }
    }
    let _ = is_tag_token_char_boundary;
    out
}

/// 兼容首行标签解析的入口
pub fn parse_tags(line: &str) -> Vec<String> {
    parse_tags_from_body(line)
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
    for raw in text.lines() {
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

/// 摘要：跳过纯标签行与第一个非空标题行（避免和卡片标题重复），取后续正文首行纯文本。
pub fn snippet(body: &str, cap: usize) -> String {
    let mut in_code = false;
    let mut skipped_title = false;
    for line in body.lines() {
        let l = line.trim();
        if l.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if l.is_empty() || in_code {
            continue;
        }
        if l.chars().all(|c| c == '-' || c == '=') && l.len() >= 3 {
            continue;
        }
        if l.split_whitespace().all(|p| p.starts_with('#') && p.len() > 1) {
            continue;
        }
        // 首行标题（如 "# 标题"）与卡片标题重复时跳过它；除非剥掉标签后为空
        if !skipped_title {
            skipped_title = true;
            let l_head = l.trim_start_matches('#').trim_start();
            if !strip_tag_tokens(l_head).is_empty() {
                // 对 txt 首行即标题的情况同样跳过，摘要取第二行起正文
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
