// 数据读写：全部落在 exe 同目录 data\ 下
use crate::storage_models::{History, Index, LogLine, Note, Prefs};
use crate::util;
use std::path::{Path, PathBuf};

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

pub fn index_path() -> PathBuf {
    data_dir().join("index.json")
}

pub fn prefs_path() -> PathBuf {
    data_dir().join("prefs.json")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

pub fn startup_log_path() -> PathBuf {
    data_dir().join("startup.log")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(notes_dir())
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
        let _ = writeln!(f, "{}\t{}\t{}", line.at, line.kind, line.msg.replace('\t', " "));
    }
}

/// 原子写 JSON：先 .tmp 再 rename
fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).unwrap_or_default())?;
    // Windows 上 rename 覆盖目标文件时若目标被占用会失败；
    // 先尝试直接替换，失败则删除目标后重试。
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

pub fn load_index() -> Index {
    match std::fs::read(index_path()) {
        Ok(bytes) => match serde_json::from_slice::<Index>(&bytes) {
            Ok(idx) => idx,
            Err(_) => {
                // 损坏留底
                let bak = data_dir().join(format!("index.damaged.{}", util::now_ms()));
                let _ = std::fs::copy(index_path(), bak);
                Index::default()
            }
        },
        Err(_) => Index::default(),
    }
}

pub fn save_index(idx: &Index) {
    if let Err(e) = write_json_atomic(&index_path(), idx) {
        append_log(&LogLine {
            at: util::now_ms(),
            kind: "err".into(),
            msg: format!("index save fail: {e}"),
        });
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

pub fn load_history() -> History {
    match std::fs::read(history_path()) {
        Ok(bytes) => serde_json::from_slice::<History>(&bytes).unwrap_or_default(),
        Err(_) => History::default(),
    }
}

pub fn save_history(h: &History) {
    let _ = write_json_atomic(&history_path(), h);
}

/// 载入全部初始数据
pub fn load_all() -> (Index, Prefs) {
    ensure_dirs().ok();
    (load_index(), load_prefs())
}

pub fn note_path(n: &Note) -> PathBuf {
    notes_dir().join(&n.file)
}

pub fn read_body(n: &Note) -> String {
    std::fs::read_to_string(note_path(n)).unwrap_or_default()
}

/// 写正文（原子：tmp + rename），返回是否成功
pub fn write_body(n: &Note, text: &str) -> std::io::Result<()> {
    ensure_dirs()?;
    let p = note_path(n);
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    if std::fs::rename(&tmp, &p).is_err() {
        let _ = std::fs::remove_file(&p);
        std::fs::rename(&tmp, &p)?;
    }
    Ok(())
}

pub fn delete_body(n: &Note) {
    let p = note_path(n);
    let _ = std::fs::remove_file(p);
}

/// 标题变化 → 同步文件名
pub fn rename_note(n: &Note, new_file: &str) -> bool {
    let oldp = note_path(n);
    let newp = notes_dir().join(new_file);
    if !oldp.exists() {
        // 文件丢了，直接承认新名
        return true;
    }
    if std::fs::rename(&oldp, &newp).is_ok() {
        true
    } else {
        // 跨卷/占用兜底：复制+删除
        match std::fs::copy(&oldp, &newp) {
            Ok(_) => {
                let _ = std::fs::remove_file(&oldp);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn file_exists(file: &str) -> bool {
    notes_dir().join(file).exists()
}

/// 新建便签：文件名带当前毫秒戳，避免重名覆盖
pub fn create_note(title: &str, kind: &str, body: &str) -> std::io::Result<Note> {
    ensure_dirs()?;
    let now = util::now_ms();
    let file = util::make_filename(title, kind, now);
    let mut n = Note::new(title, kind, &file);
    n.created = now;
    n.updated = now;
    write_body(&n, body)?;
    Ok(n)
}

/// 体质：数据目录整体可写性检查
pub fn health() -> Vec<String> {
    let mut v = Vec::new();
    let d = data_dir();
    if ensure_dirs().is_err() {
        v.push(format!("无法创建数据目录 {}", d.display()));
        return v;
    }
    let probe = d.join(".write-probe");
    if std::fs::write(&probe, "ok").is_err() {
        v.push(format!("数据目录不可写 {}", d.display()));
    } else {
        let _ = std::fs::remove_file(&probe);
    }
    for n in &load_index().notes {
        if !n.deleted {
            let p = note_path(n);
            if !p.exists() {
                v.push(format!("正文文件缺失 {}", n.file));
            }
        }
    }
    v
}

pub fn export_to(out: &Path) -> Result<(), String> {
    let idx = load_index();
    // 单文件备份：索引 + 全部正文
    #[derive(serde::Serialize)]
    struct BackupNote {
        title: String,
        kind: String,
        tags: Vec<String>,
        color: i32,
        body: String,
        updated: i64,
    }
    #[derive(serde::Serialize)]
    struct Backup {
        version: u32,
        exported: i64,
        notes: Vec<BackupNote>,
    }
    let notes = idx
        .notes
        .iter()
        .filter(|n| !n.deleted)
        .map(|n| BackupNote {
            title: n.title.clone(),
            kind: n.kind.clone(),
            tags: n.tags.clone(),
            color: n.color,
            body: read_body(n),
            updated: n.updated,
        })
        .collect();
    let b = Backup {
        version: 1,
        exported: util::now_ms(),
        notes,
    };
    std::fs::write(out, serde_json::to_vec_pretty(&b).unwrap_or_default())
        .map_err(|e| e.to_string())
}

pub fn import_from(path: &Path) -> Result<usize, String> {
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
        body: String,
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
    let mut idx = load_index();
    let mut added = 0usize;
    ensure_dirs().map_err(|e| e.to_string())?;
    for n in b.notes {
        let title = if n.title.trim().is_empty() { "导入便签" } else { &n.title };
        match create_note(title, &n.kind, &n.body) {
            Ok(mut note) => {
                note.tags = n.tags.clone();
                note.color = n.color;
                note.updated = if n.updated > 0 { n.updated } else { note.updated };
                idx.notes.push(note);
                added += 1;
            }
            Err(_) => continue,
        }
    }
    save_index(&idx);
    Ok(added)
}