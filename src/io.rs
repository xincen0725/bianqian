// 数据读写：全部落在 exe 同目录 data\ 下；原件安全优先（真原子替换 + 历史多版本分文件 + 路径安全校验）
use crate::storage_models::{Index, LegacyHistory, LogLine, Note, Prefs};
use crate::util;
use std::path::{Component, Path, PathBuf};

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    exe_dir().join("data")
}

pub fn notes_dir() -> PathBuf {
    data_dir().join("notes")
}

pub fn trash_dir() -> PathBuf {
    data_dir().join("trash")
}

pub fn history_dir() -> PathBuf {
    data_dir().join("history")
}

pub fn index_path() -> PathBuf {
    data_dir().join("index.json")
}

pub fn prefs_path() -> PathBuf {
    data_dir().join("prefs.json")
}

pub fn legacy_history_path() -> PathBuf {
    data_dir().join("history.json")
}

pub fn startup_log_path() -> PathBuf {
    data_dir().join("startup.log")
}

pub fn reminders_state_path() -> PathBuf {
    data_dir().join("reminders.json")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(notes_dir())?;
    std::fs::create_dir_all(trash_dir())?;
    std::fs::create_dir_all(history_dir())?;
    Ok(())
}

pub fn boot_log() {
    if ensure_dirs().is_err() {
        return;
    }
    let line = LogLine {
        at: util::now_ms(),
        kind: "start".into(),
        msg: format!("pid={}", std::process::id()),
    };
    append_log(&line);
}

pub fn append_log(line: &LogLine) {
    let p = startup_log_path();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        use std::io::Write;
        let _ = writeln!(f, "{}\t{}\t{}", line.at, line.kind, line.msg.replace('\t', " ").replace('\n', " "));
    }
}

/// 真原子写：写临时文件 + MoveFileExW(MOVEFILE_REPLACE_EXISTING | WRITE_THROUGH)。
/// 不在失败时删除目标原文件，杜绝「先删原文件再 rename 失败」的丢文件窗口。
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let ext = format!(
        "tmp.{}.{}",
        std::process::id(),
        util::now_ms() % 1_000_000
    );
    let tmp = path.with_extension(ext);
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        let _ = f.sync_all();
    }
    let wtmp: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
    let wdst: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let ok = unsafe {
        crate::winapi_glue::MoveFileExW(
            wtmp.as_ptr(),
            wdst.as_ptr(),
            crate::winapi_glue::MOVEFILE_REPLACE_EXISTING | crate::winapi_glue::MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        // 清理未完成的 tmp，保留原目标文件原封不动
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let data = serde_json::to_vec_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    atomic_write_bytes(path, &data)
}

fn sanitize_note(n: &mut Note) {
    if n.kind != "txt" && n.kind != "md" {
        n.kind = "md".into();
    }
    if n.color < -1 || n.color >= 6 {
        n.color = -1;
    }
    if n.title.trim().is_empty() {
        n.title = "未命名便签".to_string();
    }
}

/// 校验文件名只是单层纯文件名（防止 index.json 里的 file 字段含 .. 路径穿越）。
/// 同时拒绝：尾随点/空格（Windows 资源管理器与普通 API 处理这类名字很别扭）、
/// Windows 设备保留名（CON/NUL/COM1 等，创建会失败或指向设备）、
/// 以及超过 MAX_PATH 余量的超长名字（未加 longPathAware 清单时容易突破 260 上限）。
pub fn is_safe_filename(file: &str) -> bool {
    if file.is_empty() || file.len() > 200 {
        return false;
    }
    if file.contains('/') || file.contains('\\') || file.contains('\0') {
        return false;
    }
    // 尾随点或空格：Windows 会自动裁掉它们，导致「索引里的名字」与「磁盘实际名字」不一致
    if file.ends_with('.') || file.ends_with(' ') || file.starts_with(' ') {
        return false;
    }
    // Windows 设备保留名（不区分大小写，带任意扩展名也算）
    let stem = file.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
    {
        return false;
    }
    let p = Path::new(file);
    let mut comps = p.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(s)), None) => {
            let name = s.to_string_lossy();
            name != "." && name != ".."
        }
        _ => false,
    }
}

pub fn load_index() -> Index {
    let p = index_path();
    match std::fs::read(&p) {
        Ok(bytes) => match serde_json::from_slice::<Index>(&bytes) {
            Ok(mut idx) => {
                for n in &mut idx.notes {
                    sanitize_note(n);
                }
                idx.notes.retain(|n| is_safe_filename(&n.file));
                idx
            }
            Err(e) => {
                let bak = data_dir().join(format!("index.damaged.{}", util::now_ms()));
                let _ = std::fs::copy(&p, &bak);
                append_log(&LogLine {
                    at: util::now_ms(),
                    kind: "err".into(),
                    msg: format!("index.json 损坏，已备份并尝试从 notes\\ 重建: {e}"),
                });
                rebuild_index_from_disk()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Index::default(),
        Err(e) => {
            append_log(&LogLine {
                at: util::now_ms(),
                kind: "err".into(),
                msg: format!("index.json 读取失败，从 notes\\ 重建: {e}"),
            });
            rebuild_index_from_disk()
        }
    }
}

pub fn save_index(idx: &Index) -> bool {
    match write_json_atomic(&index_path(), idx) {
        Ok(()) => true,
        Err(e) => {
            append_log(&LogLine {
                at: util::now_ms(),
                kind: "err".into(),
                msg: format!("index save fail: {e}"),
            });
            false
        }
    }
}

pub fn load_prefs() -> Prefs {
    match std::fs::read(prefs_path()) {
        Ok(bytes) => serde_json::from_slice::<Prefs>(&bytes).unwrap_or_default(),
        Err(_) => Prefs::default(),
    }
}

pub fn save_prefs(p: &Prefs) {
    let _ = write_json_atomic(&prefs_path(), p);
}

pub fn note_path(n: &Note) -> PathBuf {
    if is_safe_filename(&n.file) {
        let base = if n.deleted { trash_dir() } else { notes_dir() };
        base.join(&n.file)
    } else {
        notes_dir().join("_invalid_filename_")
    }
}

pub fn resolve_note_path(n: &Note) -> PathBuf {
    // 兼容旧版已删条目正文曾被直接删除的情况
    let p = note_path(n);
    if !p.exists() {
        let alt = if n.deleted { notes_dir() } else { trash_dir() }.join(&n.file);
        if alt.exists() {
            return alt;
        }
    }
    p
}

fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
        // UTF-16 LE BOM
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    let raw = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => decode_ansi(raw),
    }
}

/// 用系统 MultiByteToWideChar 回退解码 GBK/ACP（中文 Windows 上 CP_ACP=936 即 GBK）
fn decode_ansi(raw: &[u8]) -> String {
    unsafe {
        use crate::winapi_glue as w;
        let need = w::MultiByteToWideChar(w::CP_ACP, 0, raw.as_ptr(), raw.len() as i32, std::ptr::null_mut(), 0);
        if need <= 0 {
            return String::from_utf8_lossy(raw).into_owned();
        }
        let mut buf = vec![0u16; need as usize + 1];
        let got = w::MultiByteToWideChar(w::CP_ACP, 0, raw.as_ptr(), raw.len() as i32, buf.as_mut_ptr(), need);
        if got <= 0 {
            return String::from_utf8_lossy(raw).into_owned();
        }
        buf.truncate(got as usize);
        String::from_utf16_lossy(&buf)
    }
}

pub fn read_body(n: &Note) -> String {
    read_body_checked(n).unwrap_or_default()
}

/// 返回 Result 以便业务层区分「文件确实为空」与「读取失败（不能盲目拿空串覆盖原文件）」
pub fn read_body_checked(n: &Note) -> std::io::Result<String> {
    if !is_safe_filename(&n.file) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "非法文件名"));
    }
    let bytes = std::fs::read(resolve_note_path(n))?;
    Ok(util::normalize_newlines(&decode_text_bytes(&bytes)))
}

pub fn write_body(n: &Note, text: &str) -> std::io::Result<()> {
    ensure_dirs()?;
    if !is_safe_filename(&n.file) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "非法文件名"));
    }
    let p = note_path(n);
    let norm = util::normalize_newlines(text);
    atomic_write_bytes(&p, norm.as_bytes())
}

/// 比较两个文件内容是否完全一致。
/// 关键：两次读取都失败时绝不算「相同」——旧写法 `read(a).ok() == read(b).ok()` 在双方都读失败时
/// 得到 `None == None == true`，会让调用方误判同源并删掉其中一份，造成数据丢失。
fn same_content(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn unique_sibling(path: &Path, tag: &str) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut bump = 0u32;
    loop {
        let name = if bump == 0 {
            format!("{stem}.{tag}.{ext}")
        } else {
            format!("{stem}.{tag}{bump}.{ext}")
        };
        let cand = path.with_file_name(name);
        if !cand.exists() {
            return cand;
        }
        bump += 1;
        if bump > 10_000 {
            return path.with_file_name(format!("{stem}.{tag}.{}.{ext}", util::now_ms()));
        }
    }
}

/// 软删除：把正文文件移入 data\trash\，保留可恢复。
/// 任何失败都向上返回错误，调用方必须据此拒绝把便签标记为「已删除」，否则会出现索引与文件状态分裂。
pub fn move_note_to_trash(n: &Note) -> std::io::Result<()> {
    ensure_dirs()?;
    if !is_safe_filename(&n.file) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "非法文件名"));
    }
    let cur = resolve_note_path(n);
    if !cur.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "正文文件不存在"));
    }
    let dst = trash_dir().join(&n.file);
    if cur == dst {
        return Ok(());
    }
    if dst.exists() {
        // 回收站已有同名文件：内容相同则视为同一份，直接结束；不同则给旧的改名留档，绝不删除
        if same_content(&cur, &dst) {
            std::fs::remove_file(&cur)?;
            return Ok(());
        }
        let keep = unique_sibling(&dst, "older");
        std::fs::rename(&dst, &keep)?;
    }
    std::fs::rename(&cur, &dst)
}

#[derive(Debug, PartialEq)]
pub enum RestoreOutcome {
    /// 已把回收站正文移回 notes\
    Moved,
    /// notes\ 里已有完全相同的文件，回收站副本已清理
    AlreadySame,
    /// 回收站正文丢失，已用最近历史快照重建
    RebuiltFromHistory,
}

/// 从回收站恢复：把正文文件移回 data\notes\。
/// 返回细粒度结果，绝不「什么都没做却报成功」。
pub fn restore_note_from_trash(n: &Note) -> Result<RestoreOutcome, String> {
    ensure_dirs().map_err(|e| format!("数据目录不可用: {e}"))?;
    if !is_safe_filename(&n.file) {
        return Err("非法文件名".into());
    }
    let src = trash_dir().join(&n.file);
    let dst = notes_dir().join(&n.file);
    if dst.exists() {
        if !src.exists() {
            return Err("回收站正文已丢失，但 notes\\ 里已有同名文件；请先确认哪一份是你要的".into());
        }
        if same_content(&src, &dst) {
            let _ = std::fs::remove_file(&src);
            return Ok(RestoreOutcome::AlreadySame);
        }
        return Err(format!(
            "notes\\ 已存在同名文件「{}」且内容不同，未做任何覆盖；请先手动处理该文件再恢复",
            n.file
        ));
    }
    if src.exists() {
        return std::fs::rename(&src, &dst).map(|_| RestoreOutcome::Moved).map_err(|e| format!("移动回 notes\\ 失败: {e}"));
    }
    // 回收站正文丢失：尝试用最近一条历史快照重建（绝不写空文件）
    if let Some((p, _)) = list_history_entries(n).first().cloned() {
        let body = read_history_entry(&p);
        if !body.is_empty() {
            let mut tmp = n.clone();
            tmp.deleted = false;
            atomic_write_bytes(&dst, body.as_bytes()).map_err(|e| format!("用历史快照重建失败: {e}"))?;
            return Ok(RestoreOutcome::RebuiltFromHistory);
        }
    }
    Err("回收站正文与历史快照都已丢失，无法恢复".into())
}

/// 永久彻底删除。
/// 只删除回收站副本与历史目录；notes\ 里的同名文件只有在「与回收站副本内容一致」时才删，
/// 避免把内容不同的另一个文件（或从未成功进过回收站的原文件）一并永久删除。
/// 返回 true 表示索引条目可以安全移除。
pub fn purge_note(n: &Note) -> bool {
    if !is_safe_filename(&n.file) {
        return false;
    }
    let trash_copy = trash_dir().join(&n.file);
    let notes_copy = notes_dir().join(&n.file);
    let had_trash = trash_copy.exists();
    if had_trash {
        // 先判内容再删，顺序不能颠倒（删了就没法比较了）
        let same = notes_copy.exists() && same_content(&trash_copy, &notes_copy);
        let _ = std::fs::remove_file(&trash_copy);
        if same {
            // 同一份正文的残留副本，可以一起清掉
            let _ = std::fs::remove_file(&notes_copy);
        }
        // 内容不同则保留 notes\ 那份：它不是这条回收站条目，删掉就是删别人的数据
    } else if notes_copy.exists() {
        // 正文只在 notes\ 里：这是「删除未成功」的残留，保留文件不删，交由调用方提示
        return false;
    }
    let stem = Path::new(&n.file)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if is_safe_filename(&stem) && !stem.is_empty() {
        let _ = std::fs::remove_dir_all(history_dir().join(&stem));
    }
    true
}

pub fn file_exists(file: &str) -> bool {
    is_safe_filename(file) && notes_dir().join(file).exists()
}

/// 生成全局唯一的文件名：时间戳 + 冲突计数后缀，绝不覆盖已有文件
pub fn unique_note_filename(title: &str, kind: &str, now: i64) -> String {
    let ext = if kind == "txt" { "txt" } else { "md" };
    let first = util::make_filename(title, ext, now);
    if is_safe_filename(&first) && !file_exists(&first) {
        return first;
    }
    let stem = first
        .strip_suffix(&format!(".{ext}"))
        .unwrap_or(&first)
        .to_string();
    for seq in 1..100000u32 {
        let cand = format!("{stem}_{seq}.{ext}");
        if is_safe_filename(&cand) && !file_exists(&cand) {
            return cand;
        }
    }
    format!("{now}_{}_{}.{ext}", util::now_ms(), std::process::id())
}

pub fn create_note(title: &str, kind: &str, body: &str) -> std::io::Result<Note> {
    ensure_dirs()?;
    let kind = if kind == "txt" { "txt" } else { "md" };
    let now = util::now_ms();
    let file = unique_note_filename(title, kind, now);
    let mut n = Note::new(title, kind, &file);
    n.created = now;
    n.updated = now;
    if kind == "md" {
        n.tags = util::parse_tags_from_body(body);
        if title.trim().is_empty() || title == "未命名便签" {
            let dt = util::derive_title(body);
            if dt != "未命名便签" {
                n.title = dt;
            }
        }
    }
    write_body(&n, body)?;
    Ok(n)
}

// -------------------------------------------------------------
// 历史版本：按便签分目录存放纯文本快照 data\history\<stem>\<ts>.md，不再全量重写单个大 JSON
// -------------------------------------------------------------

fn note_history_dir(n: &Note) -> Option<PathBuf> {
    let stem = Path::new(&n.file).file_stem()?.to_string_lossy().to_string();
    if !is_safe_filename(&stem) || stem.is_empty() {
        return None;
    }
    Some(history_dir().join(stem))
}

/// 保存一条被覆盖前的历史快照（与最近一版内容相同时不重复存）
pub fn save_history_snapshot(n: &Note, body_before: &str, kind: &str) {
    if body_before.is_empty() {
        return;
    }
    let Some(hdir) = note_history_dir(n) else {
        return;
    };
    let ext = if kind == "txt" { "txt" } else { "md" };
    // 若最新一版快照内容与本次相同则跳过
    if let Some(latest_path) = list_history_entries(n).first().map(|(p, _)| p.clone()) {
        if let Ok(prev) = std::fs::read(&latest_path) {
            if decode_text_bytes(&prev) == body_before {
                return;
            }
        }
    }
    if std::fs::create_dir_all(&hdir).is_err() {
        return;
    }
    let ts = util::now_ms();
    let mut target = hdir.join(format!("{ts}.{ext}"));
    let mut bump = 0u32;
    while target.exists() {
        bump += 1;
        target = hdir.join(format!("{ts}_{bump}.{ext}"));
    }
    let _ = atomic_write_bytes(&target, body_before.as_bytes());
    prune_history(&hdir, 20);
}

fn prune_history(dir: &Path, keep: usize) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        if files.len() > keep {
            files.sort();
            let remove_cnt = files_len_trim(files.len(), keep);
            for p in files.into_iter().take(remove_cnt) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

fn files_len_trim(len: usize, keep: usize) -> usize {
    len.saturating_sub(keep)
}

/// 返回某便签的历史快照（新→旧），元素为 (快照路径, 时间戳)
pub fn list_history_entries(n: &Note) -> Vec<(PathBuf, i64)> {
    let mut out = Vec::new();
    if let Some(hdir) = note_history_dir(n) {
        if let Ok(rd) = std::fs::read_dir(&hdir) {
            for e in rd.filter_map(|e| e.ok()) {
                let p = e.path();
                if p.extension().map(|s| s == "md" || s == "txt").unwrap_or(false) {
                    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let ts = stem
                        .split('_')
                        .next()
                        .and_then(|t| t.parse::<i64>().ok())
                        .unwrap_or(0);
                    out.push((p, ts));
                }
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

pub fn read_history_entry(path: &Path) -> String {
    std::fs::read(path)
        .map(|b| util::normalize_newlines(&decode_text_bytes(&b)))
        .unwrap_or_default()
}

/// 一次性迁移旧版 history.json 到按便签目录存储（完成后改名备份，不再读取）
pub fn migrate_legacy_history(index: &Index) {
    let p = legacy_history_path();
    let Ok(bytes) = std::fs::read(&p) else {
        return;
    };
    if let Ok(lh) = serde_json::from_slice::<LegacyHistory>(&bytes) {
        for (key, entry) in lh.at {
            if let Some(n) = index.notes.iter().find(|n| n.file == key) {
                save_history_snapshot(n, &entry.data, if n.kind == "txt" { "txt" } else { "md" });
            }
        }
    }
    let migrated = data_dir().join("history.migrated.json");
    let _ = std::fs::rename(&p, migrated);
}

// -------------------------------------------------------------
// 外部文件收纳 + 损坏重建
// -------------------------------------------------------------

pub fn import_single_file_into(n_path: &Path) -> std::io::Result<Note> {
    ensure_dirs()?;
    let ext = n_path
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "md".into());
    let kind = if ext == "txt" { "txt" } else { "md" };
    let bytes = std::fs::read(n_path)?;
    let body = util::normalize_newlines(&decode_text_bytes(&bytes));
    let stem = n_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "导入便签".into());
    let title = if kind == "md" {
        util::derive_title(&body)
    } else {
        stem
    };
    let mut n = create_note(&title, kind, &body)?;
    n.title = title;
    if kind == "md" {
        n.tags = util::parse_tags_from_body(&body);
    }
    Ok(n)
}

fn body_from_orphan_file(file_name: &str) -> String {
    std::fs::read(notes_dir().join(file_name))
        .map(|b| util::normalize_newlines(&decode_text_bytes(&b)))
        .unwrap_or_default()
}

/// 扫描 data\notes\ 里未被 index 收录的 .md/.txt 文件自动纳入库
pub fn collect_unindexed_files(idx: &mut Index) -> usize {
    let mut known: std::collections::HashSet<String> = idx.notes.iter().map(|n| n.file.clone()).collect();
    let mut added = 0usize;
    let Ok(rd) = std::fs::read_dir(notes_dir()) else {
        return 0;
    };
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().to_string();
        if known.contains(&name) || !is_safe_filename(&name) {
            continue;
        }
        let lower = name.to_lowercase();
        if !(lower.ends_with(".md") || lower.ends_with(".txt")) {
            continue;
        }
        let body = body_from_orphan_file(&name);
        let kind = if lower.ends_with(".txt") { "txt" } else { "md" };
        let mtime = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or_else(util::now_ms);
        let title = if kind == "md" { util::derive_title(&body) } else {
            Path::new(&name)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| name.clone())
        };
        let mut n = Note::new(&title, kind, &name);
        n.created = mtime;
        n.updated = mtime;
        n.tags = if kind == "md" { util::parse_tags_from_body(&body) } else { Vec::new() };
        known.insert(name);
        idx.notes.push(n);
        added += 1;
    }
    added
}

fn rebuild_index_from_disk() -> Index {
    let mut idx = Index::default();
    collect_unindexed_files(&mut idx);
    let now = util::now_ms();
    for n in &mut idx.notes {
        n.updated = now;
    }
    if !idx.notes.is_empty() {
        let _ = save_index(&idx);
    }
    idx
}

/// 清理超过 30 天的回收站条目
pub fn purge_expired_trash(idx: &mut Index) -> usize {
    let cutoff = util::now_ms() - 30 * 24 * 3600 * 1000;
    let before = idx.notes.len();
    let expired: Vec<Note> = idx
        .notes
        .iter()
        .filter(|n| n.deleted && n.deleted_at > 0 && n.deleted_at < cutoff)
        .cloned()
        .collect();
    let mut kept_back = 0usize;
    for n in &expired {
        if !purge_note(n) {
            kept_back += 1;
        }
    }
    if kept_back > 0 {
        append_log(&LogLine {
            at: util::now_ms(),
            kind: "warn".into(),
            msg: format!("{kept_back} 条过期回收站便签的正文仍留在 notes\\（未能确认回收站副本），已保留占位条目不删索引"),
        });
    }
    idx.notes
        .retain(|n| !(n.deleted && n.deleted_at > 0 && n.deleted_at < cutoff) || notes_dir().join(&n.file).exists());
    before - idx.notes.len()
}

/// 导出全部便签为 JSON 备份：优先使用内存里的 State（含尚未写盘的正文与元数据），
/// 并额外带上回收站条目与偏好设置，换机恢复更完整。
pub fn export_to(out: &Path, idx: &Index, mem_body: Option<(&str, &str)>, prefs: Option<&Prefs>) -> Result<(), String> {
    #[derive(serde::Serialize)]
    struct BackupNote {
        title: String,
        kind: String,
        tags: Vec<String>,
        color: i32,
        pinned: bool,
        deleted: bool,
        deleted_at: i64,
        body: String,
        created: i64,
        updated: i64,
    }
    #[derive(serde::Serialize)]
    struct Backup {
        version: u32,
        exported: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        prefs: Option<Prefs>,
        notes: Vec<BackupNote>,
    }
    let notes = idx
        .notes
        .iter()
        .map(|n| {
            let body = match mem_body {
                Some((f, b)) if f == n.file => b.to_string(),
                _ => {
                    if n.deleted {
                        let p = trash_dir().join(&n.file);
                        std::fs::read(&p)
                            .map(|b| util::normalize_newlines(&decode_text_bytes(&b)))
                            .unwrap_or_default()
                    } else {
                        read_body(n)
                    }
                }
            };
            BackupNote {
                title: n.title.clone(),
                kind: n.kind.clone(),
                tags: n.tags.clone(),
                color: n.color,
                pinned: n.pinned,
                deleted: n.deleted,
                deleted_at: n.deleted_at,
                body,
                created: n.created,
                updated: n.updated,
            }
        })
        .collect();
    let b = Backup {
        version: 3,
        exported: util::now_ms(),
        prefs: prefs.cloned(),
        notes,
    };
    let data = serde_json::to_vec_pretty(&b).map_err(|e| e.to_string())?;
    atomic_write_bytes(out, &data).map_err(|e| e.to_string())
}

/// 导入备份：先全量校验、再统一落盘，任一写入失败就回滚已写入的文件，绝不留孤儿正文。
/// 标签统一以正文为准：备份里存在但正文没有的标签会被写回正文，避免用户一编辑就被重算清空。
pub fn import_notes_from(path: &Path) -> Result<Vec<Note>, String> {
    #[derive(serde::Deserialize)]
    struct BackupNote {
        #[serde(default)]
        title: String,
        #[serde(default = "def_kind")]
        kind: String,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default = "def_color")]
        color: i32,
        #[serde(default)]
        pinned: bool,
        #[serde(default)]
        deleted: bool,
        #[serde(default)]
        deleted_at: i64,
        #[serde(default)]
        body: String,
        #[serde(default)]
        created: i64,
        #[serde(default)]
        updated: i64,
    }
    fn def_kind() -> String {
        "md".into()
    }
    fn def_color() -> i32 {
        -1
    }
    #[derive(serde::Deserialize)]
    struct Backup {
        #[serde(default)]
        notes: Vec<BackupNote>,
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let b: Backup = serde_json::from_slice(&bytes).map_err(|e| format!("备份文件格式无效: {e}"))?;

    // 第一遍：全量校验（任何一条非法都直接失败，此时磁盘上还没有任何改动）
    for (i, n) in b.notes.iter().enumerate() {
        if n.kind != "md" && n.kind != "txt" {
            return Err(format!("备份第 {} 条包含不支持的格式类型: {:?}", i + 1, n.kind));
        }
    }
    ensure_dirs().map_err(|e| e.to_string())?;

    // 第二遍：按顺序落盘，并记录已写入的路径用于失败回滚
    let mut added: Vec<Note> = Vec::new();
    let mut written: Vec<PathBuf> = Vec::new();
    let rollback = |written: &[PathBuf]| {
        for p in written {
            let _ = std::fs::remove_file(p);
        }
    };
    for n in &b.notes {
        let body_norm = util::normalize_newlines(&n.body);
        let title = if n.title.trim().is_empty() {
            util::derive_title(&body_norm)
        } else {
            n.title.trim().chars().take(120).collect::<String>()
        };
        let extra_tags: Vec<String> = if n.kind == "md" {
            note_tags_from_backup_or_body(&n.tags, &body_norm)
        } else {
            Vec::new()
        };
        // 备份标签统一写回正文，正文成为唯一数据源
        let body_final = if n.kind == "md" && !extra_tags.is_empty() {
            let in_body = util::parse_tags_from_body(&body_norm);
            let missing: Vec<&String> = extra_tags.iter().filter(|t| !in_body.contains(t)).collect();
            if missing.is_empty() {
                body_norm.clone()
            } else {
                let tags_line = missing.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ");
                if body_norm.is_empty() {
                    tags_line
                } else if body_norm.ends_with('\n') {
                    format!("{body_norm}{tags_line}\n")
                } else {
                    format!("{body_norm}\n\n{tags_line}\n")
                }
            }
        } else {
            body_norm.clone()
        };
        let note = match create_note(&title, &n.kind, &body_final) {
            Ok(v) => v,
            Err(e) => {
                rollback(&written);
                return Err(format!("写入第 {} 条失败，已回滚本次导入: {e}", written.len() + 1));
            }
        };
        let np = note_path(&note);
        written.push(np.clone());
        let mut note = note;
        note.title = title;
        note.tags = if note.kind == "md" {
            let mut t = util::parse_tags_from_body(&body_final);
            t.truncate(64);
            t
        } else {
            Vec::new()
        };
        note.color = n.color.clamp(-1, 5);
        note.pinned = n.pinned;
        if n.created > 0 {
            note.created = n.created;
        }
        note.updated = if n.updated > 0 { n.updated } else { note.updated };
        if n.deleted && note_path(&note).exists() {
            note.deleted = true;
            note.deleted_at = if n.deleted_at > 0 { n.deleted_at } else { util::now_ms() };
            if let Err(e) = std::fs::rename(&np, trash_dir().join(&note.file)) {
                rollback(&written);
                return Err(format!("回收站条目写入失败，已回滚本次导入: {e}"));
            }
        }
        added.push(note);
    }
    Ok(added)
}

fn note_tags_from_backup_or_body(backup_tags: &[String], body: &str) -> Vec<String> {
    if backup_tags.is_empty() {
        return util::parse_tags_from_body(body);
    }
    let mut out: Vec<String> = Vec::new();
    for t in backup_tags {
        let clean: String = t
            .trim()
            .trim_start_matches('#')
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '#' && *c != '\\' && *c != '/')
            .take(32)
            .collect();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

pub fn export_single_note(n: &Note, out: &Path) -> Result<(), String> {
    let body = read_body(n);
    atomic_write_bytes(out, body.as_bytes()).map_err(|e| e.to_string())
}

pub fn health() -> Vec<String> {
    let mut v = Vec::new();
    if ensure_dirs().is_err() {
        v.push(format!("数据目录不可创建 {}", data_dir().display()));
        return v;
    }
    let probe = data_dir().join(".write-probe");
    if std::fs::write(&probe, "ok").is_err() {
        v.push(format!("数据目录不可写 {}", data_dir().display()));
    } else {
        let _ = std::fs::remove_file(&probe);
    }
    for n in &load_index().notes {
        if !n.deleted && !note_path(n).exists() {
            v.push(format!("正文文件缺失 {}", n.file));
        }
    }
    v
}

/// 跨目录便携副本互不干扰：互斥锁名带上 exe 所在目录的规范化路径哈希
pub fn instance_key() -> String {
    let dir = exe_dir();
    let canon = std::fs::canonicalize(&dir).unwrap_or(dir);
    let s = canon.to_string_lossy().to_lowercase();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("bianqian_single_instance_v2_{h:016x}")
}
