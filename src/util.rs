pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// 生成便签文件名：把标题限制在安全字符集，前置时间戳防重名
pub fn make_filename(title: &str, kind: &str, now: i64) -> String {
    let t: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') || (c as u32) > 0x2E80 {
                c
            } else {
                ' '
            }
        })
        .collect();
    let t = t.trim_matches(' ');
    let base = if t.is_empty() { "note" } else { t };
    format!("{now}_{base}.{kind}")
}

pub fn parse_tags(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for piece in line.split_whitespace() {
        if let Some(rest) = piece.strip_prefix('#') {
            if !rest.is_empty() && !rest.starts_with('#') {
                out.push(rest.to_string());
            }
        }
    }
    out
}

/// 标题 = 第一行非空、去前导 #
pub fn derive_title(text: &str) -> String {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let t = first.trim().trim_start_matches('#').trim();
    if t.is_empty() {
        return "未命名便签".to_string();
    }
    let mut chars = t.chars();
    let mut s = String::new();
    for _ in 0..60 {
        match chars.next() {
            Some(c) => s.push(c),
            None => break,
        }
    }
    s
}

pub fn format_when(ms: i64) -> String {
    if ms <= 0 {
        return "未知".into();
    }
    let secs = ms / 1000;
    let days = secs / 86400;
    let hms = |s: i64| format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60);
    if days > 0 {
        format!("{days} 天前 {}", hms(secs % 86400))
    } else {
        hms(secs)
    }
}

/// UTF-8 → null 结尾 UTF-16
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// null 结尾 UTF-16 → String（容忍中间截断）
pub fn from_w(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0isize;
    unsafe {
        while *ptr.offset(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len as usize))
    }
}

/// 摘要：取正文首个非标签行，去 markdown 符号
pub fn snippet(body: &str, cap: usize) -> String {
    for line in body.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if l.starts_with('#') && !l.starts_with("##") {
            continue;
        }
        let cleaned = l.replace(['*', '`', '>', '#'], "");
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
    "（空）".into()
}

pub fn open_in_browser(url: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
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