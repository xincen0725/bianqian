pub type Timestamp = i64;

fn one() -> u32 {
    1
}

/// 一条便签的元数据（正文单独存 md/txt 文件，这里只存簿记信息）
/// file 为稳定文件名，创建后不因修改标题或重命名而改变，保证外部引用与历史记录不失效。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub title: String,
    pub kind: String, // "md" | "txt"
    pub file: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub color: i32, // -1 无；0..5 色板
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub deleted_at: Timestamp,
    #[serde(default)]
    pub custom_title: bool,
    /// 有未读的到点提醒：卡片加提醒标记，打开该便签后清除
    #[serde(default)]
    pub rm_unread: bool,
    pub created: Timestamp,
    pub updated: Timestamp,
}

impl Note {
    pub fn new(title: &str, kind: &str, file: &str) -> Self {
        let now = crate::util::now_ms();
        Self {
            title: title.to_string(),
            kind: if kind == "txt" { "txt".into() } else { "md".into() },
            file: file.to_string(),
            tags: Vec::new(),
            color: -1,
            pinned: false,
            deleted: false,
            deleted_at: 0,
            custom_title: false,
            rm_unread: false,
            created: now,
            updated: now,
        }
    }
}

/// index.json 顶层结构（携带版本字段，便于未来迁移）
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Index {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            version: 1,
            notes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Prefs {
    #[serde(default = "pd_win_x")]
    pub win_x: i32,
    #[serde(default = "pd_win_y")]
    pub win_y: i32,
    #[serde(default = "pd_win_w")]
    pub win_w: i32,
    #[serde(default = "pd_win_h")]
    pub win_h: i32,
    #[serde(default = "pd_list_w")]
    pub list_w: i32,
    #[serde(default = "pd_tag_h")]
    pub tag_h: i32,
    #[serde(default)]
    pub tags_collapsed: bool,
    #[serde(default = "pd_close_to_tray")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub window_topmost: bool,
    #[serde(default = "pd_dark_mode")]
    pub dark_mode: u8, // 0 跟随系统，1 浅色，2 深色
    #[serde(default)]
    pub compact_list: bool,
    #[serde(default)]
    pub wrap: bool,
    #[serde(default = "pd_autosave")]
    pub autosave_ms: u64,
    /// 分栏模式下编辑区/预览区的比例（0.25..0.75），重启后保持
    #[serde(default = "pd_split_ratio")]
    pub split_ratio: f32,
    /// 全局热键：速记（默认 Ctrl+Alt+N）与唤醒主窗口（默认 Ctrl+Alt+B）。
    /// 用可读文本存，空字符串表示不注册该热键（用户主动关闭）。
    #[serde(default = "pd_hotkey_quick")]
    pub hotkey_quick: String,
    #[serde(default = "pd_hotkey_show")]
    pub hotkey_show: String,
    /// 提醒音效：0 系统提示音，1 双音蜂鸣，2 静音
    #[serde(default)]
    pub remind_sound: u8,
}

fn pd_hotkey_quick() -> String {
    "Ctrl+Alt+N".into()
}
fn pd_hotkey_show() -> String {
    "Ctrl+Alt+B".into()
}

fn pd_win_x() -> i32 {
    100
}
fn pd_win_y() -> i32 {
    80
}
fn pd_win_w() -> i32 {
    1180
}
fn pd_win_h() -> i32 {
    760
}
fn pd_list_w() -> i32 {
    300
}
fn pd_tag_h() -> i32 {
    186
}
fn pd_close_to_tray() -> bool {
    true
}
fn pd_dark_mode() -> u8 {
    0
}
fn pd_autosave() -> u64 {
    1500
}
fn pd_split_ratio() -> f32 {
    0.5
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            win_x: pd_win_x(),
            win_y: pd_win_y(),
            win_w: pd_win_w(),
            win_h: pd_win_h(),
            list_w: pd_list_w(),
            tag_h: pd_tag_h(),
            tags_collapsed: false,
            close_to_tray: true,
            window_topmost: false,
            dark_mode: pd_dark_mode(),
            compact_list: false,
            wrap: true,
            autosave_ms: pd_autosave(),
            split_ratio: pd_split_ratio(),
            hotkey_quick: pd_hotkey_quick(),
            hotkey_show: pd_hotkey_show(),
            remind_sound: 0,
        }
    }
}

/// 旧版 history.json 结构（仅用于启动时一次性迁移到按便签分目录的历史文件）
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LegacyHistory {
    #[serde(default)]
    pub at: std::collections::HashMap<String, LegacyEntry>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LegacyEntry {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub when: Timestamp,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LogLine {
    #[serde(default)]
    pub at: Timestamp,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub msg: String,
}
