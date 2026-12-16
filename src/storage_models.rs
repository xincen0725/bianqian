pub type Timestamp = i64;

fn one() -> u32 {
    1
}

/// 一条便签的元数据（正文单独存 md/txt 文件，这里只存簿记信息）
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub title: String,
    pub kind: String, // "md" | "txt"
    pub file: String,
    pub tags: Vec<String>,
    pub color: i32, // -1 无；0..5 色板
    pub pinned: bool,
    pub deleted: bool,
    pub created: Timestamp,
    pub updated: Timestamp,
}

impl Note {
    pub fn new(title: &str, kind: &str, file: &str) -> Self {
        let now = crate::util::now_ms();
        Self {
            title: title.to_string(),
            kind: kind.to_string(),
            file: file.to_string(),
            tags: Vec::new(),
            color: -1,
            pinned: false,
            deleted: false,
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
    #[serde(default = "pd_tag_w")]
    pub tag_w: i32,
    #[serde(default = "pd_prev_h")]
    pub prev_h: i32,
    #[serde(default)]
    pub wrap: bool,
    #[serde(default = "pd_autosave")]
    pub autosave_ms: u64,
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
fn pd_tag_w() -> i32 {
    150
}
fn pd_prev_h() -> i32 {
    320
}
fn pd_autosave() -> u64 {
    1500
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            win_x: pd_win_x(),
            win_y: pd_win_y(),
            win_w: pd_win_w(),
            win_h: pd_win_h(),
            list_w: pd_list_w(),
            tag_w: pd_tag_w(),
            prev_h: pd_prev_h(),
            wrap: true,
            autosave_ms: pd_autosave(),
        }
    }
}

/// history.json：键为标题，值为被覆盖前的正文
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct History {
    /// 每键最新一条归档
    #[serde(default)]
    pub at: std::collections::HashMap<String, TailEntry>,
    #[serde(default)]
    pub cursor: usize,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct TailEntry {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub when: Timestamp,
}

/// startup.log 的一行
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LogLine {
    #[serde(default)]
    pub at: Timestamp,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub msg: String,
}