# 便签 bianqian

轻量桌面便签：Rust 原生 Win32，单程序、免安装、便携。

## 特性

- **md / txt 双格式**：每条便签是标准 Markdown 或纯文本文件，任何编辑器都能打开
- **标签**：正文首行写 `#标签` 即自动归类，左侧标签面板一键过滤
- **单 exe 便携**：数据全部存在程序同目录 `data\` 下，拷到 U 盘随身走
- **系统托盘 + 全局热键**：`Ctrl+Alt+N` 随时新建便签，关闭窗口最小化到托盘
- **其他**：置顶排序、六色色板、编辑/预览切换、全文过滤、删除确认、JSON 备份导入导出、自动保存

## 运行

双击 `bianqian.exe`。免安装。Windows 10/11 x64。

首次运行会在 exe 同目录建立：

```
data\
  index.json      便签索引（标题/标签/颜色/置顶等元数据）
  prefs.json      窗口与布局偏好
  history.json    便签覆盖前的上一版内容（每键保留最近一次）
  notes\          md/txt 正文文件（文件名带时间戳）
  startup.log     启动记录
```

## 快捷键

| 键 | 作用 |
|---|---|
| `Ctrl+Alt+N` | 全局新建便签（md） |
| `Ctrl+F` | 聚焦搜索框 |

## 构建

Windows 10/11 + Rust stable（edition 2024）：

```
cargo build --release
```

产物 `target\release\bianqian.exe`。依赖：`serde`、`serde_json`（其余为 std 与 Win32 系统导入）。发布配置已开 LTO + strip + opt-z，单文件约数百 KB。

## 许可证

MIT