# 更新日志

本文件记录本分支（`tjq99tjq/XMind-rs`）相对上游 `wooluo/XMind-rs` 的全部改动。
格式参照 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循语义化版本。

## [未发布]

_(暂无)_

## [0.3.0] - 2026-12-01

面向「用 XMind 8 日常办公」的实际需求，重点补齐大文件打开、XMind 8 格式读写与项目排期能力。

### 新增

- **甘特图**：工具栏「甘特图」按钮打开独立窗口，按真实日期排布。横轴自动跨月刻度、条形标注工期、绿=已完成 / 蓝=进行中 / 灰=未开始、红竖线标今天、左侧按层级缩进任务名、滑块可调每天像素。日期换算用 Howard Hinnant 民历算法实现，未引入 `chrono`。
- **任务排期数据模型**：`Topic` 增加 `task: Option<TaskInfo>`，`TaskInfo { start, duration, predecessors }`、`Predecessor { task_id, kind }`，对应 XMind 的 `org.xmind.ui.taskInfo` extension（`start-date` / `duration` / `predecessors`）。
- **XMind 8（legacy）格式写入**：新增 `crates/xmind-core/src/fmt/xmind_legacy_write.rs`，输出 `content.xml` + `meta.xml` + `styles.xml` + `META-INF/manifest.xml`。GUI 的「保存 / 另存为」默认走此路径，CLI 的 `convert` 支持 `.xmind` 输出。
- **界面深色 / 浅色**：`Prefs` 增加 `ui_dark`，工具栏「主题风格 → 界面样式」可切换，选择会落盘到 `prefs.json`；大纲与提示文字颜色改为跟随当前主题，不再硬编码灰度。
- **符号字体回退**：追加 Segoe UI Symbol 作为 Proportional / Monospace 的 fallback，工具栏与大纲的 `↩ ↪ ⤢ ☰ ◉ ▶ ⓘ ▾ ▸` 等符号不再显示为方框。

### 修复

- **打开大文件白屏**（主因）：`editor.rs` 的 `load()` / `load_doc()` 打开文件后把视图重置为 `View::new()` 且从不设置 `pending_fit`，导致任何文件都不取景。现改为加载后置 `pending_fit`；对超大包围盒的图（`z_fit < 0.08`）按 0.6 倍居中到当前画布根节点；`pending_fit` 只在确实取景成功后才清除。
- **缩放钳制过紧**：`canvas.rs` / `app.rs` 的 `clamp(0.15, 1.6)` 与 `editor.rs` 的 `clamp(0.1, 5.0)` 使 1.5 万 × 33 万像素的图只能显示 1.6%，现按包围盒自适应。
- **大纲点击不跳转画布**：`outline_row()` 原只调 `select_topic()`，现补 `center_on(screen_size, rect_of(id), None)`，保持当前缩放并把目标节点滚到视口中央。
- **legacy 解析兼容性**：boundary / summary 解析同时兼容 `<boundaries>` / `<summaries>` 包裹与裸元素两种形态。
- **🗑 按钮显示为方块**：该字符属 emoji 区、走 COLR 位图，`ab_glyph` 无法解析，改用 `✕`。

### 已知限制

- 内嵌图片（`xhtml:img` / `xap:resources`）读入可显示，但保存不写回；含大量附件的文件请勿在本软件保存。
- 自定义样式不写回，`styles.xml` 目前为空骨架，配色以默认样式呈现。
- `Revisions` 历史快照与 `Thumbnails` 缩略图不写回。
- 甘特图当前只读，不能拖拽调整日期；改排期仍需在 XMind 8 中完成。
- 筛选（按标记 / 标签 / 关键字隐藏节点）尚未实现。

### 验证

- XMind 8 legacy 往返：《真实排期文件.xmind》58 主题，`org.xmind.ui.taskInfo` 37、`start-date` 37、`predecessor` 82，保存后回读三项完全相等。
- 大文件打开：《大文件样本.xmind》13.76MB / 11,491 主题，修复后画布非白像素 9.635%（修复前 0%），内存 363MB。
- 13.76MB → legacy 输出 591KB（`content.xml` 1.98MB），回读主题数 11,491（11,313 + 178）一致，XMind 8 实测可正常打开。
