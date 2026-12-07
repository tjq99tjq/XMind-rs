# XMind-RS

用 Rust 写的开源思维导图，完全本地运行：无账号、无订阅、无遥测。

默认保存为 **XMind 8 格式**，存出来的文件用 XMind 8 双击就能打开；官方 XMind（Zen / 2020+）的文件也能打开。

> 与 XMind Ltd. 无关联，"XMind" 只用于说明文件格式兼容性。

![项目计划示例](docs/screenshot-project.png)

## 下载

到 [Releases](https://github.com/tjq99tjq/XMind-rs/releases/latest) 下载对应平台的包，解压后双击 `xmind-rs.exe` 即可，**单文件、免安装、不需要账号**。

- **Windows x64**：Win10 / 11 直接运行。若提示缺少 `VCRUNTIME140.dll`，装一次微软 VC++ 2015-2022 x64 运行库。
- **Linux**：需要 `libgtk-3`、`libxkbcommon`、`libwayland` 与中文字体（如 `fonts-noto-cjk`）。
- 压缩包里同时有 `xmind-cli`，是无界面的命令行版，用法见下文。

## 功能

**编辑**

- Tab 建子主题、Enter 建同级、F2 或双击就地编辑、Delete 删除整棵子树
- 插入上级主题、自由主题（浮动节点）
- 撤销 / 重做 120 步，复制 / 剪切 / 粘贴整棵子树
- 拖动节点调整位置与层级；空白处拖动框选，Ctrl 点击逐个多选，Shift 点击连续多选

**内容**

- 标记 143 个，按优先级 / 表情 / 任务进度 / 旗帜 / 星标 / 人物 / 箭头 / 符号 / 月份 / 星期 / 半星 / 其他 12 组呈现
- 标签、备注、超链接、联系线、外框、概要、图片、附件、录音备注（存音频文件）、剪贴画（45 张）
- 内置 9 套主题：经典蓝 / 清新绿 / 樱花粉 / 暗夜 / 商务蓝 / 素雅灰 / 活力橙 / 紫罗兰 / 纯白
- 节点级样式：填充、文字色、边框、形状、字号、加粗、斜体

**结构**

- 逻辑图（左右）、双向导图、组织结构图（上下）、树形图、时间线、鱼骨图、矩阵图、三种思维导图变体，共 12 种
- 每个主题可单独指定子级结构，一张图里能混用

**排期与甘特图**

- 甘特窗口按真实日期排布，两层时间轴、任务名列与开始列，绿=已完成 / 蓝=进行中 / 灰=未开始，红线标今天
- 拖条中间整体平移、拖左端改开始（右端不动）、拖右端只改工期；一整段拖动只占一条撤销记录
- 拖父任务结束时间，带排期的子孙自动顺延；拖前置任务，后置任务按依赖推排，只延时、不提前
- 条两端圆点拖出来即建 FS / SS / FF / SF 关联，已有依赖画折线箭头
- 可导出 PNG / SVG / PDF / Microsoft Project（`.xml`，Project 双击即可打开）

**视图与效率**

- 无限画布、适应画布、缩放，大纲面板与画布双向同步
- 属性面板一站式编辑标记 / 样式 / 结构 / 标签 / 备注 / 链接 / 图片 / 附件 / 任务
- 查找替换、下钻、演示模式、自动编号、筛选、格式刷、同级排序、按层级折叠
- 多画布页签，中英文界面切换，跟随系统 / 深色 / 浅色三档
- 自动存档、关闭前确认、最近文件；拖入 `.xmind/.md/.opml/.mm/.txt` 直接打开
- 首次启动可一键把 `.xmind` 设为本程序打开（写 HKCU，不需要管理员）

## 文件格式

| 方向 | 支持 |
|---|---|
| 打开 / 保存 | `.xmind`（默认写 XMind 8 格式；也能读 Zen / 2020+ 格式） |
| 导入 | Markdown、OPML、FreeMind `.mm`、缩进纯文本 |
| 导出 | PNG、SVG、PDF、Markdown、纯文本、OPML、FreeMind、HTML、Word `.docx`、Excel `.xlsx`、Microsoft Project `.xml` |

「文件 → 导出 → 导出向导…」是按类型分组的格式树（文档 / 甘特图 / 图片 / 其他思维导图文件 / 表格），可按关键词过滤。

## 快捷键

下表是 Windows / Linux 写法；macOS 上 `Ctrl` 换成 `⌘`、`Shift` 换成 `⇧`。

| 按键 | 功能 |
|---|---|
| Tab / Enter | 子主题 / 同级主题（并进入编辑） |
| F2 / Space / 双击 | 编辑当前主题 |
| Delete | 删除（含子树） |
| ↑ ↓ / ← → | 同级切换 / 父↔子导航 |
| Alt+↑ / Alt+↓ | 同级上移 / 下移 |
| 右键 | 完整菜单（插入 / 标记 / 样式 / 结构 / 下钻…） |
| Ctrl+Z / Ctrl+Shift+Z | 撤销 / 重做 |
| Ctrl+C / Ctrl+X / Ctrl+V | 复制 / 剪切 / 粘贴子树 |
| Ctrl+A / Ctrl+F | 全选 / 查找替换 |
| Ctrl+S / Ctrl+O / Ctrl+N | 保存 / 打开 / 新建 |
| Ctrl+P | 演示模式 |
| Ctrl +/- / Ctrl+0 | 缩放 / 100% |
| Esc | 取消编辑 / 退出下钻 / 清除选择 |

## 命令行

```bash
xmind-cli new -o plan.xmind -t project      # 从模板新建
xmind-cli convert plan.xmind plan.md        # 格式互转
xmind-cli render plan.xmind -o plan.png     # 无头渲染 PNG / SVG / PDF
xmind-cli info plan.xmind                   # 查看文档统计
xmind-cli templates                         # 列出内置模板
```

## 从源码构建

```bash
cargo build --release -p xmind-app -p xmind-cli
# 产物：target/release/xmind-rs(.exe)、xmind-cli(.exe)
```

Linux 额外需要 `libgtk-3-dev libxkbcommon-dev libwayland-dev`。macOS 首次运行若被 Gatekeeper 拦，执行 `xattr -cr <程序路径>`。

## 与上游的关系

本仓库 fork 自 [wooluo/XMind-rs](https://github.com/wooluo/XMind-rs)（原作者 wooluo，MIT 许可），沿用三 crate 架构。本分支的改动集中在 XMind 8 格式兼容、编辑手感、排期与甘特、稳定性，逐条记录在 [CHANGELOG.md](CHANGELOG.md)。下载与反馈请走本仓库。

## 未实现

- 云同步、多人协作、分享链接、AI：订阅功能，明确不做
- 批注、密码保护、打印分页、拼写检查、图例、信息卡
- 直接写 `.mpp` 二进制（微软未公开规范），已改为导出 MSPDI XML
- 甘特时间轴单位切换（小时 / 星期 / 月）、甘特左侧任务列表内联编辑
- PPTX / CSV 导出，Word / Excel 导入，主题内富文本，实时麦克风录音
- 演示模式转场动画；PDF 里的文字是位图（未嵌字体子集）

## Code signing policy

Windows 发布包里的 `xmind-rs.exe` 与 `xmind-cli.exe` 由本仓库的 GitHub Actions 直接构建并做 Authenticode 签名：签名对象只可能是某个 tag 的源码在 CI 上产出的二进制，签名请求与具体 commit 绑定，任何人都能在 Actions 的运行记录里查到对应的构建与签名步骤。

签名请求由维护者（`@tjq99tjq`）在流水线提交，经项目审批人复核后放行；签名失败或校验不通过时流水线直接终止，不会把未签名的包发出去。

Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## License

MIT，见 [LICENSE](LICENSE)。上游版权归 wooluo 及贡献者。
