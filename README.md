# XMind-RS — 开源思维导图（Rust 实现 · XMind 8 兼容分支）

一个用 Rust 从零实现的开源思维导图应用：**完全本地运行、无账号、无订阅、无遥测**。
默认以 **XMind 8 格式**存盘，XMind 8 双击就能打开本软件保存的文件；也能打开官方 XMind 的文件。

> 本项目与 XMind Ltd. 无任何关联；"XMind" 名称仅用于文件格式兼容性说明。

![项目计划示例](docs/screenshot-project.png)

## 项目来源

| 项目 | 地址 | 说明 |
|---|---|---|
| **本仓库（当前使用）** | [tjq99tjq/XMind-rs](https://github.com/tjq99tjq/XMind-rs) | 本分支，日常办公自用，围绕"在 Windows 上替代 XMind 8"做增强 |
| 上游项目（原型） | [wooluo/XMind-rs](https://github.com/wooluo/XMind-rs) | 原作者 **wooluo** 的开源实现，Rust + egui，MIT 许可，本仓库 fork 自它 |

- 本仓库沿用上游的三 crate 架构（`xmind-core` / `xmind-app` / `xmind-cli`）与 MIT 许可，改动集中在 **XMind 8 格式兼容、编辑手感、排期与甘特、稳定性** 四个方面，全部改动逐条记录在 [CHANGELOG.md](CHANGELOG.md)。
- 下载请以本仓库的 [Releases](https://github.com/tjq99tjq/XMind-rs/releases) 为准（产物命名 `XMind-RS-<tag>-<平台>.zip`，内含 `xmind-rs(.exe)` 与 `xmind-cli(.exe)`）；上游 Releases 是原版，不含本分支的增强。
- 问题反馈走本仓库 [Issues](https://github.com/tjq99tjq/XMind-rs/issues)；程序内「文件 → 关于」里的仓库、下载、反馈链接都指向本仓库，同时标注上游出处。

## 本分支相对上游新增了什么

下面按能力分类说明，每条都能在 CHANGELOG 里找到对应实现与验证记录。

### 一、文件格式：以 XMind 8（legacy）为准，不再是"能读不能写"

1. **默认保存 XMind 8 格式**：输出 `content.xml` + `meta.xml` + `styles.xml` + `META-INF/manifest.xml`，XMind 8 直接打开；XMind Zen / 2020+ 也能读。
2. **整包保真**：读入时把 `Revisions/*`（修订快照）、`Thumbnails/thumbnail.png`、`styles.xml`、`meta.xml`、`metadata.json` 收进 `Doc::passthrough`，保存时逐字节写回（同名资源跳过）；`<sheet>` 上的 `theme` 属性也一并写出，重开不再回默认配色。实测 13.76MB / 11,491 主题的实盘文档往返前后 41 个条目、36 个修订、缩略图、`styles.xml`(302B)、`meta.xml`(428B) 完全一致。
3. **内嵌图片双向**：读 `<xhtml:img xhtml:src="xap:resources/…">`；写按真实格式（png / jpg / gif / webp / svg，扩展名可疑时按字节头判定）打进 `resources/`，XMind 8 打开能看到图。
4. **内联样式写回 `styles.xml`**：保留主题的 `style-id`，保存时生成 `<style id="xr<主题 id>" type="topic"><topic-properties svg:fill / fo:color / line-color / line-width / fo:font-size / fo:font-weight / fo:font-style / shape-class/></style>` 并塞进 `<automatic-styles>`。属性名取自真实 `.xmind` 样本统计，不是猜的；空壳 `styles.xml`、`<automatic-styles/>` 自闭合两种形态也能正确插入。
5. **任务排期保真**：`org.xmind.ui.taskInfo` 的 `start-date` / `duration` / `predecessors`（含前置任务类型）完整读写，不丢字段。
6. **附件与超链接分流**：`xlink:href` 完整读回，附件主题不再被当成普通 URL 显示；存盘后附件与超链接都不会丢。

### 二、标记体系：143 个图标全量移植

- 从 XMind 8 Update 9 的 `org.xmind.ui.resources` 插件提取 `markerSheet.xml` 与 **143 个标记图标**，编译期内嵌（`assets/markers/` + `build.rs` 生成图标表），不再依赖外部素材。
- 属性面板与右键菜单按 XMind 8 的 **12 个分组**呈现：优先级 / 表情 / 任务进度 / 旗帜 / 星标 / 人物 / 箭头 / 符号 / 月份 / 星期 / 半星 / 其他。
- 每个图标内嵌 16 / 24 / 32 三档（源自官方 `@16`、`@24`、`@16@2x` 三套 PNG），运行时统一取 32px 绘制、画布上约 18pt 缩小呈现，边缘不发虚。
- **分组语义对齐官方**：优先级 / 表情 / 任务进度按 singleton 规则互斥（选新的顶掉旧的），旗帜、星标、人物等组可多选共存。
- **单个标记可删**：属性面板里点一下已设置的标记即移除；右键「标记 → 当前标记」每项带 `✕` 单独删除。
- `Marker::Icon(id)` 承载其余标记，读写按原始 marker id 直通；`gray` / `dark-green` / `dark-gray` 不再被折成 `black`。

### 三、内容元素补齐：附件、录音、剪贴画

- **附件主题**：按 XMind 8 的真实做法实现——附件**就是子主题**，标题取文件名，`xlink:href="xap:attachments/<id>.<ext>"` 指回打进包里的文件，文件本体落在包内 `attachments/`。入口：工具栏「插入 → 附件…」（可多选）、主题右键「附件…」、把文件直接拖进画布挂到选中主题；画布上显示折角纸图标；属性面板给出「打开 / 另存为 / 移除」，右键可「打开附件 / 附件另存为…」。
- **录音备注**：XMind 8 的录音本质是"以 MP3 存成附件子主题"，这里以同一机制落地——「插入 → 录音备注…」选一个 mp3 / wav / m4a / aac / ogg / flac，按附件子主题保存并保留原始音频字节。（实时麦克风采集尚未实现）
- **剪贴画图库**：从 XMind 8 的 `org.xmind.ui.gallery.resources` 提取 45 张素材（同名优先取 `@2x` 高清版，共 223KB，编译期内嵌），「插入 → 剪贴画」打开图库窗口，双击插到选中主题；插入走 `xhtml:img` + 包内资源，与 XMind 8 的「来自剪贴画」一致。

### 四、排期与甘特

- **甘特图视图**：工具栏「甘特图」打开独立窗口，按真实日期排布。排版照 XMind 8 的样子做——两层时间轴（上行「八月 2025」居中月名、下行日号，日号会按每天像素宽度自动跳标或省略）、左侧任务名列 + 「开始」列（只写 `2025-8`）、逐日淡网格与月边界竖线、行间一条细横线；条是 9px 细条，绿=已完成 / 蓝=进行中 / 灰=未开始，红竖线标今天；滑块可调每天像素；鼠标停在条上弹出「开始 → 结束 · 工期 · 进度」卡片。
- **三种改期手势（对齐 XMind 8）**：拖条中间=整体平移（工期不变）；拖条左端=开始日期与工期一起变（右端固定）；拖条右端=只改工期。偏移量按「当前位置 − 按下点」整体换算（不是逐帧累加，拖多少天就是多少天），一整段拖动在撤销栈里只占一条记录。（上游为只读）
- **改期带动下级任务**：拖父任务的结束时间（拖右端或整条平移），其下所有带排期信息的子孙按同一天数整体顺延，多层递归；拖左端只挪开始日期、结束日不动时子孙原地不动。旁支、以及没有排期信息的分组标题都不受影响，改期与连带顺延共用一条撤销记录。
- **依赖连线可直接拖出来**：条两端外侧的小圆点拖到另一条任务的端点即建立关联，按源端/目标端落点自动判定 **FS / SS / FF / SF** 四种类型；已有依赖按「前置接出端 → 本任务接入端」画折线箭头，条上右键可「清除全部前置关联」。
- **依赖驱动推排**：拖前置任务的结束时间，后置任务按依赖自动顺延，并沿链多级传播（前置 +3 天 → 中继 +3 天 → 中继的后续 +3 天）；只做最小值约束，前置提前时不会把后置往回拽。反过来拖后置时，它的开始日期被夹在「前置结束的次日」（FS）或「前置开始日」（SS），拖不到更早、约束拖不破。
- **甘特图导出 PNG / SVG / PDF / Microsoft Project**：窗口左上角「导出 ▾」四档任选。前三种出的图和窗口里同一套排版（两层时间轴、开始列、行线、依赖折线箭头、今天红线都在），固定浅色配色便于打印，PNG 默认 2 倍并自动按像素上限退让；第四档「Microsoft Project（.xml）」导出 MSPDI 格式，Project 双击打开即得任务表、多级大纲、工期与 FS/SS/FF/SF 依赖（`.mpp` 是私有二进制格式，官方交换格式就是这份 XML）。
- **任务信息面板**：开始日期 / 工期 / 前置任务 / 清除排期，写入 `org.xmind.ui.taskInfo`。

### 五、结构与外观

- **结构补到 12 种**：逻辑图（右）、逻辑图（左）、双向导图、组织结构图（上/下）、树形图、时间线、鱼骨图、矩阵图，另补入 `map.clockwise` / `map.anticlockwise` / `map.unbalanced` 三种思维导图变体，结构与 XMind 8 的类名一一对应。括号图 / 圆形图在 XMind 8 的 jar 常量与 `plugin.xml` 里都查不到类名，因此不假装支持。
- 每个主题可单独指定其子级结构，一张图里可混用多种结构。
- 节点形状：圆角 / 直角 / 下划线 / 胶囊 / 椭圆 / 菱形；填充、文字色、边框、字号、加粗、斜体均可节点级覆盖，并存回 `styles.xml`。

### 六、编辑手感对齐 XMind 8

- **空白处拖动 = 框选节点**（带半透明选框）；平移画布改为**按住根节点拖动**（滚轮平移保留）。
- **Shift + 点击 / 框选 = 从锚点到当前的连续区间多选**；**Ctrl + 点击 = 逐个增减**。
- **拖动不碰模型**：拖动时只画跟手的幽灵框与落点提示（绿色横线=插到该节点前/后，绿色方框=成为它的子主题），松手一次性落位并清掉残留偏移，不会拖动过程中反复重排卡顿，也不会几个节点压在一起。
- **多选批量移动**：`Editor::move_many` 整批挂到目标下，顺序按大纲先序保持，祖先与后代同时选中时只移动祖先，一次撤销完成。
- **同级排序**：`Alt+↑` / `Alt+↓` 或右键「排序 → 上移/下移」，根主题与浮动主题不参与。
- **按层级折叠**：折叠到第 N 层（根为第 1 层），「视图」菜单给出全部展开 / 全部收起 / 折叠到第 1–5 层。
- **单击选中修复**：指针释放那一帧取 `pointer.latest_pos()`，不再出现"点了没反应"。

### 七、视图与效率

- **自动编号**：画布按层级显示 `1` / `1.1` / `1.1.1`，只在渲染时加前缀、不写入主题文本；「视图」菜单可关。
- **筛选**：按关键字（含备注）/ 标签 / 标记过滤，只保留命中主题及其祖先链，命中节点的整棵子树保留；「清除筛选」回到全图。
- **格式刷**：右键「格式 → 复制样式」记录主选主题样式，「应用样式到选中」批量刷到其余选中主题（不改文字）。
- **大纲点击跳转**：点大纲条目会把对应主题滚到视口中央，保持当前缩放。
- **多画布**：页签支持新建 / 复制 / 删除 / 重命名。

### 八、稳定性与数据安全

- **自动存档只在真异常时提示**：正常关闭（含「保存并关闭」「不保存，直接关闭」以及文档本就干净时点 ✕）会清空自动存档目录；只有崩溃或被强制结束才会留下存档，下次启动提示「上次退出不是正常关闭（崩溃或被强制结束）」。恢复、点「忽略」或直接关掉提示窗后立即删档，不会每次打开都弹。
- **关闭前确认**：有未保存修改时点 ✕ 先问一句——「保存并关闭 / 不保存，直接关闭 / 取消」。切换文档（打开文件、新建模板）前也会先把当前改动落盘。
- **最近文件立即落盘**：打开 / 另存为 / 点选最近列表后即写 `prefs.json`，关掉再开记录还在，并支持「清除记录」。
- **大文件白屏修复**：加载后置 `pending_fit` 并在超大包围盒（`z_fit < 0.08`）时按 0.6 倍居中，13.76MB / 11,491 主题的图从"空白"变为正常取景。
- **不再附带控制台黑窗**：`windows_subsystem = "windows"`（仅 release），PE 头由 Console 改为 GUI。
- **符号字体回退**：追加 Segoe UI Symbol，工具栏与大纲的 `↩ ↪ ⤢ ☰ ◉ ▶ ⓘ ▾ ▸` 等不再显示成方框；`🗑` 这类 emoji 位图字符改用 `✕`。

### 九、界面规格

- **工具条统一规格**：字号 13、控件高 24、内边距 `(6,3)`、元素间距 `(6,4)`；「文件」「主题风格」菜单与按钮上下对齐，不再错位。
- 缩放比例按钮固定 56 宽（`37%` / `160%` 切换时工具条不跳动）；页签 13 号字、高 20，`＋` / `✕` / `⧉` 统一 22×20；右侧主题计数 12 号并与页签按钮底边对齐；面板标题 13 号加粗；大纲展开箭头改为 14×14 固定区域居中绘制，与 13 号正文基线对齐。
- **深浅界面三档**：`跟随系统` / `深色` / `浅色`，选「跟随系统」时由 `egui::ThemePreference::System` 跟随系统深浅色变化；选择记进 `prefs.json`，大纲与提示文字跟随当前主题。
- **主题风格菜单里的调色板色块**：固定 10×10 精确尺寸、自绘方块（原先用带内边距的按钮占位，方块高低不齐、看着歪）。
- **快捷键符号按编译平台**：Windows / Linux 显示 `Ctrl+Z`、`Ctrl+Shift+Z`，macOS 编译出来显示 `⌘Z`、`⌘⇧Z`；文案以 `⌘` 作占位、`⇧` 在 Windows 上换回 `Shift+`，不会出现 `Ctrl⇧Z` 这种混搭。
- **中 / 英界面切换**。
- **.xmind 默认打开方式**：首次启动若发现 `.xmind` 还不是本程序打开，弹窗问一次（「设为默认」/「以后再说」，问过就不再打扰）；「文件」菜单随时可点「设为 .xmind 默认打开程序」，写 `HKCU\Software\Classes` 下的 ProgId 与关联（不需要管理员权限）。若系统「默认应用」里已被指定成别的程序（`UserChoice` 带哈希、程序改不动），会提示去系统设置里改一次。

## 功能总览（基线能力）

### 编辑
- Tab 建子主题、Enter 建同级、F2/双击就地编辑、Delete 删除（含子树）
- 插入上级主题（把当前主题包一层）、自由主题（浮动节点）
- 撤销 / 重做（120 步）
- 复制 / 剪切 / 粘贴整个子树；粘贴缩进文本自动生成子树

### 内容元素
- 标记（143 个，12 组，见上文）、标签（多色小胶囊）、备注、超链接
- 联系线（任意两主题间曲线、箭头、虚线、标签）
- 外框（同级范围框选 + 标签）、概要（大括号 + 概要主题，可再挂子主题）
- 图片（PNG/JPG/SVG，嵌入包内 `resources/`）、附件、录音备注、剪贴画

### 样式与主题
- 9 套内置主题：经典蓝 / 清新绿 / 樱花粉 / 暗夜 / 商务蓝 / 素雅灰 / 活力橙 / 紫罗兰 / 纯白
- 节点级样式覆盖：填充色、文字色、边框、形状、字号、加粗、斜体

### 视图与效率
- 无限画布：触控板平移、Ctrl+滚轮/双指缩放、适应画布、100%
- 大纲面板（与画布双向同步、可编辑、点击跳转）
- 属性面板（标记 / 样式 / 结构 / 标签 / 备注 / 链接 / 图片 / 附件 / 任务一站式编辑）
- 查找替换（正文 + 备注，逐个跳转 / 全部替换）
- 下钻（聚焦某个分支临时成图，面包屑导航）
- 演示模式（←/→ 按深度优先顺序翻页，其余内容暗化）
- 自动编号、筛选、格式刷、结构折叠、同级排序
- 自动保存与关闭确认（见上文）、最近文件
- 拖入 `.xmind/.md/.opml/.mm/.txt` 文件直接打开

### 文件与导入导出
| 方向 | 格式 |
|---|---|
| 打开 / 保存 | `.xmind`（默认写 XMind 8 legacy：`content.xml` + `styles.xml` + `meta.xml` + `manifest.xml`；也能读 XMind Zen / 2020+ 的 `content.json` 格式） |
| 导入 | Markdown（标题+列表）、OPML、FreeMind `.mm`、缩进纯文本 |
| 导出 | PNG(2x)、SVG、PDF、Markdown、纯文本、OPML、FreeMind、HTML、Word `.docx`、Excel `.xlsx`、Microsoft Project `.xml`（甘特图 MSPDI）；「文件 → 导出 → 导出向导…」是按类分组的格式树（文档 / 甘特图 / 图片 / 其他思维导图文件 / 表格文件，可关键词过滤） |

### 内置模板
空白图、头脑风暴、项目计划、读书笔记、一周安排、会议纪要、时间线、鱼骨图。

## 快速开始

### 直接下载

[本仓库 Releases](https://github.com/tjq99tjq/XMind-rs/releases/latest)（Windows x64 为主要维护平台；macOS / Linux 构建沿用上游脚本）。

### 从源码构建

```bash
# GUI（开发构建）
cargo run -p xmind-app

# GUI（发布构建，推荐日常使用）
cargo build --release -p xmind-app
./target/release/xmind-rs            # 或把二进制加到 /Applications
./target/release/xmind-rs 某文件.xmind  # 直接打开文件
# Linux 构建需要 GTK/图形库依赖：
#   Debian/Ubuntu: sudo apt install libgtk-3-dev libxkbcommon-dev libwayland-dev

# 命令行（无头转换 / 渲染）
cargo run -p xmind-cli -- new -o plan.xmind -t project
cargo run -p xmind-cli -- convert plan.xmind plan.md
cargo run -p xmind-cli -- render plan.xmind -o plan.png --scale 2
cargo run -p xmind-cli -- info plan.xmind
cargo run -p xmind-cli -- templates
```

macOS 首次运行如被 Gatekeeper 拦截：`xattr -cr ./target/release/xmind-rs`。

## 快捷键

下表按 Windows / Linux 的写法：修饰键写 `Ctrl`、Shift 写 `Shift`；macOS 编译出来这两处自动换成 `⌘` 与 `⇧`（`Ctrl+Z` → `⌘Z`、`Ctrl+Shift+Z` → `⌘⇧Z`）。程序内的快捷键窗口同样按编译平台取符号，Windows 上不会出现苹果符号。

| 按键 | 功能 |
|---|---|
| Tab / Enter | 子主题 / 同级主题（并进入编辑） |
| F2 / Space / 双击 | 编辑当前主题 |
| Delete | 删除（含子树） |
| ↑ ↓ / ← → | 同级切换 / 父↔子导航 |
| Alt+↑ / Alt+↓ | 同级上移 / 下移 |
| 右键 | 完整菜单（插入/标记/样式/结构/方向/下钻…） |
| Ctrl+Z / Ctrl+Shift+Z | 撤销 / 重做 |
| Ctrl+C / Ctrl+X / Ctrl+V | 复制 / 剪切 / 粘贴子树 |
| Ctrl+A | 全选 |
| Ctrl+F | 查找替换 |
| Ctrl+S / Ctrl+O / Ctrl+N | 保存 / 打开 / 新建 |
| Ctrl+P | 演示模式 |
| Ctrl +/-/0 | 缩放 / 100% |
| Esc | 取消编辑 / 退出下钻 / 清除选择 |

## 工程结构

```
crates/
  xmind-core/    文档模型 · 12 种布局引擎 · 场景图元 · .xmind 读写（Zen + XMind 8）· 导入导出 · 模板
  xmind-app/     egui 桌面应用（画布交互 / 面板 / 快捷键 / 自动保存 / i18n / 甘特 / 剪贴画 / 文件关联）
  xmind-cli/     无头 CLI（new / convert / render / info）
xtask/           开发与发版工具（`cargo xtask version` / `cargo xtask release`）
```

仓库只保留 Rust 实现：发布流程是 `cargo xtask release --version <版本号>`（改版本 → 编译 → 提交 → 打 tag → 推送 → 建 Release），不再依赖 PowerShell / shell 脚本。

渲染架构：core 产出与渲染器无关的图元列表（Rect/Poly/Circle/Text/Tris/Image），
GUI 用 egui 绘制，PNG/PDF 用 tiny-skia + ab_glyph 栅格化，SVG 直接生成矢量文本 ——
屏幕与导出共享同一套布局与测量逻辑（`TextMeasurer` trait）。

字体：自动发现系统 CJK 字体（macOS: Hiragino Sans GB / PingFang SC，
Windows: 微软雅黑，Linux: Noto Sans CJK），并对无法取轮廓的受保护字体自动跳过。

## 测试

```bash
cargo test --workspace   # 32 项单元/集成测试：树操作、撤销、布局不重叠、格式往返、附件/样式往返、甘特改期·级联·关联·推排、渲染冒烟
```

关键往返验证：13.76MB / 11,491 主题的实盘文档 convert 前后 topics / markers / 条目数 / 修订数 / 缩略图完全一致；另一份带附件的文档 8 个附件 `xlink:href` 与 4 个主题 `style-id` 保留。

## 未实现（与官方 XMind 的差距，诚实列表）

- 云同步 / 多人协作 / 分享链接 / AI —— 订阅功能，明确不做
- 批注（`comments.xml`）、密码保护、打印分页、拼写检查、图例、信息卡 —— 格式或算法尚未取证，未动手
- 直接写 Microsoft Project 的 `.mpp` 二进制 —— 微软未公开该格式规范、无合法写入途径，已改为导出 MSPDI XML（Project 双击可直接打开，内容等价）
- 甘特时间轴单位切换（小时 / 星期 / 月）与左侧任务列表内联编辑 —— 目前固定按天、改期在甘特条上直接拖
- PPTX / CSV 导出（现有导出已覆盖 md / txt / opml / mm / svg / html / png / pdf / docx / xlsx）
- Word / Excel 的**导入**（只做导出）
- 主题内的富文本（局部加粗、局部变色）
- 实时麦克风录音（目前只能把已有音频存成录音备注）
- 演示模式的转场动画 / Pitch 深度定制
- PDF 里的文字为高分辨率位图（未嵌入字体子集，CJK 场景下最稳妥）

## License

MIT（见 [LICENSE](LICENSE)）。上游版权归 woorluo 及贡献者；本分支的改动同样以 MIT 发布，仅供个人学习与使用，与 XMind Ltd. 无关联。
