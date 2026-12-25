// 运行期全局状态与业务动作编排
use crate::io;
use crate::storage_models::{Index, Note, Prefs};
use crate::util;
use std::cell::RefCell;

thread_local! {
    static STATE: RefCell<Option<State>> = RefCell::new(None);
}

pub fn install(s: State) {
    STATE.with(|c| *c.borrow_mut() = Some(s));
}

pub fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|c| {
        let mut b = c.borrow_mut();
        f(b.as_mut().expect("state 未安装"))
    })
}

fn file_signature(n: &Note) -> Option<(i64, u64)> {
    let m = std::fs::metadata(io::note_path(n)).ok()?;
    let len = m.len();
    let mtime_ms = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some((mtime_ms, len))
}

pub struct State {
    pub index: Index,
    pub prefs: Prefs,
    /// 已按显示顺序排好的便签（不含已删除）
    pub items: Vec<Note>,
    /// 当前打开编辑的便签 file 名
    pub open_file: Option<String>,
    /// 编辑器当前正文（统一 LF 内部格式）
    pub body: String,
    pub body_dirty: bool,
    /// 当前预览状态：0 编辑，1 预览，2 分栏
    pub preview_mode: u8,
    /// 搜索框普通关键词
    pub filter: String,
    /// 独立标签筛选（与搜索框互不覆盖）
    pub selected_tags: Vec<String>,
    pub tag_match_all: bool,
    /// 回收站视图开关
    pub trash_view: bool,
    pub status: String,
    pub last_saved_ms: i64,
    pub tray_on: bool,
    /// 打开便签时的磁盘签名 (mtime_ms, len)，用于检测外部编辑器修改
    disk_sig: Option<(i64, u64)>,
    /// 最近一次已提交到磁盘的正文，用于区分外部修改
    last_written_body: String,
}

impl State {
    pub fn new(mut index: Index, prefs: Prefs) -> Self {
        let removed = io::purge_expired_trash(&mut index);
        if removed > 0 {
            io::save_index(&index);
        }
        let added = io::collect_unindexed_files(&mut index);
        if added > 0 {
            io::save_index(&index);
        }
        let mut s = Self {
            index,
            prefs,
            items: Vec::new(),
            open_file: None,
            body: String::new(),
            body_dirty: false,
            preview_mode: 0,
            filter: String::new(),
            selected_tags: Vec::new(),
            tag_match_all: true,
            trash_view: false,
            status: "就绪".into(),
            last_saved_ms: 0,
            tray_on: false,
            disk_sig: None,
            last_written_body: String::new(),
        };
        s.rebuild_items();
        s
    }

    pub fn rebuild_items(&mut self) {
        let mut v: Vec<Note> = self
            .index
            .notes
            .iter()
            .filter(|n| !n.deleted)
            .cloned()
            .collect();
        v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated.cmp(&a.updated)));
        self.items = v;
    }

    pub fn note_by_file(&self, file: &str) -> Option<&Note> {
        self.index.notes.iter().find(|n| n.file == file)
    }

    pub fn note_mut_by_file(&mut self, file: &str) -> Option<&mut Note> {
        self.index.notes.iter_mut().find(|n| n.file == file)
    }

    pub fn open_note(&mut self, file: &str) {
        if let Some(n) = self.note_by_file(file).cloned() {
            if n.deleted {
                return;
            }
            match io::read_body_checked(&n) {
                Ok(body) => {
                    self.open_file = Some(file.to_string());
                    self.body = body.clone();
                    self.last_written_body = body;
                    self.body_dirty = false;
                    self.undo_placeholder();
                    self.disk_sig = file_signature(&n);
                    self.status = "就绪".into();
                }
                Err(e) => {
                    self.status = format!("读取失败（未载入，原文件保持不变）: {e}");
                }
            }
        }
    }

    fn undo_placeholder(&mut self) {}

    fn set_saved_status(&mut self, ok: bool) {
        if ok {
            self.last_saved_ms = util::now_ms();
            self.status = format!("已保存 {}", util::format_clock(self.last_saved_ms));
        } else {
            self.status = "写盘失败（原文件与历史备份已保护）".into();
        }
    }

    /// 提交编辑器正文到磁盘（不改文件名；外部修改先备份到历史再写盘，绝不让任何字节无声消失）
    pub fn commit_body(&mut self) -> bool {
        let Some(file) = self.open_file.clone() else {
            return false;
        };
        let Some(note) = self.note_by_file(&file).cloned() else {
            return false;
        };
        if !self.body_dirty {
            return false;
        }
        let body_lf = util::normalize_newlines(&self.body);

        // 外部修改检测：磁盘签名与打开/上次保存时不一致，且磁盘当前正文既不是本地上次写入值也不是本地即将写入值
        let cur_sig = file_signature(&note);
        if cur_sig != self.disk_sig {
            if let Ok(disk_now) = io::read_body_checked(&note) {
                let disk_norm = util::normalize_newlines(&disk_now);
                if disk_norm != self.last_written_body && disk_norm != body_lf {
                    io::save_history_snapshot(&note, &disk_norm, &note.kind);
                }
            }
        }

        let old_disk = io::read_body(&note);
        if old_disk == body_lf {
            // 内容其实与磁盘一致（例如只是换行规范化差异或外部已同步），仅同步状态
            Self::refresh_note_metadata_static(&mut self.index, &file, &body_lf, false);
            self.body = body_lf;
            self.body_dirty = false;
            self.disk_sig = cur_sig;
            io::save_index(&self.index);
            self.set_saved_status(true);
            return true;
        }

        // 先把覆盖前的旧正文写入按便签分目录的历史快照
        io::save_history_snapshot(&note, &old_disk, &note.kind);

        if io::write_body(&note, &body_lf).is_err() {
            self.set_saved_status(false);
            return false;
        }

        self.body = body_lf.clone();
        self.body_dirty = false;
        self.last_written_body = body_lf.clone();
        Self::refresh_note_metadata_static(&mut self.index, &file, &body_lf, true);
        io::save_index(&self.index);
        self.disk_sig = file_signature(&note).or_else(|| {
            self.note_by_file(&file).and_then(file_signature)
        });
        self.rebuild_items();
        self.set_saved_status(true);
        true
    }

    fn refresh_note_metadata_static(index: &mut Index, file: &str, body_lf: &str, update_time: bool) {
        let t = util::derive_title(body_lf);
        if let Some(n) = index.notes.iter_mut().find(|n| n.file == file) {
            n.title = t;
            n.tags = if n.kind == "md" { util::parse_tags_from_body(body_lf) } else { Vec::new() };
            if update_time {
                n.updated = util::now_ms();
            }
        }
    }

    pub fn sync_note_meta_from_disk(&mut self, file: &str) {
        let maybe_body = self.note_by_file(file).cloned().and_then(|n| io::read_body_checked(&n).ok());
        if let Some(body) = maybe_body {
            Self::refresh_note_metadata_static(&mut self.index, file, &body, false);
        }
        io::save_index(&self.index);
        self.rebuild_items();
    }

    /// 外部修改巡检（定时器调用）：返回 (是否已从磁盘重载, 可选提示消息)
    pub fn poll_external_changes(&mut self) -> (bool, Option<String>) {
        let Some(file) = self.open_file.clone() else {
            return (false, None);
        };
        let Some(note) = self.note_by_file(&file).cloned() else {
            return (false, None);
        };
        if note.deleted {
            return (false, None);
        }
        let cur_sig = file_signature(&note);
        if cur_sig == self.disk_sig {
            return (false, None);
        }
        let Ok(disk_body) = io::read_body_checked(&note) else {
            return (false, None);
        };
        let norm = util::normalize_newlines(&disk_body);
        if norm == self.last_written_body {
            self.disk_sig = cur_sig;
            return (false, None);
        }
        if self.body_dirty {
            return (false, Some("磁盘文件已被外部修改（保存时将自动备份外部版本）".into()));
        }
        self.open_note(&file);
        (true, Some("已从磁盘同步外部最新修改".into()))
    }

    pub fn new_note(&mut self, kind: &str) -> Option<String> {
        let template = if kind == "txt" { "" } else { "" };
        let n = io::create_note("未命名便签", kind, template).ok()?;
        self.index.notes.push(n.clone());
        self.rebuild_items();
        self.trash_view = false;
        self.open_note(&n.file);
        io::save_index(&self.index);
        Some(n.file)
    }

    /// 软删除当前便签（正文移入回收站，可恢复/可撤销）
    pub fn delete_by_file(&mut self, file: &str) -> Option<String> {
        if let Some(n) = self.note_by_file(file) {
            if !n.deleted {
                let _ = io::move_note_to_trash(n);
            }
        }
        let now = util::now_ms();
        if let Some(n) = self.note_mut_by_file(file) {
            n.deleted = true;
            n.deleted_at = now;
        }
        if self.open_file.as_deref() == Some(file) {
            self.open_file = None;
            self.body.clear();
            self.last_written_body.clear();
            self.body_dirty = false;
            self.disk_sig = None;
            self.preview_mode = 0;
        }
        self.rebuild_items();
        io::save_index(&self.index);
        self.status = "已移入回收站（可从回收站恢复）".into();
        Some(file.to_string())
    }

    pub fn restore_note(&mut self, file: &str) -> bool {
        let Some(n) = self.note_by_file(file).cloned() else {
            return false;
        };
        if io::restore_note_from_trash(&n).is_err() {
            self.status = "恢复失败：无法写回文件".into();
            return false;
        }
        if let Some(m) = self.note_mut_by_file(file) {
            m.deleted = false;
            m.deleted_at = 0;
            if n.kind == "md" {
                let body = io::read_body(&n);
                m.tags = crate::util::parse_tags_from_body(&body);
                m.title = crate::util::derive_title(&body);
            }
        }
        self.rebuild_items();
        crate::io::save_index(&self.index);
        self.status = "已从回收站恢复".into();
        true
    }

    pub fn purge_trash_item(&mut self, file: &str) {
        if let Some(n) = self.note_by_file(file).cloned() {
            io::purge_note(&n);
        }
        self.index.notes.retain(|n| n.file != file);
        io::save_index(&self.index);
        self.status = "已永久删除".into();
    }

    pub fn restore_tag_from_note(&mut self, file: &str, tag: &str) {
        let Some(n) = self.note_by_file(file).cloned() else {
            return;
        };
        let Ok(mut body) = io::read_body_checked(&n) else {
            return;
        };
        // 在正文里去掉对应的 #tag token
        let target = format!("#{tag}");
        let mut new_lines = Vec::new();
        let mut in_code = false;
        for line in body.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_code = !in_code;
            }
            if in_code {
                new_lines.push(line.to_string());
                continue;
            }
            let parts: Vec<&str> = line
                .split_whitespace()
                .filter(|p| {
                    let c = p.trim_end_matches(|c: char| {
                        matches!(c, ',' | '.' | '，' | '。' | '、' | '!' | '！' | ';' | '；')
                    });
                    c != target.as_str()
                })
                .collect();
            new_lines.push(parts.join(" "));
        }
        body = new_lines.join("\n").trim_start().to_string();
        let is_open = self.open_file.as_deref() == Some(file);
        if is_open && self.body_dirty {
            let _ = self.commit_body();
        }
        let Ok(cur_disk) = io::read_body_checked(&n) else {
            return;
        };
        io::save_history_snapshot(&n, &cur_disk, &n.kind);
        if io::write_body(&n, &body).is_ok() {
            self.sync_note_meta_from_disk(file);
            if is_open {
                if let Some(nn) = self.note_by_file(file).cloned() {
                    self.body = body.clone();
                    self.last_written_body = body;
                    self.disk_sig = file_signature(&nn);
                    self.body_dirty = false;
                }
            }
            if !self.index.notes.iter().any(|x| !x.deleted && x.tags.iter().any(|t| t == tag)) {
                self.selected_tags.retain(|t| t != tag);
            }
            self.status = format!("已移除标签 #{tag}");
        }
    }

    /// 重命名：修改元数据标题，同时同步正文首行文字但保留该行上的 #标签，永不改物理文件名
    pub fn rename_by_file(&mut self, file: &str, new_title: &str) -> bool {
        let t = new_title
            .trim()
            .trim_matches(|c| c == '\r' || c == '\n')
            .chars()
            .take(60)
            .collect::<String>();
        if t.is_empty() {
            return false;
        }
        let Some(note) = self.note_by_file(file).cloned() else {
            return false;
        };
        if note.deleted {
            return false;
        }
        let old_disk = io::read_body(&note);
        let base_body = if self.open_file.as_deref() == Some(file) {
            self.body.clone()
        } else {
            old_disk.clone()
        };
        if old_disk != base_body {
            io::save_history_snapshot(&note, &old_disk, &note.kind);
        }
        let final_body = replace_first_line(&base_body, &t, note.kind == "md");
        if io::write_body(&note, &final_body).is_err() {
            self.set_saved_status(false);
            return false;
        }
        let tags = if note.kind == "md" {
            util::parse_tags_from_body(&final_body)
        } else {
            Vec::new()
        };
        let now = util::now_ms();
        if let Some(n) = self.note_mut_by_file(file) {
            n.title = t.clone();
            n.tags = tags;
            n.updated = now;
        }
        io::save_index(&self.index);
        self.rebuild_items();
        self.sync_open_editor_after_meta_write(file, &final_body);
        self.status = "已重命名".into();
        true
    }

    fn sync_open_editor_after_meta_write(&mut self, file: &str, new_body: &str) {
        if self.open_file.as_deref() == Some(file) {
            self.body = new_body.to_string();
            self.last_written_body = new_body.to_string();
            self.body_dirty = false;
            self.disk_sig = self.note_by_file(file).and_then(file_signature);
        }
    }

    pub fn set_color_for_file(&mut self, file: &str, color: i32) {
        if let Some(n) = self.note_mut_by_file(file) {
            n.color = color.clamp(-1, 5);
        }
        io::save_index(&self.index);
        self.rebuild_items();
    }

    pub fn toggle_pin_for_file(&mut self, file: &str) {
        if let Some(n) = self.note_mut_by_file(file) {
            n.pinned = !n.pinned;
        }
        self.rebuild_items();
        io::save_index(&self.index);
    }

    pub fn visible(&self) -> Vec<Note> {
        if self.trash_view {
            let q = self.filter.trim().to_lowercase();
            let mut v: Vec<Note> = self
                .index
                .notes
                .iter()
                .filter(|n| n.deleted)
                .filter(|n| {
                    if q.is_empty() {
                        return true;
                    }
                    q.split_whitespace().all(|kw| {
                        n.title.to_lowercase().contains(kw)
                    })
                })
                .cloned()
                .collect();
            v.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
            return v;
        }

        let q = self.filter.trim().to_lowercase();
        self.items
            .iter()
            .filter(|n| {
                if !self.selected_tags.is_empty() {
                    if self.tag_match_all {
                        if !self.selected_tags.iter().all(|tag| n.tags.iter().any(|t| t == tag)) {
                            return false;
                        }
                    } else if !self.selected_tags.iter().any(|tag| n.tags.iter().any(|t| t == tag)) {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                let hay_title = n.title.to_lowercase();
                let hay_tags: Vec<String> = n.tags.iter().map(|t| t.to_lowercase()).collect();
                let body_lf = io::read_body(n).to_lowercase();
                // 支持空格分隔多个关键词（AND）
                for kw in q.split_whitespace() {
                    let matched = if let Some(rest) = kw.strip_prefix('#') {
                        !rest.is_empty() && hay_tags.iter().any(|t| t.contains(rest))
                    } else {
                        hay_title.contains(kw)
                            || hay_tags.iter().any(|t| t.contains(kw))
                            || body_lf.contains(kw)
                    };
                    if !matched {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect()
    }

    pub fn all_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = Vec::new();
        for n in &self.items {
            for t in &n.tags {
                if !tags.contains(t) {
                    tags.push(t.clone());
                }
            }
        }
        tags.sort();
        tags
    }

    /// 标签面板统一数据源：所有标签及非删除便签中的计数（绘制与点击共用此顺序）
    pub fn tag_counts(&self) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = Vec::new();
        for t in self.all_tags() {
            let c = self.items.iter().filter(|n| n.tags.contains(&t)).count();
            v.push((t, c));
        }
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    }

    pub fn toggle_tag_filter(&mut self, tag: &str) {
        if let Some(pos) = self.selected_tags.iter().position(|t| t == tag) {
            self.selected_tags.remove(pos);
        } else {
            self.selected_tags.push(tag.to_string());
            self.trash_view = false;
        }
    }

    pub fn clear_all_tags_filter(&mut self) {
        self.selected_tags.clear();
    }

    pub fn prefs_tag_match_all(&self) -> bool {
        self.tag_match_all
    }


    pub fn save_prefs(&self) {
        io::save_prefs(&self.prefs);
    }

    pub fn current_note_is_md(&self) -> bool {
        self.open_file
            .as_ref()
            .and_then(|f| self.note_by_file(f))
            .map(|n| n.kind == "md" && !n.deleted)
            .unwrap_or(false)
    }
}

fn replace_first_line(body: &str, new_title: &str, is_md: bool) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let mut first_idx: Option<usize> = None;
    for (i, l) in lines.iter().enumerate() {
        if !l.trim().is_empty() {
            first_idx = Some(i);
            break;
        }
    }
    let new_first = if is_md {
        // 保留原首行中的 #标签
        let mut tags_part = String::new();
        if let Some(idx) = first_idx {
            for t in util::parse_tags(lines[idx]) {
                tags_part.push_str(&format!(" #{t}"));
            }
        }
        format!("# {new_title}{tags_part}")
    } else {
        new_title.to_string()
    };
    match first_idx {
        Some(idx) => {
            let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
            for (i, l) in lines.iter().enumerate() {
                if i == idx {
                    out.push(new_first.clone());
                } else {
                    out.push(l.to_string());
                }
            }
            let joined = out.join("\n");
            if body.ends_with('\n') && !joined.is_empty() {
                format!("{joined}\n")
            } else {
                joined
            }
        }
        None => {
            if is_md {
                format!("# {new_title}")
            } else {
                new_title.to_string()
            }
        }
    }
}
