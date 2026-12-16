// 运行期全局状态与业务动作编排
use crate::io;
use crate::storage_models::{Index, Note, Prefs, TailEntry};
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

pub struct State {
    pub index: Index,
    pub prefs: Prefs,
    /// 已按显示顺序排好的便签（不含已删除）
    pub items: Vec<Note>,
    /// 当前打开编辑的便签 file 名（None = 未打开）
    pub open_file: Option<String>,
    /// 编辑器当前正文（与磁盘的中间态，由脏标记控制落盘）
    pub body: String,
    pub body_dirty: bool,
    /// 预览模式开关
    pub previewing: bool,
    /// 列表过滤关键词
    pub filter: String,
    /// 是否聚焦编辑器
    pub focus_edit: bool,
    /// 状态栏内容
    pub status: String,
    /// 保存前快照（简化撤销）
    pub undo_body: Option<String>,
    /// 托盘已安装
    pub tray_on: bool,
}

impl State {
    pub fn new(index: Index, prefs: Prefs) -> Self {
        let mut s = Self {
            index,
            prefs,
            items: Vec::new(),
            open_file: None,
            body: String::new(),
            body_dirty: false,
            previewing: false,
            filter: String::new(),
            focus_edit: true,
            status: String::new(),
            undo_body: None,
            tray_on: false,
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

    /// 打开便签：正文入内存
    pub fn open_note(&mut self, file: &str) {
        if let Some(n) = self.note_by_file(file).cloned() {
            self.open_file = Some(file.to_string());
            self.body = io::read_body(&n);
            self.body_dirty = false;
            self.previewing = false;
            self.undo_body = None;
        }
    }

    /// 把编辑器内容提交到当前打开的便签（磁盘 + 元数据 + 标题/标签解析）
    /// 返回是否真的写盘
    pub fn commit_body(&mut self) -> bool {
        let Some(file) = self.open_file.clone() else {
            return false;
        };
        let Some(note) = self.note_mut_by_file(&file).cloned() else {
            return false;
        };
        if !self.body_dirty {
            return false;
        }
        let old = io::read_body(&note);
        if old == self.body {
            self.body_dirty = false;
            return false;
        }
        // 历史留档
        let mut hist = io::load_history();
        hist.at.insert(
            note.file.clone(),
            TailEntry {
                kind: note.kind.clone(),
                data: old,
                when: util::now_ms(),
            },
        );
        io::save_history(&hist);

        // 写正文
        if io::write_body(&note, &self.body).is_err() {
            self.status = "写盘失败".into();
            return false;
        }

        // 元数据：标题取第一行非空，首行 #标签 解析入 tags（md）
        let title = util::derive_title(&self.body);
        let tags = if note.kind == "md" {
            let first = self.body.lines().next().unwrap_or("");
            util::parse_tags(first)
        } else {
            Vec::new()
        };
        if let Some(n) = self.note_mut_by_file(&file) {
            n.title = title.clone();
            n.updated = util::now_ms();
            if note.kind == "md" {
                n.tags = tags;
            }
        }

        // 标题变化 → 同步正文文件名（防撞名由 make_filename 时间戳保证）
        let want = util::make_filename(&title, &note.kind, note.created);
        if want != note.file && !io::file_exists(&want) {
            if let Some(n) = self.note_mut_by_file(&file) {
                let _old_file = n.file.clone();
                if io::rename_note(n, &want) {
                    // open_file 跟随新名
                    self.open_file = Some(n.file.clone());
                }
            }
        }
        self.body_dirty = false;
        self.rebuild_items();
        io::save_index(&self.index);
        self.status = "已保存".into();
        true
    }

    pub fn delete_open(&mut self) {
        let Some(file) = self.open_file.clone() else {
            return;
        };
        if let Some(n) = self.note_mut_by_file(&file) {
            n.deleted = true;
        }
        let _ = self.note_by_file(&file).map(|n| io::delete_body(n));
        self.open_file = None;
        self.body.clear();
        self.body_dirty = false;
        self.rebuild_items();
        io::save_index(&self.index);
    }

    /// 新建便签并立即打开
    pub fn new_note(&mut self, kind: &str) -> Option<String> {
        let n = io::create_note("未命名便签", kind, "").ok()?;
        self.index.notes.push(n.clone());
        self.rebuild_items();
        self.open_file = Some(n.file.clone());
        self.body.clear();
        self.body_dirty = false;
        self.previewing = false;
        io::save_index(&self.index);
        Some(n.file)
    }

    /// 重命名（改标题字段与文件名）
    pub fn rename_open(&mut self, new_title: &str) {
        let Some(file) = self.open_file.clone() else {
            return;
        };
        let t = new_title.trim();
        if t.is_empty() {
            return;
        }
        let Some(old) = self.note_by_file(&file).cloned() else {
            return;
        };
        let new_file = util::make_filename(t, &old.kind, old.created);
        io::rename_note(&old, &new_file);
        if let Some(n) = self.note_mut_by_file(&file) {
            n.title = t.to_string();
            n.file = new_file.clone();
            n.updated = util::now_ms();
        }
        self.open_file = Some(new_file);
        self.rebuild_items();
        io::save_index(&self.index);
    }

    pub fn set_tags_extra(&mut self, tags: Vec<String>) {
        let Some(file) = self.open_file.clone() else {
            return;
        };
        if let Some(n) = self.note_mut_by_file(&file) {
            n.tags = tags;
            n.updated = util::now_ms();
        }
        io::save_index(&self.index);
    }

    pub fn set_color(&mut self, color: i32) {
        let Some(file) = self.open_file.clone() else {
            return;
        };
        if let Some(n) = self.note_mut_by_file(&file) {
            n.color = color;
            n.updated = util::now_ms();
        }
        io::save_index(&self.index);
    }

    pub fn toggle_pin(&mut self) {
        let Some(file) = self.open_file.clone() else {
            return;
        };
        if let Some(n) = self.note_mut_by_file(&file) {
            n.pinned = !n.pinned;
            n.updated = util::now_ms();
        }
        self.rebuild_items();
        io::save_index(&self.index);
    }

    /// 过滤后列表（标题 + 标签）
    pub fn visible(&self) -> Vec<Note> {
        let q = self.filter.trim().to_lowercase();
        self.items
            .iter()
            .filter(|n| {
                if q.is_empty() {
                    return true;
                }
                let mut hay = n.title.to_lowercase();
                for t in &n.tags {
                    hay.push(' ');
                    hay.push_str(&t.to_lowercase());
                }
                hay.contains(&q)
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

    pub fn save_prefs(&self) {
        io::save_prefs(&self.prefs);
    }

    /// 切换预览：md 有效
    pub fn toggle_preview(&mut self) {
        if let Some(file) = &self.open_file {
            if self
                .note_by_file(file)
                .map(|n| n.kind == "md")
                .unwrap_or(false)
            {
                self.previewing = !self.previewing;
            }
        }
    }
}