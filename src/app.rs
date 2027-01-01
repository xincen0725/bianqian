// 运行期全局状态与业务动作编排
use crate::io;
use crate::storage_models::{Index, Note, Prefs};
use crate::util;
use std::cell::RefCell;

thread_local! {
    static STATE: RefCell<Option<State>> = RefCell::new(None);
    /// 进入 app::with 的嵌套深度，仅用于在调试构建里早发现重入（release 下无副作用）
    static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub fn install(s: State) {
    STATE.with(|c| *c.borrow_mut() = Some(s));
}

/// 取全局状态。**绝不允许在闭包内部再次调用 app::with**（RefCell 会二次可变借用直接 panic，
/// 而 release 配 panic=abort 会当场终止进程）。需要嵌套取值的场景请先在闭包外取好值再进闭包。
pub fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    DEPTH.with(|d| d.set(d.get() + 1));
    let r = STATE.with(|c| match c.try_borrow_mut() {
        Ok(mut b) => f(b.as_mut().expect("state 未安装")),
        Err(_) => {
            debug_assert!(false, "app::with 发生嵌套可变借用：请在闭包外先取值");
            panic!("app::with 嵌套借用");
        }
    });
    DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    r
}

/// 只读访问：与 with 的区别是绝不产生可变借用，可在其它只读闭包内部安全嵌套调用。
pub fn peek<T>(f: impl FnOnce(&State) -> T) -> T {
    STATE.with(|c| {
        let b = c.borrow();
        f(b.as_ref().expect("state 未安装"))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitOutcome {
    /// 没有待保存内容
    Nothing,
    /// 已成功写盘
    Saved,
    /// 写盘失败（原文件与历史备份已保护，正文仍在内存）
    Failed,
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
    /// 提醒锚点（相对时间首次登记的毫秒时间），跨重启保持
    pub reminders: crate::remind::ReminderState,
    /// 桌面贴纸编辑区自上次保存以来是否有用户输入（由 sticker 模块在保存前写入）
    pub sticker_dirty: bool,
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
            reminders: crate::remind::ReminderState::load(),
            sticker_dirty: false,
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

    /// 打开便签。已打开同一条时不重复读盘，避免把编辑器缓冲覆盖掉。
    pub fn open_note(&mut self, file: &str) -> bool {
        if self.open_file.as_deref() == Some(file) && !self.trash_view {
            return true;
        }
        let Some(n) = self.note_by_file(file).cloned() else {
            return false;
        };
        if n.deleted {
            return false;
        }
        match io::read_body_checked(&n) {
            Ok(body) => {
                self.open_file = Some(file.to_string());
                self.body = body.clone();
                self.last_written_body = body;
                self.body_dirty = false;
                self.disk_sig = file_signature(&n);
                if self.status.starts_with("读取失败") {
                    self.status = "就绪".into();
                }
                let was_unread = self.note_mut_by_file(file).map(|m| m.rm_unread).unwrap_or(false);
                if was_unread {
                    if let Some(m) = self.note_mut_by_file(file) {
                        m.rm_unread = false;
                    }
                    io::save_index(&self.index);
                    self.rebuild_items();
                }
                true
            }
            Err(e) => {
                self.status = format!("读取失败（未载入，原文件保持不变）: {e}");
                false
            }
        }
    }

    fn set_saved_status(&mut self, ok: bool) {
        if ok {
            self.last_saved_ms = util::now_ms();
            self.status = format!("已保存 {}", util::format_clock(self.last_saved_ms));
        } else {
            self.status = "写盘失败（原文件与历史备份已保护，正文仍在编辑器中）".into();
        }
    }

    /// 提交编辑器正文到磁盘（不改文件名；外部修改先备份到历史再写盘，绝不让任何字节无声消失）
    pub fn commit_body(&mut self) -> CommitOutcome {
        let Some(file) = self.open_file.clone() else {
            return CommitOutcome::Nothing;
        };
        let Some(note) = self.note_by_file(&file).cloned() else {
            return CommitOutcome::Nothing;
        };
        if note.deleted {
            return CommitOutcome::Nothing;
        }
        if !self.body_dirty {
            return CommitOutcome::Nothing;
        }
        let body_lf = util::normalize_newlines(&self.body);
        let now = util::now_ms();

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
            self.body = body_lf.clone();
            self.body_dirty = false;
            self.disk_sig = cur_sig;
            self.after_body_saved(&file, &body_lf, now);
            io::save_index(&self.index);
            self.set_saved_status(true);
            return CommitOutcome::Saved;
        }

        // 先把覆盖前的旧正文写入按便签分目录的历史快照
        io::save_history_snapshot(&note, &old_disk, &note.kind);

        if io::write_body(&note, &body_lf).is_err() {
            self.set_saved_status(false);
            return CommitOutcome::Failed;
        }

        self.body = body_lf.clone();
        self.body_dirty = false;
        self.last_written_body = body_lf.clone();
        Self::refresh_note_metadata_static(&mut self.index, &file, &body_lf, true);
        self.after_body_saved(&file, &body_lf, now);
        io::save_index(&self.index);
        self.disk_sig = file_signature(&note).or_else(|| self.note_by_file(&file).and_then(file_signature));
        self.rebuild_items();
        self.set_saved_status(true);
        CommitOutcome::Saved
    }

    /// 正文写盘后同步提醒锚点；提醒已被删掉的便签同时清掉未读标记。
    fn after_body_saved(&mut self, file: &str, body: &str, now: i64) {
        let changed = self.reminders.sync_after_save(file, body, now);
        if changed {
            self.reminders.save();
        }
        if crate::remind::primary(body).is_none() {
            if let Some(n) = self.note_mut_by_file(file) {
                if n.rm_unread {
                    n.rm_unread = false;
                }
            }
        }
    }

    /// 上下文切换门禁：只有在「没有待保存内容」或「已成功写盘」时才允许继续。
    /// 返回 Err(原因) 时调用方必须放弃本次切换（换便签 / 改筛选 / 关闭窗口）。
    pub fn prepare_switch(&mut self) -> Result<(), String> {
        match self.commit_body() {
            CommitOutcome::Failed => {
                self.status = "保存失败：已取消本次切换，未保存内容仍在编辑器里".into();
                Err(self.status.clone())
            }
            _ => Ok(()),
        }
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

    /// 强制从磁盘重读指定便签的正文并替换当前编辑缓冲。
    /// 与 open_note 不同：即使该便签已经是「当前打开」的也会真正读盘，
    /// 用于外部修改同步、历史版本覆盖当前便签等「磁盘已变、内存必须跟着变」的场景。
    pub fn reload_open_note_from_disk(&mut self, file: &str) -> bool {
        let Some(n) = self.note_by_file(file).cloned() else {
            return false;
        };
        if n.deleted {
            return false;
        }
        match io::read_body_checked(&n) {
            Ok(body) => {
                self.open_file = Some(file.to_string());
                self.body = body.clone();
                self.last_written_body = body;
                self.body_dirty = false;
                self.disk_sig = file_signature(&n);
                true
            }
            Err(e) => {
                self.status = format!("读取失败（未载入，原文件保持不变）: {e}");
                false
            }
        }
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
            return (false, Some("磁盘文件已被外部修改：保存时会先把外部版本留档，不会静默覆盖".into()));
        }
        if self.reload_open_note_from_disk(&file) {
            (true, Some("已从磁盘同步外部最新修改".into()))
        } else {
            (false, None)
        }
    }

    pub fn new_note(&mut self, kind: &str) -> Option<String> {
        let n = io::create_note("未命名便签", kind, "").ok()?;
        self.index.notes.push(n.clone());
        self.rebuild_items();
        self.trash_view = false;
        self.open_note(&n.file);
        io::save_index(&self.index);
        Some(n.file)
    }

    /// 软删除：先把正文移入回收站，**只有移动成功才**把索引标记为已删除。
    /// 移动失败时保留原状态并返回错误，避免索引与文件状态分裂。
    pub fn delete_by_file(&mut self, file: &str) -> Result<(), String> {
        let Some(n) = self.note_by_file(file).cloned() else {
            return Err("便签不存在".into());
        };
        if n.deleted {
            return Err("该便签已在回收站".into());
        }
        if let Err(e) = io::move_note_to_trash(&n) {
            let msg = format!("移入回收站失败：{e}（正文原样保留在 notes\\ 里）");
            self.status = msg.clone();
            return Err(msg);
        }
        let now = util::now_ms();
        if let Some(m) = self.note_mut_by_file(file) {
            m.deleted = true;
            m.deleted_at = now;
            m.rm_unread = false;
        }
        if self.reminders.prune_file(file) {
            self.reminders.save();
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
        Ok(())
    }

    /// 从回收站恢复：只有正文确实回到 notes\ 时才翻转索引
    pub fn restore_note(&mut self, file: &str) -> Result<(), String> {
        let Some(n) = self.note_by_file(file).cloned() else {
            return Err("便签不存在".into());
        };
        if !n.deleted {
            return Err("该便签不在回收站".into());
        }
        match io::restore_note_from_trash(&n) {
            Ok(outcome) => {
                if let Some(m) = self.note_mut_by_file(file) {
                    m.deleted = false;
                    m.deleted_at = 0;
                    if n.kind == "md" {
                        let body = io::read_body(&n);
                        m.tags = util::parse_tags_from_body(&body);
                        m.title = util::derive_title(&body);
                    }
                    m.updated = util::now_ms();
                }
                self.rebuild_items();
                io::save_index(&self.index);
                self.status = match outcome {
                    io::RestoreOutcome::Moved => "已从回收站恢复".into(),
                    io::RestoreOutcome::AlreadySame => "已恢复（notes\\ 已有内容一致的正文，回收站副本已清理）".into(),
                    io::RestoreOutcome::RebuiltFromHistory => "回收站正文已丢失，已用最近历史快照恢复".into(),
                };
                Ok(())
            }
            Err(e) => {
                self.status = format!("恢复失败：{e}");
                Err(self.status.clone())
            }
        }
    }

    pub fn purge_trash_item(&mut self, file: &str) -> Result<(), String> {
        let Some(n) = self.note_by_file(file).cloned() else {
            return Err("便签不存在".into());
        };
        if !io::purge_note(&n) {
            let msg = "删除未完成：正文不在回收站（只存在于 notes\\ 里），已保留文件，未删除索引".to_string();
            self.status = msg.clone();
            return Err(msg);
        }
        self.index.notes.retain(|x| x.file != file);
        if self.reminders.prune_file(file) {
            self.reminders.save();
        }
        io::save_index(&self.index);
        self.status = "已永久删除".into();
        Ok(())
    }

    /// 精确移除一条便签正文里的某个 `#tag` token（保留缩进、行内空格与列表对齐），
    /// 写盘前**无条件**留历史快照。
    pub fn remove_tag_from_note(&mut self, file: &str, tag: &str) -> Result<(), String> {
        self.remove_tags_from_note(file, &[tag.to_string()])
    }

    pub fn remove_tags_from_note(&mut self, file: &str, tags: &[String]) -> Result<(), String> {
        if tags.is_empty() {
            return Ok(());
        }
        let Some(n) = self.note_by_file(file).cloned() else {
            return Err("便签不存在".into());
        };
        let is_open = self.open_file.as_deref() == Some(file) && self.body_dirty;
        if is_open {
            // 先把编辑器里未保存的内容落盘，否则下面读到的磁盘版本会把它覆盖掉
            if self.commit_body() == CommitOutcome::Failed {
                return Err("当前便签有未保存内容且写盘失败，已取消移除标签".into());
            }
        }
        let cur_disk = match io::read_body_checked(&n) {
            Ok(b) => b,
            Err(e) => return Err(format!("读取正文失败: {e}")),
        };
        let (body, changed) = util::remove_tags_tokens(&cur_disk, tags);
        if !changed {
            return Ok(());
        }
        io::save_history_snapshot(&n, &cur_disk, &n.kind);
        if let Err(e) = io::write_body(&n, &body) {
            return Err(format!("写盘失败: {e}"));
        }
        self.sync_note_meta_from_disk(file);
        if self.open_file.as_deref() == Some(file) {
            if let Some(nn) = self.note_by_file(file).cloned() {
                self.body = body.clone();
                self.last_written_body = body;
                self.disk_sig = file_signature(&nn);
                self.body_dirty = false;
            }
        }
        for t in tags {
            if !self.index.notes.iter().any(|x| !x.deleted && x.tags.iter().any(|y| y == t)) {
                self.selected_tags.retain(|x| x != t);
            }
        }
        Ok(())
    }

    /// 重命名：修改元数据标题，同时同步正文首行文字但保留该行上的 #标签，永不改物理文件名。
    /// 首行不是 `# ` 标题（md）时只在顶部插入标题行，不覆盖原有正文；
    /// 写盘前**无条件**留历史快照（与最近一版相同则内部自动去重）。
    pub fn rename_by_file(&mut self, file: &str, new_title: &str) -> Result<(), String> {
        let t = new_title
            .trim()
            .trim_matches(|c| c == '\r' || c == '\n')
            .chars()
            .take(60)
            .collect::<String>();
        if t.is_empty() {
            return Err("标题不能为空".into());
        }
        let Some(note) = self.note_by_file(file).cloned() else {
            return Err("便签不存在".into());
        };
        if note.deleted {
            return Err("回收站里的便签不能重命名".into());
        }
        let is_open = self.open_file.as_deref() == Some(file);
        if is_open && self.body_dirty {
            if self.commit_body() == CommitOutcome::Failed {
                return Err("当前便签有未保存内容且写盘失败，已取消重命名".into());
            }
        }
        let old_disk = io::read_body(&note);
        let base_body = if is_open && !self.body_dirty { self.body.clone() } else { old_disk.clone() };
        // 无条件留档：重命名会改正文首行，必须保证可回退
        io::save_history_snapshot(&note, &old_disk, &note.kind);
        let final_body = replace_title_line(&base_body, &t, note.kind == "md");
        if final_body == base_body {
            return Err("标题与原首行一致，无需修改".into());
        }
        if let Err(e) = io::write_body(&note, &final_body) {
            self.set_saved_status(false);
            return Err(format!("写盘失败: {e}"));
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
            n.custom_title = true;
        }
        io::save_index(&self.index);
        self.rebuild_items();
        self.sync_open_editor_after_meta_write(file, &final_body);
        self.status = "已重命名".into();
        Ok(())
    }

    fn sync_open_editor_after_meta_write(&mut self, file: &str, new_body: &str) {
        if self.open_file.as_deref() == Some(file) {
            self.body = new_body.to_string();
            self.last_written_body = new_body.to_string();
            self.body_dirty = false;
            self.disk_sig = self.note_by_file(file).and_then(file_signature);
        }
    }

    /// 桌面贴纸保存正文：与主窗口保存走同一套留档/元数据/提醒同步规则。
    /// 返回 Ok(true) 表示写入了新正文，Ok(false) 表示与磁盘一致（无需写盘）；Err 时保留内存与磁盘现状。
    pub fn apply_sticker_body(&mut self, file: &str, body: &str) -> Result<bool, String> {
        let Some(n) = self.note_by_file(file).cloned() else {
            return Err("便签已不存在".into());
        };
        if n.deleted {
            return Ok(false);
        }
        let open_main = self.open_file.as_deref() == Some(file) && !self.trash_view;
        let disk_now = io::read_body(&n);
        if disk_now == body {
            if open_main {
                self.body = body.to_string();
                self.last_written_body = body.to_string();
                self.body_dirty = false;
            }
            return Ok(false);
        }
        if !self.sticker_dirty {
            // 贴纸没有改动：磁盘变化来自主窗口或外部编辑器，不能把贴纸里的旧文本写回去
            return Ok(false);
        }
        // 覆盖前先把磁盘上的旧版本留档；若主窗口里同一便签还有未落盘的输入，也先存一份，绝不让它无声消失
        io::save_history_snapshot(&n, &disk_now, &n.kind);
        if open_main && self.body_dirty && self.body != body {
            io::save_history_snapshot(&n, &self.body, &n.kind);
        }
        if let Err(e) = io::write_body(&n, body) {
            self.status = format!("贴纸保存失败：{e}");
            return Err(self.status.clone());
        }
        let now = util::now_ms();
        if let Some(m) = self.note_mut_by_file(file) {
            m.title = util::derive_title(body);
            m.tags = if m.kind == "md" { util::parse_tags_from_body(body) } else { Vec::new() };
            m.updated = now;
            m.rm_unread = false;
        }
        self.reminders.sync_after_save(file, body, now);
        self.reminders.save();
        self.rebuild_items();
        io::save_index(&self.index);
        if open_main {
            self.body = body.to_string();
            self.last_written_body = body.to_string();
            self.body_dirty = false;
            self.disk_sig = self.note_by_file(file).and_then(file_signature);
        }
        Ok(true)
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
            n.updated = util::now_ms();
        }
        self.rebuild_items();
        io::save_index(&self.index);
    }

    /// 编辑过程中即时登记相对/钟点/每日提醒的起始时刻，避免自动保存还没发生就错过 `+N秒` 的起点。
    pub fn anchor_relative_reminders(&mut self, file: &str, body: &str, now: i64) -> bool {
        let mut changed = false;
        for m in crate::remind::parse_metas(body) {
            if !matches!(m.when, crate::remind::When::At(_)) && self.reminders.anchor(file, &m).is_none() {
                self.reminders.register(file, &m, now);
                changed = true;
            }
        }
        if changed {
            self.reminders.save();
        }
        changed
    }

    /// 设置（Some）或清除（None）一条便签的提醒：改写正文里的 `@提醒` 行，写盘前先留历史快照。
    pub fn set_reminder_for_file(&mut self, file: &str, meta: Option<&crate::remind::Meta>) -> Result<(), String> {
        let Some(n) = self.note_by_file(file).cloned() else {
            return Err("便签不存在".into());
        };
        if n.deleted {
            return Err("回收站里的便签不能设置提醒".into());
        }
        let is_open = self.open_file.as_deref() == Some(file);
        if is_open && self.body_dirty {
            if self.commit_body() == CommitOutcome::Failed {
                return Err("当前便签有未保存内容且写盘失败，已取消修改提醒".into());
            }
        }
        let old = if is_open {
            self.body.clone()
        } else {
            io::read_body_checked(&n).map_err(|e| format!("读取正文失败: {e}"))?
        };
        let new_body = match meta {
            Some(m) => crate::remind::set_reminder(&old, m),
            None => match crate::remind::clear_reminder(&old) {
                Some(b) => b,
                None => return Ok(()),
            },
        };
        self.replace_note_body(&n, &old, &new_body, is_open)
    }

    /// 从弹窗「稍后提醒」：在正文末尾追加一条新的绝对时间提醒，不动已有提醒行。
    pub fn snooze_reminder(&mut self, file: &str, text: &str, until: i64) -> bool {
        let Some(n) = self.note_by_file(file).cloned() else { return false };
        if n.deleted {
            return false;
        }
        let is_open = self.open_file.as_deref() == Some(file);
        if is_open && self.body_dirty {
            if self.commit_body() == CommitOutcome::Failed {
                return false;
            }
        }
        let old = if is_open { self.body.clone() } else { io::read_body(&n) };
        let meta = crate::remind::Meta {
            when: crate::remind::When::At(until),
            text: text.trim().chars().take(80).collect(),
        };
        let new_body = crate::remind::append_line(&old, &meta);
        self.replace_note_body(&n, &old, &new_body, is_open).is_ok()
    }

    fn replace_note_body(&mut self, n: &Note, old: &str, new_body: &str, is_open: bool) -> Result<(), String> {
        if new_body == old {
            return Ok(());
        }
        let file = n.file.clone();
        io::save_history_snapshot(n, old, &n.kind);
        if let Err(e) = io::write_body(n, new_body) {
            return Err(format!("写盘失败: {e}"));
        }
        let now = util::now_ms();
        Self::refresh_note_metadata_static(&mut self.index, &file, new_body, true);
        if let Some(m) = self.note_mut_by_file(&file) {
            m.rm_unread = false;
            m.updated = now;
        }
        self.reminders.sync_after_save(&file, new_body, now);
        self.reminders.save();
        io::save_index(&self.index);
        if is_open {
            self.sync_open_editor_after_meta_write(&file, new_body);
        }
        self.rebuild_items();
        Ok(())
    }

    /// 扫描全部未删除便签，返回本次到点的提醒；绝对时间提醒触发后从正文移除，
    /// 每日提醒保留正文只推进去重水位。第二个返回值表示是否有提醒因写盘失败未能触发。
    pub fn fire_due_reminders(&mut self, now: i64) -> (Vec<crate::remind::Due>, bool) {
        use crate::remind::{self, When};
        let notes: Vec<Note> = self.index.notes.iter().filter(|n| !n.deleted).cloned().collect();
        let mut found: Vec<(crate::remind::Due, crate::remind::Meta)> = Vec::new();
        let mut state_changed = false;
        for n in &notes {
            let body = if self.open_file.as_deref() == Some(n.file.as_str()) {
                self.body.clone()
            } else {
                io::read_body(n)
            };
            let metas = remind::parse_metas(&body);
            if metas.is_empty() {
                continue;
            }
            for m in &metas {
                // 先登记锚点（相对/钟点/每日提醒首次出现时刻），再判断是否到点
                if !matches!(m.when, When::At(_)) && self.reminders.anchor(&n.file, m).is_none() {
                    self.reminders.register(&n.file, m, now);
                    state_changed = true;
                }
            }
            for m in &metas {
                if let Some(occ) = self.reminders.due_occurrence(&n.file, m, now) {
                    found.push((
                        remind::Due {
                            file: n.file.clone(),
                            title: n.title.clone(),
                            occ_ms: occ,
                            text: m.text.clone(),
                        },
                        m.clone(),
                    ));
                }
            }
        }
        let mut out = Vec::new();
        let mut write_failed = false;
        for (d, meta) in found {
            let Some(n) = self.note_by_file(&d.file).cloned() else { continue };
            if n.deleted {
                continue;
            }
            let is_open = self.open_file.as_deref() == Some(d.file.as_str());
            let orig = if is_open { self.body.clone() } else { io::read_body(&n) };
            let new_body = remind::remove_occurrence(&orig, &meta.when);
            if new_body != orig {
                io::save_history_snapshot(&n, &orig, &n.kind);
                if io::write_body(&n, &new_body).is_err() {
                    self.status = format!("提醒已到点，但写回便签失败：{}", d.title);
                    write_failed = true;
                    continue;
                }
            }
            self.reminders.mark_fired(&d.file, &meta, d.occ_ms, now);
            state_changed = true;
            if let Some(nm) = self.note_mut_by_file(&d.file) {
                nm.rm_unread = !is_open;
                if n.kind == "md" {
                    nm.tags = util::parse_tags_from_body(&new_body);
                }
            }
            self.reminders.sync_after_save(&d.file, &new_body, now);
            if is_open {
                self.body = new_body.clone();
                self.last_written_body = new_body.clone();
                self.body_dirty = false;
                self.disk_sig = self.note_by_file(&d.file).and_then(file_signature);
            }
            out.push(d);
        }
        if !out.is_empty() {
            self.rebuild_items();
            io::save_index(&self.index);
        }
        if state_changed {
            self.reminders.save();
        }
        (out, write_failed)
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
                    q.split_whitespace().all(|kw| n.title.to_lowercase().contains(kw))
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

    /// 当前可导出的正文：优先内存里尚未写盘的编辑器内容
    pub fn export_mem_body(&self) -> Option<(&str, &str)> {
        if self.trash_view {
            return None;
        }
        self.open_file.as_deref().map(|f| (f, self.body.as_str()))
    }
}

/// 重命名时替换标题行：
/// - md 且首个非空行本身就是 `# ` ATX 标题 → 原位改标题文字，保留该行已有的 #标签；
/// - 否则（首行是普通正文、空文档、纯文本）→ 只插入/替换标题行，绝不动原有正文。
fn replace_title_line(body: &str, new_title: &str, is_md: bool) -> String {
    let lines: Vec<&str> = body.split('\n').collect();
    let first_idx = lines.iter().position(|l| !l.trim().is_empty());
    let had_trailing_nl = body.ends_with('\n');

    let is_atx_heading = match first_idx {
        Some(i) => {
            let t = lines[i].trim_start();
            let n = t.chars().take_while(|c| *c == '#').count();
            (1..=6).contains(&n) && t[n..].starts_with(' ')
        }
        None => false,
    };

    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    if !is_md {
        // 纯文本：首行即标题，直接替换；空文档则写入标题
        match first_idx {
            Some(idx) => {
                for (i, l) in lines.iter().enumerate() {
                    if i == idx {
                        out.push(new_title.to_string());
                    } else {
                        out.push((*l).to_string());
                    }
                }
            }
            None => out.push(new_title.to_string()),
        }
    } else if is_atx_heading {
        let idx = first_idx.unwrap_or(0);
        let mut tags_part = String::new();
        for t in util::parse_tags(lines[idx]) {
            tags_part.push_str(&format!(" #{t}"));
        }
        let new_first = format!("# {new_title}{tags_part}");
        for (i, l) in lines.iter().enumerate() {
            if i == idx {
                out.push(new_first.clone());
            } else {
                out.push((*l).to_string());
            }
        }
    } else {
        // 首行不是标题：顶部插入标题行，原正文完整保留
        out.push(format!("# {new_title}"));
        if body.trim().is_empty() {
            // 空文档，只留标题
        } else {
            out.push(String::new());
            for l in lines.iter() {
                out.push((*l).to_string());
            }
        }
    }

    // 去掉末尾因为 split 产生的多余空串，再按原文档是否以换行结尾决定收尾
    while out.len() > 1 && out.last().map(|s| s.is_empty()).unwrap_or(false) {
        out.pop();
    }
    let mut joined = out.join("\n");
    if had_trailing_nl && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}
