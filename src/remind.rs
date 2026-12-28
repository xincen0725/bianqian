// 便签提醒：正文里的 `@提醒 时间 [说明]` 行是唯一计划来源，到点由主窗口定时器触发。
// 一次性提醒（指定时刻 / 下一个钟点 / 相对时长）触发后由引擎从正文移除；每日提醒保留正文，只推进去重水位。
use crate::winapi_glue as w;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const TOKEN: &str = "@提醒";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    At(i64),
    After(i64),
    Clock { hour: u32, min: u32 },
    Daily { hour: u32, min: u32 },
}

impl When {
    pub fn is_repeating(&self) -> bool {
        matches!(self, When::Daily { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub when: When,
    pub text: String,
}

impl Meta {
    pub fn key(&self) -> String {
        match self.when {
            When::At(ms) => format!("at:{ms}"),
            When::After(ms) => format!("after:{ms}"),
            When::Clock { hour, min } => format!("clock:{hour:02}:{min:02}"),
            When::Daily { hour, min } => format!("daily:{hour:02}:{min:02}"),
        }
    }

    /// 写进正文的 `@提醒` 行；必须能被 `parse_line` 原样解析回来（相对时间保留 `+30s` 写法）。
    pub fn line_text(&self) -> String {
        let body = format!("{TOKEN} {}", self.input_text());
        if self.text.is_empty() {
            body
        } else {
            format!("{body} {}", self.text)
        }
    }

    /// 卡片角标/文档栏里的简短摘要（中文可读）
    pub fn display(&self) -> String {
        match self.when {
            When::At(ms) => format_short(ms),
            When::After(ms) => format_after(ms),
            When::Clock { hour, min } => format!("下次 {hour:02}:{min:02}"),
            When::Daily { hour, min } => format!("每天 {hour:02}:{min:02}"),
        }
    }

    /// 对话框中回填用的写法，必须能被 `parse_user_input` 原样解析回来。
    pub fn input_text(&self) -> String {
        match self.when {
            When::At(ms) => format_abs(ms),
            When::After(ms) => format!("+{}s", (ms / 1000).max(1)),
            When::Clock { hour, min } => format!("{hour:02}:{min:02}"),
            When::Daily { hour, min } => format!("每天 {hour:02}:{min:02}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Due {
    pub file: String,
    pub title: String,
    pub occ_ms: i64,
    pub text: String,
}

/// Howard Hinnant 的 civil-from-days / days-from-civil 算法（与本地时区无关的日历日序号）
fn civil_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    (y, m, d)
}

fn local_to_utc_ms(y: i64, mo: i64, d: i64, h: i64, mi: i64, se: i64) -> Option<i64> {
    if !(1601..=30827).contains(&y) {
        return None;
    }
    let st = w::SYSTEMTIME {
        wYear: y as u16,
        wMonth: mo as u16,
        wDayOfWeek: 0,
        wDay: d as u16,
        wHour: h as u16,
        wMinute: mi as u16,
        wSecond: se as u16,
        wMilliseconds: 0,
    };
    unsafe {
        let mut utc: w::SYSTEMTIME = std::mem::zeroed();
        if w::TzSpecificLocalTimeToSystemTime(std::ptr::null_mut(), &st, &mut utc) == 0 {
            return None;
        }
        let mut ft = w::FILETIME::default();
        if w::SystemTimeToFileTime(&utc, &mut ft) == 0 {
            return None;
        }
        let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        const EPOCH: u64 = 116_444_736_000_000_000;
        if ticks < EPOCH {
            return None;
        }
        Some(((ticks - EPOCH) / 10_000) as i64)
    }
}

pub fn format_abs(ms: i64) -> String {
    let Some(p) = crate::util::local_parts(ms) else {
        return String::new();
    };
    if p.wSecond != 0 {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            p.wYear, p.wMonth, p.wDay, p.wHour, p.wMinute, p.wSecond
        )
    } else {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            p.wYear, p.wMonth, p.wDay, p.wHour, p.wMinute
        )
    }
}

pub fn format_short(ms: i64) -> String {
    let Some(p) = crate::util::local_parts(ms) else {
        return "未知时间".into();
    };
    if p.wSecond != 0 {
        format!("{:02}-{:02} {:02}:{:02}:{:02}", p.wMonth, p.wDay, p.wHour, p.wMinute, p.wSecond)
    } else {
        format!("{:02}-{:02} {:02}:{:02}", p.wMonth, p.wDay, p.wHour, p.wMinute)
    }
}

fn format_after(ms: i64) -> String {
    if ms % 86_400_000 == 0 {
        format!("{} 天后", ms / 86_400_000)
    } else if ms % 3_600_000 == 0 {
        format!("{} 小时后", ms / 3_600_000)
    } else if ms % 60_000 == 0 {
        format!("{} 分钟后", ms / 60_000)
    } else {
        format!("{} 秒后", (ms / 1000).max(1))
    }
}

pub fn next_daily_after(base_ms: i64, hour: u32, min: u32) -> Option<i64> {
    let p = crate::util::local_parts(base_ms)?;
    let days = civil_days(p.wYear as i64, p.wMonth as i64, p.wDay as i64);
    for k in 0..=3 {
        let (yy, mm, dd) = civil_from_days(days + k);
        if let Some(ms) = local_to_utc_ms(yy, mm, dd, hour as i64, min as i64, 0) {
            if ms > base_ms {
                return Some(ms);
            }
        }
    }
    None
}

pub fn latest_daily_at_or_before(now_ms: i64, hour: u32, min: u32) -> Option<i64> {
    let p = crate::util::local_parts(now_ms)?;
    let days = civil_days(p.wYear as i64, p.wMonth as i64, p.wDay as i64);
    for k in 0..=3 {
        let (yy, mm, dd) = civil_from_days(days - k);
        if let Some(ms) = local_to_utc_ms(yy, mm, dd, hour as i64, min as i64, 0) {
            if ms <= now_ms {
                return Some(ms);
            }
        }
    }
    None
}

fn parse_clock(s: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    if parts.iter().any(|p| p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let h: u32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let sec: u32 = if parts.len() == 3 { parts[2].parse().ok()? } else { 0 };
    if h < 24 && m < 60 && sec < 60 {
        Some((h, m, sec))
    } else {
        None
    }
}

fn parse_duration(s: &str) -> Option<i64> {
    let body = s.strip_prefix('+')?;
    let split = body.find(|c: char| !c.is_ascii_digit())?;
    let (num, unit) = body.split_at(split);
    if num.is_empty() || num.len() > 9 {
        return None;
    }
    let n: i64 = num.parse().ok()?;
    if n <= 0 {
        return None;
    }
    let per = match unit {
        "s" | "秒" => 1000,
        "m" | "分钟" => 60_000,
        "h" | "小时" => 3_600_000,
        "d" | "天" => 86_400_000,
        _ => return None,
    };
    n.checked_mul(per)
}

fn parse_date(s: &str) -> Option<(i64, i64, i64)> {
    let sep = if s.contains('-') {
        '-'
    } else if s.contains('/') {
        '/'
    } else {
        return None;
    };
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() != 3 {
        return None;
    }
    if parts.iter().any(|p| p.is_empty() || p.len() > 4 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    if parts[0].len() != 4 {
        return None;
    }
    let y: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let d: i64 = parts[2].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

fn parse_when_text(rest: &str) -> Option<Meta> {
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let first = parts[0];
    let tail = |k: usize| -> String {
        if k < parts.len() {
            parts[k..].join(" ")
        } else {
            String::new()
        }
    };
    if let Some(r) = first.strip_prefix("每天").or_else(|| first.strip_prefix("每日")) {
        if r.is_empty() {
            let (h, m, sec) = parse_clock(parts.get(1)?)?;
            if sec != 0 {
                return None;
            }
            return Some(Meta { when: When::Daily { hour: h, min: m }, text: tail(2) });
        }
        if let Some(c) = r.strip_prefix("早上") {
            let (h, m, sec) = parse_clock(c)?;
            if sec != 0 || h >= 12 {
                return None;
            }
            return Some(Meta { when: When::Daily { hour: h, min: m }, text: tail(1) });
        }
        let (h, m, sec) = parse_clock(r)?;
        if sec != 0 {
            return None;
        }
        return Some(Meta { when: When::Daily { hour: h, min: m }, text: tail(1) });
    }
    if let Some(ms) = parse_duration(first) {
        return Some(Meta { when: When::After(ms), text: tail(1) });
    }
    if let Some((h, m, sec)) = parse_clock(first) {
        if sec != 0 {
            return None;
        }
        return Some(Meta { when: When::Clock { hour: h, min: m }, text: tail(1) });
    }
    if let Some((y, mo, d)) = parse_date(first) {
        let (h, mi, sec) = parse_clock(parts.get(1)?)?;
        let ms = local_to_utc_ms(y, mo, d, h as i64, mi as i64, sec as i64)?;
        let p = crate::util::local_parts(ms)?;
        // 夏令时切换的缺口时间会被系统挪到别的钟点，这里核对回程一致，避免和用户写的时间不符
        if p.wYear as i64 != y
            || p.wMonth as i64 != mo
            || p.wDay as i64 != d
            || p.wHour as u32 != h
            || p.wMinute as u32 != mi
            || p.wSecond as u32 != sec
        {
            return None;
        }
        return Some(Meta { when: When::At(ms), text: tail(2) });
    }
    None
}

pub fn parse_line(line: &str) -> Option<Meta> {
    let t = line.trim_start();
    let rest = t.strip_prefix(TOKEN)?;
    if rest.is_empty() || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    parse_when_text(rest)
}

/// 相对「今天」偏移 days 天的某个钟点（本地时间）。已过去或不存在（夏令时缺口）返回 None。
pub fn day_offset_clock(now_ms: i64, days: i64, hour: u32, min: u32) -> Option<i64> {
    let p = crate::util::local_parts(now_ms)?;
    let z = civil_days(p.wYear as i64, p.wMonth as i64, p.wDay as i64) + days;
    let (yy, mm, dd) = civil_from_days(z);
    local_to_utc_ms(yy, mm, dd, hour as i64, min as i64, 0)
}

fn parse_cn_duration(s: &str) -> Option<i64> {
    let body = s.strip_suffix('后')?.trim();
    if let Some(rest) = body.strip_prefix('半') {
        return match rest.trim() {
            "小时" => Some(1_800_000),
            "分钟" => Some(30_000),
            _ => None,
        };
    }
    let mut total: i64 = 0;
    let mut rest = body;
    let mut matched = false;
    while !rest.is_empty() {
        let split = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if split == 0 {
            return None;
        }
        let n: i64 = rest[..split].parse().ok()?;
        let after = &rest[split..];
        let (unit_ms, unit_len) = if after.starts_with("秒钟") || after.starts_with("秒") {
            (1000, if after.starts_with("秒钟") { 6 } else { 3 })
        } else if after.starts_with("分钟") {
            (60_000, 6)
        } else if after.starts_with('分') {
            (60_000, 3)
        } else if after.starts_with("小时") || after.starts_with("钟头") {
            (3_600_000, 6)
        } else if after.starts_with('天') {
            (86_400_000, 3)
        } else {
            return None;
        };
        total = total.checked_add(n.checked_mul(unit_ms)?)?;
        rest = &after[unit_len..];
        matched = true;
    }
    if matched && total > 0 {
        Some(total)
    } else {
        None
    }
}

/// 设置提醒对话框里回填的完整写法（含说明），可被 `parse_user_input` 原样解析回来。
pub fn input_prefill(meta: &Meta) -> String {
    let base = meta.input_text();
    if meta.text.is_empty() {
        base
    } else {
        format!("{base} {}", meta.text)
    }
}

fn split_head(s: &str) -> (&str, &str) {
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

/// 设置提醒对话框的输入解析：既接受正文里的 `@提醒` 写法，也接受口语化的「20分钟后」「明天 09:00」，时间后可跟说明。
pub fn parse_user_input(input: &str, now_ms: i64) -> Result<Meta, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("请输入提醒时间".into());
    }
    let s = match s.strip_prefix(TOKEN) {
        Some(r) => r.trim(),
        None => s,
    };
    if s.is_empty() {
        return Err("请输入提醒时间".into());
    }
    let (head, tail) = split_head(s);
    if let Some(ms) = parse_cn_duration(head) {
        let ms = ms.clamp(1000, 366 * 86_400_000);
        return Ok(Meta { when: When::After(ms), text: tail.chars().take(80).collect() });
    }
    for (word, days, strict_future) in [("今天", 0, true), ("今晚", 0, true), ("明天", 1, false), ("明晚", 1, false), ("后天", 2, false)] {
        if let Some(r) = s.strip_prefix(word) {
            let r = r.trim();
            let (t, rest) = split_head(r);
            let (h, m, sec) = parse_clock(t).ok_or_else(|| format!("「{word}」后面请跟 24 小时制钟点，如 {word} 09:30"))?;
            if sec != 0 {
                return Err("提醒时间只精确到分钟".into());
            }
            let ms = day_offset_clock(now_ms, days, h, m).ok_or_else(|| format!("{word} {h:02}:{m:02} 不是一个有效时间"))?;
            if strict_future && ms <= now_ms {
                return Err(format!("{word} {h:02}:{m:02} 已经过去了，请换一个未来的时间"));
            }
            return Ok(Meta { when: When::At(ms), text: rest.chars().take(80).collect() });
        }
    }
    if let Some(m) = parse_when_text(s) {
        return Ok(m);
    }
    Err(format!(
        "无法识别的时间写法：{s}\n\n可用示例：\n  20分钟后 / 半小时后 / +2h / +45s\n  今天 18:30 / 明天 09:00 / 后天 10:00\n  09:30（下一次到这个钟点，只响一次）\n  每天 09:00（每天重复）\n  2026-12-29 14:30（指定日期时刻）\n时间后面可以跟说明文字，例如：明天 09:00 交周报"
    ))
}

pub fn parse_metas(body: &str) -> Vec<Meta> {
    body.lines().filter_map(parse_line).collect()
}

pub fn primary(body: &str) -> Option<Meta> {
    body.lines().find_map(parse_line)
}

pub fn primary_display(body: &str) -> Option<String> {
    primary(body).map(|m| m.display())
}

fn split_trailing(body: &str) -> (Vec<String>, usize) {
    let trimmed = body.trim_end_matches('\n');
    let trailing = body.len() - trimmed.len();
    let lines: Vec<String> = if trimmed.is_empty() {
        Vec::new()
    } else {
        trimmed.split('\n').map(|s| s.to_string()).collect()
    };
    (lines, trailing)
}

fn join_trailing(lines: &[String], trailing: usize) -> String {
    let mut out = lines.join("\n");
    if trailing > 0 && !lines.is_empty() {
        for _ in 0..trailing {
            out.push('\n');
        }
    }
    out
}

/// 设置/替换提醒：已有提醒行原位替换并合并为一条；没有则追加为新段落。
pub fn set_reminder(body: &str, meta: &Meta) -> String {
    let (mut lines, trailing) = split_trailing(body);
    let mut placed = false;
    let mut i = 0;
    while i < lines.len() {
        if parse_line(&lines[i]).is_some() {
            if !placed {
                lines[i] = meta.line_text();
                placed = true;
                i += 1;
            } else {
                lines.remove(i);
            }
        } else {
            i += 1;
        }
    }
    if !placed {
        if lines.is_empty() {
            lines.push(meta.line_text());
        } else {
            lines.push(String::new());
            lines.push(meta.line_text());
        }
    }
    join_trailing(&lines, trailing.max(1))
}

/// 追加一条新的提醒行（不替换已有提醒），用于「稍后提醒」。
pub fn append_line(body: &str, meta: &Meta) -> String {
    let (mut lines, trailing) = split_trailing(body);
    if !lines.is_empty() {
        lines.push(String::new());
    }
    lines.push(meta.line_text());
    join_trailing(&lines, trailing.max(1))
}

pub fn clear_reminder(body: &str) -> Option<String> {
    if primary(body).is_none() {
        return None;
    }
    let had_trail = body.ends_with('\n');
    let trimmed = body.trim_end_matches('\n');
    let mut kept: Vec<String> = if trimmed.is_empty() {
        Vec::new()
    } else {
        trimmed.split('\n').filter(|l| parse_line(l).is_none()).map(|s| s.to_string()).collect()
    };
    while kept.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        kept.pop();
    }
    let mut out = kept.join("\n");
    if !out.is_empty() && had_trail {
        out.push('\n');
    }
    Some(out)
}

/// 触发后从正文移除本次到点的提醒行；每日提醒保留，只推进去重水位。
pub fn remove_occurrence(body: &str, fired: &When) -> String {
    if fired.is_repeating() {
        return body.to_string();
    }
    let (lines, trailing) = split_trailing(body);
    let mut changed = false;
    let mut kept: Vec<String> = Vec::with_capacity(lines.len());
    for l in lines {
        if matches!(parse_line(&l), Some(m) if &m.when == fired) {
            changed = true;
            continue;
        }
        kept.push(l);
    }
    if !changed {
        return body.to_string();
    }
    while kept.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        kept.pop();
    }
    join_trailing(&kept, trailing)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    /// 首次登记时间（毫秒）：相对提醒的计时起点；钟点/每日提醒第一次的基准
    #[serde(default)]
    pub first_seen: i64,
    /// 每日提醒最近一次已触发的计划时间，用于同一天内去重
    #[serde(default)]
    pub last_fired: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReminderState {
    /// `file|提醒键` → 登记信息
    #[serde(default)]
    pub entries: BTreeMap<String, Entry>,
}

impl ReminderState {
    pub fn load() -> Self {
        std::fs::read(crate::io::reminders_state_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            if let Err(e) = crate::io::atomic_write_bytes(&crate::io::reminders_state_path(), &bytes) {
                crate::io::append_log(&crate::storage_models::LogLine {
                    at: crate::util::now_ms(),
                    kind: "err".into(),
                    msg: format!("reminders state save fail: {e}"),
                });
            }
        }
    }

    fn full_key(file: &str, meta: &Meta) -> String {
        format!("{file}|{}", meta.key())
    }

    pub fn anchor(&self, file: &str, meta: &Meta) -> Option<i64> {
        self.entries.get(&Self::full_key(file, meta)).map(|e| e.first_seen)
    }

    pub fn register(&mut self, file: &str, meta: &Meta, now: i64) -> i64 {
        let e = self
            .entries
            .entry(Self::full_key(file, meta))
            .or_insert(Entry { first_seen: now, last_fired: 0 });
        if e.first_seen <= 0 {
            e.first_seen = now;
        }
        e.first_seen
    }

    /// 保存后登记新出现的提醒并清理已不存在的提醒记录，返回是否有变化。
    pub fn sync_after_save(&mut self, file: &str, body: &str, now: i64) -> bool {
        let metas = parse_metas(body);
        let prefix = format!("{file}|");
        let mut keys: HashSet<String> = HashSet::new();
        let mut changed = false;
        for m in &metas {
            let k = Self::full_key(file, m);
            if !self.entries.contains_key(&k) {
                self.entries.insert(k.clone(), Entry { first_seen: now, last_fired: 0 });
                changed = true;
            }
            keys.insert(k);
        }
        let stale: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.starts_with(&prefix) && !keys.contains(*k))
            .cloned()
            .collect();
        for k in stale {
            self.entries.remove(&k);
            changed = true;
        }
        changed
    }

    pub fn prune_file(&mut self, file: &str) -> bool {
        let prefix = format!("{file}|");
        let stale: Vec<String> = self.entries.keys().filter(|k| k.starts_with(prefix.as_str())).cloned().collect();
        for k in &stale {
            self.entries.remove(k);
        }
        !stale.is_empty()
    }

    /// 该提醒此刻是否有一次已到点。只读：未登记的相对/钟点/每日提醒不算到期。
    /// 绝对时间提醒只要到点就到期；触发后引擎会从正文移除一次性提醒行或推进每日水位。
    pub fn due_occurrence(&self, file: &str, meta: &Meta, now: i64) -> Option<i64> {
        match meta.when {
            When::At(ms) => {
                if ms <= now {
                    Some(ms)
                } else {
                    None
                }
            }
            When::After(ms) => {
                let anchor = self.anchor(file, meta)?;
                let occ = anchor + ms;
                if occ <= now {
                    Some(occ)
                } else {
                    None
                }
            }
            When::Clock { hour, min } => {
                let anchor = self.anchor(file, meta)?;
                let occ = next_daily_after(anchor, hour, min)?;
                if occ <= now {
                    Some(occ)
                } else {
                    None
                }
            }
            When::Daily { hour, min } => {
                let e = self.entries.get(&Self::full_key(file, meta));
                let anchor = e.map(|x| x.first_seen).filter(|x| *x > 0)?;
                let fired = e.map(|x| x.last_fired).unwrap_or(0);
                let base = anchor.max(fired);
                let occ = next_daily_after(base, hour, min)?;
                if occ <= now {
                    Some(occ)
                } else {
                    None
                }
            }
        }
    }

    /// 记录一次已触发：每日提醒把去重水位推进到当前已到点的最近一次（补触也只触发一次）。
    pub fn mark_fired(&mut self, file: &str, meta: &Meta, occ: i64, now: i64) {
        if let When::Daily { hour, min } = meta.when {
            let k = Self::full_key(file, meta);
            if let Some(e) = self.entries.get_mut(&k) {
                let latest = latest_daily_at_or_before(now, hour, min).unwrap_or(occ).max(occ);
                if latest > e.last_fired {
                    e.last_fired = latest;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
        local_to_utc_ms(y, mo, d, h, mi, s).unwrap()
    }

    #[test]
    fn parse_forms() {
        let m = parse_line("@提醒 +30m 交报告").unwrap();
        assert_eq!(m.when, When::After(1_800_000));
        assert_eq!(m.text, "交报告");
        // 写回正文的相对写法必须可再次解析（否则保存后提醒就失效）
        for when in [When::After(1_800_000), When::After(2000), When::Clock { hour: 9, min: 30 }, When::Daily { hour: 9, min: 0 }, When::At(at(2026, 12, 29, 9, 0, 0))] {
            let m = parse_line(&Meta { when: when.clone(), text: "喝水".into() }.line_text()).unwrap();
            assert_eq!((m.when, m.text.as_str()), (when.clone(), "喝水"), "回写: {}", Meta { when, text: "喝水".into() }.line_text());
        }
        let c = parse_line("  @提醒 09:30 站会").unwrap();
        assert_eq!(c.when, When::Clock { hour: 9, min: 30 });
        assert_eq!(c.text, "站会");
        assert_eq!(parse_line("@提醒 每天 18:00 下班").unwrap().when, When::Daily { hour: 18, min: 0 });
        assert_eq!(parse_line("@提醒 每天18:00").unwrap().when, When::Daily { hour: 18, min: 0 });
        assert!(parse_line("@提醒事项 09:30 不是提醒").is_none());
        assert!(parse_line("@提醒 +0m").is_none());
        assert!(parse_line("@提醒 25:00").is_none());
        assert!(parse_line("@提醒 09:30:15").is_none(), "钟点只到分钟");
        assert!(parse_line("@提醒").is_none());
        assert!(parse_line("正文 @提醒 09:30").is_none());
        assert_eq!(parse_line("@提醒 +2h").unwrap().text, "");
    }

    #[test]
    fn absolute_round_trip_and_invalid_dates() {
        let ms = at(2026, 12, 28, 14, 30, 0);
        let m = parse_line("@提醒 2026-12-28 14:30 开会").unwrap();
        assert_eq!(m.when, When::At(ms));
        assert_eq!(m.text, "开会");
        assert_eq!(m.line_text(), "@提醒 2026-12-28 14:30 开会");
        assert_eq!(parse_line("@提醒 2026/12/28 14:30 开会").unwrap().when, When::At(ms));
        assert!(parse_line("@提醒 2026-02-30 10:00").is_none());
        assert!(parse_line("@提醒 2026-12-28 25:00").is_none());
        assert!(parse_line("@提醒 2026-12-28").is_none());
        assert!(parse_line("@提醒 2026-12-28 14:30:61").is_none());
        let m2 = parse_line("@提醒 2026-12-28 14:30:05").unwrap();
        assert_eq!(m2.when, When::At(ms + 5000));
        assert_eq!(m.display(), "12-28 14:30");
        assert_eq!(format_after(86_400_000), "1 天后");
        assert_eq!(format_after(7_200_000), "2 小时后");
        assert_eq!(format_after(1_800_000), "30 分钟后");
        assert_eq!(format_after(15_000), "15 秒后");
    }

    #[test]
    fn user_input_forms() {
        let now = at(2026, 12, 28, 10, 0, 0);
        let ok = |s: &str| parse_user_input(s, now).unwrap();
        assert_eq!(ok("20分钟后").when, When::After(1_200_000));
        assert_eq!(ok("1小时30分钟后").when, When::After(5_400_000));
        assert_eq!(ok("半小时后").when, When::After(1_800_000));
        assert_eq!(ok(" +2h ").when, When::After(7_200_000));
        assert_eq!(ok("@提醒 +45s").when, When::After(45_000));
        assert_eq!(ok("明天 09:00").when, When::At(at(2026, 12, 29, 9, 0, 0)));
        assert_eq!(ok("今天 18:30").when, When::At(at(2026, 12, 28, 18, 30, 0)));
        assert_eq!(ok("后天 10:00").when, When::At(at(2026, 12, 30, 10, 0, 0)));
        assert_eq!(ok("09:30").when, When::Clock { hour: 9, min: 30 });
        assert_eq!(ok("每天 09:00").when, When::Daily { hour: 9, min: 0 });
        assert_eq!(ok("2026-12-31 23:59").when, When::At(at(2026, 12, 31, 23, 59, 0)));
        // 时间后附说明
        let m = ok("明天 09:00 交周报");
        assert_eq!((m.when, m.text.as_str()), (When::At(at(2026, 12, 29, 9, 0, 0)), "交周报"));
        let m = ok("20分钟后 喝水");
        assert_eq!((m.when, m.text.as_str()), (When::After(1_200_000), "喝水"));
        let m = ok("09:30 站会");
        assert_eq!((m.when, m.text.as_str()), (When::Clock { hour: 9, min: 30 }, "站会"));
        assert!(parse_user_input("", now).is_err());
        assert!(parse_user_input("   ", now).is_err());
        assert!(parse_user_input("@提醒", now).is_err());
        assert!(parse_user_input("今天 09:00", now).is_err(), "今天已过去的时刻要报错");
        assert!(parse_user_input("随便写写", now).is_err());
        assert!(parse_user_input("25:99", now).is_err());
        assert!(parse_user_input("0分钟后", now).is_err());
        assert!(parse_user_input("2026-02-30 10:00", now).is_err());
        // 对话框回填文本必须能原样解析回等价计划与说明
        let m = Meta { when: When::At(at(2026, 12, 31, 23, 59, 0)), text: "年末".into() };
        let back = parse_user_input(&input_prefill(&m), now).unwrap();
        assert_eq!((back.when, back.text), (m.when, m.text));
        for when in [When::Daily { hour: 8, min: 5 }, When::Clock { hour: 10, min: 0 }, When::After(1_800_000), When::At(at(2027, 1, 1, 0, 0, 0))] {
            let m = Meta { when, text: "喝水".into() };
            let prefill = input_prefill(&m);
            let back = parse_user_input(&prefill, now).unwrap();
            assert_eq!((&back.when, &back.text), (&m.when, &m.text), "回填：{prefill}");
            assert_eq!(input_prefill(&back), prefill, "回填需幂等");
        }
    }

    #[test]
    fn calendar_math_round_trips() {
        for (y, m, d) in [(2024, 2, 29), (2000, 3, 1), (1900, 3, 1), (2026, 12, 31), (2027, 1, 1), (1601, 1, 1)] {
            let z = civil_days(y, m, d);
            assert_eq!(civil_from_days(z), (y, m, d), "{y}-{m}-{d}");
        }
        let t = at(2026, 12, 28, 8, 0, 0);
        assert_eq!(next_daily_after(t, 9, 0), Some(at(2026, 12, 28, 9, 0, 0)));
        assert_eq!(next_daily_after(at(2026, 12, 28, 9, 0, 0), 9, 0), Some(at(2026, 12, 29, 9, 0, 0)));
        assert_eq!(next_daily_after(at(2026, 12, 31, 10, 0, 0), 9, 0), Some(at(2027, 1, 1, 9, 0, 0)));
        assert_eq!(latest_daily_at_or_before(at(2026, 12, 28, 8, 59, 59), 9, 0), Some(at(2026, 12, 27, 9, 0, 0)));
        assert_eq!(latest_daily_at_or_before(at(2026, 1, 1, 8, 0, 0), 9, 0), Some(at(2025, 12, 31, 9, 0, 0)));
    }

    #[test]
    fn daily_fires_once_per_day_and_catches_up_once() {
        let mut st = ReminderState::default();
        let m = parse_line("@提醒 每天 09:00 站会").unwrap();
        let day0 = at(2026, 12, 28, 8, 0, 0);
        assert_eq!(st.due_occurrence("a.md", &m, at(2026, 12, 28, 8, 30, 0)), None, "未登记不算到期");
        assert!(st.sync_after_save("a.md", "@提醒 每天 09:00 站会\n", day0));
        let nine = at(2026, 12, 28, 9, 0, 0);
        assert_eq!(st.due_occurrence("a.md", &m, nine - 1), None);
        let occ = st.due_occurrence("a.md", &m, nine + 300).unwrap();
        assert_eq!(occ, nine);
        st.mark_fired("a.md", &m, occ, nine + 300);
        assert_eq!(st.due_occurrence("a.md", &m, nine + 1300), None);
        let next = at(2026, 12, 29, 9, 0, 0);
        assert_eq!(st.due_occurrence("a.md", &m, next - 1), None);
        let occ2 = st.due_occurrence("a.md", &m, next + 5).unwrap();
        assert_eq!(occ2, next);
        st.mark_fired("a.md", &m, occ2, next + 5);
        assert_eq!(st.due_occurrence("a.md", &m, next + 50_000), None);
        // 睡了三天才开机：只补触发一次，水位推进到当天最近一次
        let later = at(2026, 12, 31, 12, 0, 0);
        let occ3 = st.due_occurrence("a.md", &m, later).unwrap();
        assert_eq!(occ3, at(2026, 12, 30, 9, 0, 0));
        st.mark_fired("a.md", &m, occ3, later);
        assert_eq!(st.entries.values().next().unwrap().last_fired, at(2026, 12, 31, 9, 0, 0));
        assert_eq!(st.due_occurrence("a.md", &m, later), None);
        // 状态序列化往返后仍然生效
        let st2: ReminderState = serde_json::from_slice(&serde_json::to_vec(&st).unwrap()).unwrap();
        assert_eq!(st2.due_occurrence("a.md", &m, later), None);
        assert_eq!(st2.due_occurrence("a.md", &m, at(2027, 1, 1, 9, 0, 1)), Some(at(2027, 1, 1, 9, 0, 0)));
        // 修改时间后旧水位不挡新时间
        let m2 = parse_line("@提醒 每天 10:00").unwrap();
        st.sync_after_save("a.md", "@提醒 每天 10:00\n", at(2026, 12, 31, 8, 0, 0));
        assert_eq!(st.due_occurrence("a.md", &m2, at(2026, 12, 31, 10, 0, 1)), Some(at(2026, 12, 31, 10, 0, 0)));
        assert!(!st.entries.contains_key("a.md|daily:09:00"), "旧时间应被清理");
    }

    #[test]
    fn one_shot_clock_fires_next_occurrence_only() {
        let mut st = ReminderState::default();
        let m = parse_line("@提醒 09:30 站会").unwrap();
        let now = at(2026, 12, 28, 10, 0, 0);
        assert_eq!(st.due_occurrence("a.md", &m, now), None, "未登记不算到期");
        st.register("a.md", &m, now);
        assert_eq!(st.due_occurrence("a.md", &m, now + 60_000), None);
        // 已经过了 09:30 → 下一个是明天 09:30
        assert_eq!(st.due_occurrence("a.md", &m, at(2026, 12, 29, 9, 30, 0)), Some(at(2026, 12, 29, 9, 30, 0)));
        // 锚点在钟点之前 → 当天触发
        st.register("b.md", &m, at(2026, 12, 28, 8, 0, 0));
        assert_eq!(st.due_occurrence("b.md", &m, at(2026, 12, 28, 9, 30, 2)), Some(at(2026, 12, 28, 9, 30, 0)));
    }

    #[test]
    fn relative_anchor_survives_restart_and_prunes_when_removed() {
        let mut st = ReminderState::default();
        let now = at(2026, 12, 28, 10, 0, 0);
        assert!(st.sync_after_save("a.md", "@提醒 +10s 喝水\n", now));
        assert!(!st.sync_after_save("a.md", "@提醒 +10s 喝水\n", now + 3000), "已有锚点不被后一次保存刷新");
        // 模拟重启：从磁盘读回状态
        let mut st2: ReminderState = serde_json::from_slice(&serde_json::to_vec(&st).unwrap()).unwrap();
        let m = parse_line("@提醒 +10s 喝水").unwrap();
        assert_eq!(st2.due_occurrence("a.md", &m, now + 9_999), None);
        assert_eq!(st2.due_occurrence("a.md", &m, now + 10_000), Some(now + 10_000));
        assert_eq!(st2.due_occurrence("a.md", &m, now + 999_999), Some(now + 10_000), "错过多时仍只报这次计划时间");
        // 触发移除行后锚点随之清理，重新写同样的相对时间会重新计时
        assert!(st2.sync_after_save("a.md", "只剩正文\n", now + 11_000));
        assert!(st2.entries.is_empty());
        assert_eq!(st2.due_occurrence("a.md", &m, now + 12_000), None);
        st2.register("a.md", &m, now + 20_000);
        assert_eq!(st2.due_occurrence("a.md", &m, now + 30_000), Some(now + 30_000));
        assert_eq!(st.due_occurrence("b.md", &m, now), None);
        assert!(st.prune_file("a.md"));
        assert!(!st.prune_file("a.md"));
    }

    #[test]
    fn set_replace_append_clear_and_remove_occurrence() {
        let now = at(2026, 12, 28, 10, 0, 0);
        let b = "# 标题\n\n正文\n";
        let m1 = Meta { when: When::At(now + 60_000), text: "开会".into() };
        let b1 = set_reminder(b, &m1);
        assert_eq!(b1, "# 标题\n\n正文\n\n@提醒 2026-12-28 10:01 开会\n");
        let m2 = Meta { when: When::Daily { hour: 9, min: 0 }, text: String::new() };
        let b2 = set_reminder(&b1, &m2);
        assert_eq!(b2, "# 标题\n\n正文\n\n@提醒 每天 09:00\n");
        assert_eq!(clear_reminder(&b2).unwrap(), "# 标题\n\n正文\n");
        assert_eq!(clear_reminder(b), None);
        assert_eq!(remove_occurrence(&b1, &When::At(now + 60_000)), "# 标题\n\n正文\n");
        assert_eq!(remove_occurrence(&b1, &When::At(now + 61_000)), b1, "不同计划时间不误删");
        assert_eq!(remove_occurrence(&b2, &When::Daily { hour: 9, min: 0 }), b2, "每日提醒不因一次触发被删除");
        assert_eq!(remove_occurrence("@提醒 2026-12-28 10:01 开会\n", &When::At(now + 60_000)), "");
        assert_eq!(remove_occurrence("@提醒 +30s 喝水\n", &When::After(30_000)), "");
        assert_eq!(remove_occurrence("@提醒 09:30 站会\n", &When::Clock { hour: 9, min: 30 }), "");
        // 追加（稍后提醒）不动原有每日提醒
        let m3 = Meta { when: When::At(now + 300_000), text: "站会".into() };
        let b3 = append_line(&b2, &m3);
        assert_eq!(b3, "# 标题\n\n正文\n\n@提醒 每天 09:00\n\n@提醒 2026-12-28 10:05 站会\n");
        assert_eq!(parse_metas(&b3).len(), 2);
        // 空文档加提醒 → 清除后回到空串
        let only = set_reminder("", &m2);
        assert_eq!(only, "@提醒 每天 09:00\n");
        assert_eq!(clear_reminder(&only).unwrap(), "");
        // 无结尾换行的正文追加提醒
        assert_eq!(set_reminder("正文", &m2), "正文\n\n@提醒 每天 09:00\n");
        assert_eq!(set_reminder("# T\n\n正文", &m2), "# T\n\n正文\n\n@提醒 每天 09:00\n");
        assert_eq!(set_reminder("", &m1), "@提醒 2026-12-28 10:01 开会\n");
    }
}
