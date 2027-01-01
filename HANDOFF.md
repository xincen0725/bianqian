# 交接手册 HANDOFF

> 写给下一位接手 bianqian 的人或新会话里的 AI：先读完这一页，再动手。
> 最后核对时间：2027-01-01（Asia/Shanghai）。每次闭环发版后更新「一、当前状态」与「七、下一步」。

## 一、当前状态（一分钟版）

| 项 | 值 |
|---|---|
| 项目 | **bianqian 便签**：Rust 原生 Win32 自绘桌面便签 / 纯文本 Markdown 笔记，单文件免安装便携 |
| 仓库 | `D:\DSH\bianqian`，远程 `git@github.com:xincen0725/bianqian.git`，分支 `main` |
| 版本 | **v0.2.8**（`Cargo.toml`、`Cargo.lock`、`assets/app.rc` 的 `FILEVERSION 0,2,8,0` 一致；exe 文件版本 0.2.8） |
| 代码基线 | v0.2.8 程序提交 `354eb5f1cece1e1be836e3d6363a2008399af42a`（短 `354eb5f`，2027-01-01）：全量审查修复 + 版本/CHANGELOG/README/F1 帮助。其后的文档提交只更新本手册，**未改任何源码、资源或 exe** |
| 本地 HEAD | `354eb5f` 之上的文档提交（用 `git log -1 --format=%H` 看）；`git status -sb` 应显示 `main...origin/main` 且无改动文件。若 HEAD 已比它更新，以 `git log` 与 CHANGELOG 为准 |
| 交付物 | 仓库根目录 **`bianqian.exe`** 是用户实际双击的程序。它在 `.gitignore` 里，不随 git 走，必须手工从 `target\release\bianqian.exe` 同步 |
| 当前二进制 | 730624 字节，根目录与 `target\release\bianqian.exe` 的 SHA256 均为 `19DBD0671F301A8CF36B2907F7CED3D643CAE03C0011A0C86F18405A19F33127` |
| 工具链 | Windows + Rust `cargo 1.98.1` / `rustc 1.98.1`（edition 2024）+ Python 3.13.14；第三方 crate 只有 `serde`、`serde_json`，其余是手写 Win32/GDI 外部声明 |
| 构建 | `cargo build --release --offline`（release：`opt-level="z"`、LTO、`strip`、`panic="abort"`；2027-01-01 复核可离线构建、0 warning） |
| 最后全量回归 | 2027-01-01，针对 v0.2.8 二进制，日志 `D:\DSH\_patch\finalrun.log`：27 个脚本全部通过（含新增 `verify_audit_fixes2.py` 62/62）；`cargo test --offline remind` 8/8；`mdtest_batch2` 29/29 |

**一句话结论**：v0.2.1 → v0.2.8 的修复与功能全部已提交、已推送、已构建并同步到根目录 exe、已在隔离实例里回归通过；目前没有半成品分支或未提交改动。审计报告里的 P0/P1/P2 缺陷项已逐项核实处理完毕（仅剩 P2-8 智能视图、P2-11 历史差异对比等「功能增强缺口」按用户「不新增功能」要求未做，见第七节）。

## 二、铁律（先读，违背会直接伤到用户）

1. **绝不抢焦点、绝不动真实鼠标键盘。** 用户明确制止过「抢窗口」。所有界面验证只对 `D:\DSH\_patch\runs\<name>\` 里的隔离副本做：`CreateProcess` 隐藏启动，用 `PostMessage` / `SendMessage` 向该进程的窗口发消息；自绘窗口需要真实收到 `WM_PAINT` 时只允许 `ShowWindow(hwnd, SW_SHOWNOACTIVATE=4)`。不要 `SetForegroundWindow`、不要 `SendInput` / 真实点击、不要对用户正在使用的根目录实例做实验。
2. **根目录 `bianqian.exe` 才是用户入口。** 每次 `cargo build --release` 之后立刻 `Copy-Item target\release\bianqian.exe bianqian.exe -Force`，并核对两者 SHA256 与文件版本。v0.2.3 修过的「点颜色闪退」根因之一就是根目录 exe 还是旧构建。不要把 exe 或 `data\` 加进 git。
3. **测试只碰隔离目录。** `D:\DSH\bianqian\data\` 是用户真实便签数据（`notes\`、`trash\`、`history\`、`index.json`、`prefs.json`、`reminders.json`），任何测试、清理、演示都不要读写它。回归 harness 自带隔离目录。
4. **构建与依赖**：`cargo build --release --offline`；只有 `serde` / `serde_json`，新功能优先用标准库与 `src/winapi_glue.rs` 手写声明，不轻易加 crate。保持编译 0 warning。
5. **提交**：用户已长期授权每个闭环批次自行 `git add <明确文件>` → `git commit` → `git push origin main`，不用再问。只加源码、资源、文档；不加 `data\`、`*.exe`、`target\`、外部 `_patch`。推送若怕 SSH 卡住：
   `$env:GIT_SSH_COMMAND = "ssh -o BatchMode=yes -o ConnectTimeout=15 -o StrictHostKeyChecking=accept-new"; git push origin main`
6. **质量铁律**：测试全绿不等于能跑能用，可运行性/真实绘制要独立验证；结论必须留证据；没做过的事不写进 CHANGELOG/README/交接。新功能要新增对应 `verify_*.py`，自绘界面尽量用 `PrintWindow` 真实抓图核对像素，而不是只看断言。
7. **每次发版同步五处**：`Cargo.toml`、`Cargo.lock`、`assets/app.rc` 版本；`CHANGELOG.md` 新段落；`README.md` 特性与快捷键；程序内 F1 帮助（`wndproc.rs` 的 `show_shortcuts_help` 一带）与本手册第一节。最后别忘了根目录 exe。
8. **外部目录是资产，不要当垃圾清掉**：`D:\DSH\_patch\tests`（回归脚本）、`runs`（隔离运行目录）、`shots`（像素证据）、`orig\bianqian_orig.exe`（旧版对照）、`backup-src-before-batch1`、`D:\DSH\_audit`（原始审计报告与 harness 依赖的 `win32drv.py`）。`D:\DSH\_patch\bianqian` 是合入前工作副本，已过时，不是被测对象。清理进程时只杀 `runs` 目录下的测试实例，绝不碰根目录实例。

## 三、代码地图（`src/`，按 v0.2.8 源文件实测体量）

体量取 `Get-ChildItem src -File` 的字节数（KB = 字节/1024，四舍五入一位小数），只作定位参考，不必逐版校准；`wndproc.rs` 超过 4000 行，改前先 `grep` 定位函数名。

| 文件 | 大小 | 职责 |
|---|---|---|
| `main.rs` | 4.2 KB | 入口、模块声明、单实例互斥锁（按 exe 所在目录区分便携副本）、唤醒同目录已有主窗口（**不要求窗口可见**，隐藏到托盘后也能唤醒）、启动日志/崩溃日志落点 |
| `app.rs` | 38.5 KB | `State` 全局状态与 `app::with` / 只读 `app::peek`；便签增删改、保存门禁、历史快照、贴纸回写 `apply_sticker_body`、强制重载 `reload_open_note_from_disk` 等业务规则 |
| `wndproc.rs` | 186.2 KB | 主窗口过程与多数子控件子类化：命令分发、工具栏、列表（含 PageUp/PageDown/Home/End）、标签抽屉（含拖拽调高）、编辑器、查找、导入导出、对话框、F1 帮助；也放 `fill_editor_from_state`、`outline_jump`、`follow_wiki_link`、`sync_main_after_sticker`、`show_shortcuts_help` |
| `draw.rs` | 53.9 KB | GDI 自绘：主窗/工具栏/卡片列表（舒适与紧凑两种密度）/文档栏/预览渲染（含外链与 `wiki:` 双链热区、任务框、表格）/深色主题配色 |
| `controls.rs` | 13.3 KB | 控件 ID、共享字体、主题调色板与画刷缓存，以及热键文本解析（`parse_hotkey` / `format_hotkey`） |
| `gui.rs` | 16.3 KB | 主界面构建：主窗口 + 自绘卡片列表 + 标签抽屉 + 文档标题栏 + 编辑器/预览 + 自绘状态栏；构建后按偏好套用主题 |
| `mdview.rs` | 18.6 KB | Markdown 解析：`Block`（含 `Table`）、`Span`（含 `WikiLink(String)`）、`inline()` 等；被预览与测试直接 include |
| `outline.rs` | 12.5 KB | v0.2.6 文档大纲：`BIANQIAN_OUTLINE` 工具窗 + `LISTBOX`；`headings()` 提取 H1/H2；`refresh_if_open`、`hide_with_main` / `restore_with_main`、`destroy_if_any` |
| `sticker.rs` | 23.3 KB | v0.2.5 桌面贴纸：`BIANQIAN_STICKER` 无边框置顶工具窗，自绘标题条/抓手、拖动移动与改大小、防抖保存（`EN_CHANGE` + `SUPPRESS_DIRTY`）、与主窗双向同步 |
| `remind.rs` | 36.2 KB | v0.2.2 提醒核心：`@提醒` 行解析/改写/触发移除、相对/钟点/每日/绝对时间、锚点与去重水位；文件末尾有 8 个单元测试 |
| `remindui.rs` | 10.3 KB | 到点提醒卡窗口（不抢焦点）与音效 `play_alert`（系统提示音/双音蜂鸣/静音） |
| `quicknote.rs` | 11.1 KB | 全局速记小窗（`Ctrl+Alt+N`） |
| `tray.rs` | 6.4 KB | 系统托盘图标、菜单、`TaskbarCreated` 重挂；`tray_on` 只表示图标已挂上 |
| `io.rs` | 32.9 KB | 数据根定位、原子写盘、索引/偏好/历史/回收站/提醒锚点读写、导入导出、JSON 备份 |
| `storage_models.rs` | 5.1 KB | 存储结构：索引、便签元数据、`Prefs` 等 |
| `util.rs` | 15.8 KB | 时间、字符串、路径、编码（UTF-8 BOM / UTF-16 / ANSI）、窗口位置等工具 |
| `winapi_glue.rs` | 40.8 KB | 全部手写 Win32 / GDI / Shell / 进程 API 声明与常量（消息号、`SWP_NOACTIVATE`、`IDC_SIZENS` 等）；新用系统调用或消息常量先加这里 |
| `assets/app.ico`、`assets/app.rc`、`assets/make_ico.py`、`build.rs` | — | 多尺寸图标与版本资源；`build.rs` 调 `windres` 编译链接 |

**常用命令号**（`WM_COMMAND`）：`4009` 退出、`4010` 深色主题、`4011` 设置、`4012` 快捷键帮助、`4013` 文内查找、`4014` 设置提醒、`4015` 桌面贴纸、`4016` 文档大纲、`4020/4021/4022` 编辑/分栏/预览；列表右键 `5201..5205`；全局热键 `9002` = 显示/唤醒主窗（`HK_SHOW_MAIN`）；`9101` 速记保存后刷新、`9102` 贴纸关闭后刷新。
**窗口类名**：`BIANQIAN_MAIN`、`BIANQIAN_STICKER`、`BIANQIAN_OUTLINE`、`BIANQIAN_LISTVIEW` 等，测试靠类名找窗口。

**运行时数据**（exe 同目录 `data\`，首次启动自动建立）：`index.json`（索引/颜色/置顶/回收站/未读等）、`prefs.json`（窗口、主题、热键、`wrap`、`split_ratio`、`tag_h`、`remind_sound` 等）、`notes\*.md|txt`（每条便签一个纯文本文件）、`trash\`（软删除保留 30 天）、`history\<便签>\`（覆盖保存/重命名/移除标签前的快照，每条约 20 版）、`reminders.json`（提醒锚点与水位，提醒本身在正文 `@提醒` 行）、`startup.log` / `crash.log`。

## 四、已交付版本（本轮，新的在上）

| 版本 / 提交 | 内容 |
|---|---|
| **v0.2.8** `354eb5f` | 全量审查修复：外部修改/历史覆盖强制重载（`reload_open_note_from_disk`）；回收站退出清占位/状态栏胶囊走完整切换/回收站 F2 守卫/占位正文不导出；`tray_on` 语义修正（关→开托盘开关后 WM_CLOSE 仍隐藏）；贴纸 `EN_CHANGE` 标脏（Delete/粘贴/剪切/撤销可保存）；单实例唤醒隐藏主窗；深色启动主窗+设置/历史/大纲/速记标题栏、`SWP_NOACTIVATE` 防抢前台；标签 AND/OR 按钮只选 1 个也高亮；紧凑卡片摘要两行；列表 PageUp/PageDown/Home/End 与未处理键交回 `DefWindowProcW`；Esc 无状态不吞；新增 `verify_audit_fixes2.py` 62 项 |
| **v0.2.7** `b46acc7` | 全量审查修复：`prefs.tag_h` 标签抽屉上沿 6px 抓取带拖拽调高（`IDC_SIZENS`、`[76, 客户高/3]`、落盘重启保持、只点不拖不改）；主窗隐藏到托盘时大纲一并隐藏、唤醒恢复，手动关闭的大纲不自动弹出；编辑器变更/灌入/贴纸回写都刷新大纲；删 `CARD_H_FOR_TEST`、`rel_rect_adj` 死代码 |
| **v0.2.6** `9d05b4f` | `src/outline.rs` 文档大纲（H1/H2，ATX + Setext，跳过围栏代码块；点击跳转，纯预览自动切回编辑）；`[[笔记标题]]` 双链：`Span::WikiLink`、蓝色下划线热区、应用内跳转（大小写不敏感、全等优先子串兜底、跳过已删除、目标被筛选隐藏时先清筛选） |
| **v0.2.5** `d0442ca` | 桌面贴纸模式 `src/sticker.rs`：置顶无边框、自绘标题条与 ↩/✕/右下角抓手、拖动移动改大小、约 0.9 s 防抖保存、Ctrl+S、Esc 收起；覆盖前留历史；与主窗双向同步、非脏不覆盖、写盘失败保编辑区、退出前落盘 |
| **v0.2.4** `dc084ca` | 提醒音效 `prefs.remind_sound`（0 系统提示音默认 / 1 双音蜂鸣 / 2 静音），设置对话框加「提醒音效」，后台线程播放不阻塞；`verify_remind_sound.py` 37/37 |
| **v0.2.3** `6b25b6c` | 修复点工具栏「颜色」崩溃（根目录旧 exe 的 `RefCell` 嵌套借用 panic → 同步新 exe；源码 `app::peek` 等）与工具栏空白处按下后 `SetCapture` 不释放导致全窗口点不动 |
| v0.2.2 及更早 | 提醒/闹钟（`@提醒` + 不抢焦点提醒卡 + 稍后 5 分钟 + 补触发/每日水位）；v0.2.1 第一批保命修复（`RefCell`、保存门禁、回收站恢复安全、历史快照、任务框局部替换、拖拽导入、应用图标、WM_QUERYENDSESSION 等）；v0.2.0 全面重构。详见 `CHANGELOG.md` 与 `git log` |

历史提交链（`git log --oneline -12` 可核对）：`354eb5f` ← `faa11e3` ← `b46acc7` ← `9d05b4f` ← `d0442ca` ← `dc084ca` ← `6b25b6c` ← `98df0b5`（提醒）← `7a1b376`（GFM 表格、模态 DPI）← `d8b75d7` ← `52a16cc`。

## 五、验证资产与怎么跑

全部在仓库外（仅本机磁盘有，git 不跟踪）。新会话在同一台机器上直接可用；若换机器，至少带走 `D:\DSH\_patch\tests`、`D:\DSH\_audit\win32drv.py`、`D:\DSH\_patch\orig\bianqian_orig.exe`、`D:\DSH\_patch\shots`。

- **`D:\DSH\_patch\tests\harness.py`**：GUI 回归公共库。`Case(name, exe=None, seed=None)` 在 `D:\DSH\_patch\runs\<name>\` 建隔离目录，把 exe 复制进去，`Case.start()` 隐藏启动，数据在 `case.dir\data\`（`index.json`、`notes\`、`prefs.json`）。常用：`c.main` 主窗句柄、`c.editor()`、`c.child(parent, cls, cid)`、`c.post/.send/.cmd(id)`、`c.click_card(idx)`、`c.notes()`、`c.read_note(file)`、`c.history_count(file)`、`c.alive()/.exit_code()/.stop()`；断言 `H.ok(name, cond, detail)`、`H.summarize()`；`H.seed_notes(d)` 两条种子便签；`H.type_chars(hwnd, text)` 用 `WM_CHAR`；`H.edit_text(hwnd)` 跨进程读 EDIT。`H.DEFAULT_EXE = D:\DSH\bianqian\target\release\bianqian.exe`；要测别的 exe 用 `Case(exe=...)` 或临时改这个常量。依赖 `D:\DSH\_audit\win32drv.py`（`import win32drv as D`，`D.find_all_windows(cls)`、`D.children(h)` 等）。
- **专项回归**（在 `D:\DSH\_patch\tests` 下逐个 `python verify_xxx.py`，退出码 0 全过；每个脚本会打印 PASS/FAIL 明细与合计）：

| 脚本 | 断言数 | 覆盖 |
|---|---|---|
| `regress1.py` | 68 | 早期全量基线（v0.2.1 起一直保持全绿；最终轮已拆入下列专项） |
| `verify_audit_fixes2.py` | 62 | v0.2.8 审查修复专项：外部修改重载、历史覆盖同步、回收站预览跟随+状态栏胶囊退出、设置托盘开关关→开、贴纸 Delete 关窗即存/防抖保存、隐藏窗单实例唤醒、深色标题栏（主/设置/历史/大纲）、列表 Home/End/PageUp/PageDown、Esc 三态、标签按钮抓图像素、回收站 F2 守卫 |
| `verify_final_label.py` | 4（默认）/ 8（`--baseline`） | 重命名对话框提示条：字体句柄非 0、真实文本按 GDI 实测折行后高度够用、不压住输入框、Esc 后关闭。默认只测当前构建；`--baseline` 追加旧对照 exe 的负向断言（预期 2 FAIL） |
| `verify_toolbar_clicks.py` | 38 | 工具栏每个按钮、空白点击后无捕获残留、颜色菜单选色不崩 |
| `verify_remind.py` / `verify_remind_edges.py` / `verify_remind_sound.py` | 63 / 24 / 37 | 到点弹窗与按钮、对话框校验回填清除、跨重启锚点与水位、三种音效不阻塞 |
| `verify_sticker.py` | 46 | 贴纸打开/样式/正文一致/自动保存+历史/标题同步/双向同步/Esc ✕ ↩/退出前落盘 |
| `verify_outline_wiki.py` / `verify_wiki_click.py` | 23 / 16 | 大纲列表/刷新/点击光标偏移/纯预览跳转/复用；真实预览窗按 GDI 测宽算坐标投 `WM_LBUTTONUP` 点双链各分支 |
| `verify_tag_resize.py` / `verify_review_fixes.py` | 27 / 19 | 标签抽屉拖动夹取落盘重启、只点不拖、折叠、无捕获残留；`WM_CAPTURECHANGED/WM_CANCELMODE` 复位、大纲随托盘隐藏恢复、输入实时刷新大纲 |
| 其余 | — | `verify_dpi_label` 12、`drop` 5、`export_import` 16、`filename_guard` 7、`find` 10、`history` 9、`hotkey_custom` 8、`hotkey` 3、`icon` 4、`remind_edges` 24、`rename_label` 5、`settings_hotkey` 8、`split` 6、`statusbar` 6、`struct_compare` 4、`trash_click` 5、`wrap` 3 |

  `dbg_*.py`、`probe_*.py`、`repro_*.py`、`diag_*.py`、`shot_*.py` 是排查过程的诊断脚本，不计入回归。`tests\mdtest_batch2.exe`、`mdtest_orig.exe` 是编译好的旧产物；源码 `.rs` 为准。`verify_sticker.py` 第 4 节拖拽尺寸断言已改为先采样真实 `GetCursorPos`：光标在测试期间被真实移动时跳过「尺寸不变」断言（避免长套件里物理鼠标位移导致偶发 FAIL）。
- **`D:\DSH\_patch\tests\mdtest_batch2.rs`**：`include!(r"D:\DSH\bianqian\src\mdview.rs")` 直接测仓库当前解析器（29 项）。编译运行：`cd D:\DSH\_patch\tests; rustc --edition 2024 -O mdtest_batch2.rs -o mdtest_batch2.exe; .\mdtest_batch2.exe`。
- **单元测试**：`cd D:\DSH\bianqian; cargo test --offline remind` → 8 passed。
- **最终回归日志** `D:\DSH\_patch\finalrun.log`（v0.2.8，根目录/target 同一哈希 `19DBD067…`）：27 个 `verify_*.py` + `regress1.py` 全部 `RC=0`、日志内 `[FAIL]` 计数为 0。`verify_final_label.py` 已改为**默认只测当前构建**（被测对象 `H.DEFAULT_EXE`，运行前打印 exe 尺寸/mtime/SHA 前缀），默认 4/4 PASS、退出码 0，可并入全量套件；只有显式 `python verify_final_label.py --baseline`（或 `BIANQIAN_BASELINE=1`）才会追加对旧对照 `D:\DSH\_patch\orig\bianqian_orig.exe` 的负向断言——那两条预期 FAIL（需 40px 实 24px、`font=0`）并以退出码 1 结束，属设计如此。改前该脚本的「新版」曾写死 `D:\DSH\_patch\bianqian\target\release\bianqian.exe`（2026-12-27 的 591872 字节旧构建），测的不是现行版本。下次全量套件可把它并入，共 28 个脚本。
- **像素证据** `D:\DSH\_patch\shots\`：`v025_sticker.png`（320×300 贴纸：标题条文字、↩、✕、右下两行抓手）、`v026_outline.png`（280×380 大纲窗：标题栏、LISTBOX 文字、选中高亮）、`v026_main.png`、`v026_main_work.png`、`v028_compact.png`（紧凑卡片单行摘要）、`v028_compact2.png`（紧凑卡片两行摘要，无裁切）。用 `PrintWindow(hwnd, mem, 2)` 抓取后逐像素/目视核对过；标签按钮激活底色用 `GetPixel` 取到未选 (255,255,255) → 选 1 个 (232,240,254)。
- **提交说明草稿**在 `D:\DSH\_patch\msg-*.txt`，之前用 `git commit -F <文件>`。`D:\DSH\_audit\AUDIT-REPORT-v2.md` 是 v0.2.0 时点的 60 KB 全面审查报告。

## 六、踩过的坑（已实测，别重犯）

- **根目录 exe 过期**：改完源码只编译不同步根目录 = 用户仍运行旧版。v0.2.3 的头号事故。每次核对 SHA256；构建后 Grep 版本也要看 `assets/app.rc`。
- **`app::with` 里不能嵌套再借用 State**：会 `RefCell` 重入 panic，release `panic="abort"` 直接 0xC0000409。只读一律 `app::peek`。
- **鼠标捕获**：只有真正按在按钮上才 `SetCapture`；`WM_LBUTTONUP` 即使 `pressed < 0` 也要检查 `GetCapture()==hwnd` 兜底释放；`WM_CAPTURECHANGED|WM_CANCELMODE` 清拖拽状态。否则界面「活着但点哪都没反应」。
- **跨进程取文本**：EDIT/LISTBOX 在别的进程，必须 `SendMessage(WM_GETTEXTLENGTH)` + `WM_GETTEXT`（或 `LB_GETCOUNT 0x018B` / `LB_GETTEXT 0x0189`），`GetWindowTextLengthW` 对跨进程无效。`SendMessageW` 的指针参数用 `ctypes.cast(buf, c_void_p).value`。光标到末尾 `EM_SETSEL` 用 `0x7FFFFFFF, 0x7FFFFFFF`。
- **GDI 字形回退假象**：`GetGlyphIndicesW` 对 `Microsoft YaHei UI` 查 ↩ U+21A9、✕ U+2715、▾ U+25BE、▸ U+25B8、☑ U+2611、☐ U+2610 返回 `0xFFFF`「缺字形」，但实际绘制经字体链接回退有清晰笔画（抓图确认）。不要据此换符号。
- **贴纸 EDIT 子类化顺序**：必须先 `SetWindowTextW` 灌入初始正文，再把 EDIT 子类化；反过来初始文本会被转发给尚未登记的旧窗口过程而丢失。非脏贴纸保存不清 EDIT 的 modified 位、不覆盖磁盘。
- **大纲首次打开为空**：`refresh()` 只在可见时填列表，必须**先 `ShowWindow` 再 `refresh()`**。关闭只隐藏复用；主窗托盘隐藏用 `hide_with_main` 记标志，`show_main` 里 `restore_with_main`，用户手动关的不自动弹。
- **标签抽屉拖拽**：抓取带是标签面板顶部 `dpi_scale(6)`；别和 y≈14 头部折叠/展开点击冲突；`prefs.json` 在该测试的 `case.dir\data\` 下读。上限 `max(client.h/3, 140)` 再与下限 76 夹取（客户高 720 → 上限 240）。
- **测试脚本里不要写死 exe 路径**：一律 `H.Case(exe=H.DEFAULT_EXE)` 或 `Case(exe=...)`。`verify_final_label.py` 曾把「新版」指向 `D:\DSH\_patch\bianqian\target\release\bianqian.exe`（合入前工作副本，停留在 2026-12-27 的 591872 字节），那 4 条 PASS 实际测的是 v0.2.1 时代构建。脚本现在会先打印被测 exe 的尺寸/mtime/SHA 前缀；看到尺寸不是当前值就知道测错了对象。
- **负向对照要显式开关**：`verify_final_label.py` 的「旧版应有缺陷」断言只在 `--baseline` 下执行（预期 2 FAIL、退出码 1），默认跳过并打印 `[SKIP]`。默认全绿，`glob verify_*.py` 一把跑不会再看到误报红字。
- **`SetWindowPos` 重绘标题栏必须带 `SWP_NOACTIVATE`**：v0.2.8 曾把 `apply_theme_mode` 提前到启动构建时调用，`set_titlebar_dark` 里的 `SetWindowPos(...|SWP_FRAMECHANGED)` 少了 `SWP_NOACTIVATE`，结果把本该隐藏/后台的主窗激活成前台窗口（实测抢焦点，`verify_remind` 焦点断言失败）。主题/标题栏重绘一律带 `SWP_NOACTIVATE`。
- **`open_note` 对同文件会早退**：磁盘内容变了（外部修改同步、历史版本覆盖当前便签）必须走 `reload_open_note_from_disk` 强制重读，否则编辑器仍是旧内存文本。
- **`tray_on` 只表示托盘图标是否挂上**：不要再用设置开关覆写它，否则「关闭到托盘」关→开后再 WM_CLOSE 会直接退出进程（v0.2.8 修复）。
- **隔离测试种子回收站条目 `deleted_at` 是毫秒**：填秒级时间戳会被启动 `purge_expired_trash` 当超过 30 天清掉（现象：index 里 deleted 项与 `data\trash` 文件凭空消失、回收站视图为空）。
- **状态栏胶囊点击命中依赖 `WM_PAINT`**：`STATUS_CHIP_RECTS` 在 `draw_statusbar` 绘制时登记；`SW_HIDE` 启动的隐藏主窗没绘制过 → 测试先 `ShowWindow(main, SW_SHOWNOACTIVATE)` 再投 `WM_LBUTTONDOWN`。
- **贴纸 Delete 探针要删正文中间字符**：删文末 `\n` 只会剩 `\r`，经换行归一化又变回 `\n`，磁盘语义不变，会误判「没保存」。
- **拖拽/菜单类测试的偶发干扰**：贴纸拖拽按真实 `GetCursorPos` 位移改大小，物理鼠标在测试期间移动会偶发改尺寸（`verify_sticker.py` 已改为先采样光标、真移动则跳过该断言）；`verify_toolbar_clicks.py` / `regress1.py` 的菜单收起断言在长套件里曾偶发受前序残留影响，单独复跑与最终轮全量重跑均通过。
- **文档小坑已修**：README 提醒音效一行原来 `remind_sound` 的 `r` 被写成一个孤立回车符（`\r` + `emind_sound`），纯文本看起来像丢字；2026-12-31 已改回正常 `remind_sound`。

## 七、下一步与待确认的候选（没有排期，均需先核实）

`D:\DSH\_audit\AUDIT-REPORT-v2.md` 写于 v0.2.0，其 P0/P1/P2 缺陷项在 v0.2.1–v0.2.8 已逐项核实处理（v0.2.8 收尾核对了 P1-4 速记窗、P1-5 导入导出、P1-10 Markdown、P1-11 列表/ Esc、P1-12 文件名、P2-3 深色、P2-4 紧凑卡片/标签按钮、P2-6 wrap、P2-12 tag_h 等；`mdtest_batch2` 29/29、`verify_export_import` 16/16、`verify_wrap` 3/3）。仍未做、且属**功能增强缺口**（用户明确要求本轮不新增不删减功能）的只有：

- P2-8 智能视图/快捷筛选（无标签、待办未完成、今日修改）；拖拽导入已做
- P2-11 历史版本体验增强：单条快照删除、版本差异对比（现有恢复/覆盖/20 版留档已可用）
- 其余小候选（优先级低、不影响使用）：速记窗改到光标所在显示器居中（现固定主显示器居中）；P2-13 其余对话框非按钮控件按 DPI 缩放（按钮宽度已按 DPI 缩放）。

接手后的推荐动作：
1. `cd D:\DSH\bianqian; git status -sb; git log --oneline -8`，确认历史里至少有 v0.2.8 的 `354eb5f`，其后的变化是文档提交还是已有新代码提交；核对根目录与 target exe 哈希是否仍为第一节的值。
2. 读 `CHANGELOG.md` 顶部 40 行、`README.md` 特性与快捷键、本手册。
3. 要改动前先复现/核实：从隔离实例跑现有对应 `verify_*.py` 建立基线；改完新增/更新专项脚本；重建 release → 同步根目录 exe → 全量回归 → 更新版本与文档 → commit + push → 更新本手册第一节。
4. 若用户提的是全新需求，直接按上述流程办；若用户只说「继续」，先列出候选并实际核查两三项后给出有证据的建议，再动手。
