# 发布与日志维护

本仓库是 `wooluo/XMind-rs` 的分支，版本节奏与日志只在本仓库内维护。

## 版本号唯一来源

`Cargo.toml` 的 `[workspace.package] version`，三个 crate 均通过 `version.workspace = true` 继承，**不要单独改 crate 级版本**。

改完版本必须让 `Cargo.lock` 同步：

```bash
cargo build --release -p xmind-app -p xmind-cli
```

CI 使用 `cargo build --release --locked`，`Cargo.lock` 里 workspace 成员仍是旧版本号会直接构建失败。

## 每次改动的固定流程

1. 改代码，本地编译通过。
2. 在 `CHANGELOG.md` 的 `## [未发布]` 下追加条目，按「新增 / 变更 / 修复 / 移除 / 已知限制 / 验证」分类；同一问题反复修的合并为一条，不重复堆条目。
3. 涉及行为变化的，同步更新 README 的功能说明。
4. 提交：`git commit`，类型前缀用 `feat` / `fix` / `chore` / `docs`。一次逻辑改动一个提交，不把无关格式化混进来。
5. 需要给用户验证的版本才发 Release；日常迭代只进 `main`。

## 发版步骤

1. 把 `## [未发布]` 整段移到 `## [X.Y.Z] - YYYY-MM-DD`，`未发布` 复位为「_暂无_」。
2. 递增 `Cargo.toml` 版本，重新构建刷新 `Cargo.lock`，提交（建议 `chore(release): X.Y.Z`）。
3. 打 annotated tag 并推送：

```bash
git tag -a vX.Y.Z -m "vX.Y.Z：<一句话要点>"
git push origin main vX.Y.Z
```

4. 推 tag 会触发 `.github/workflows/release-build.yml`，按矩阵构建并打包 `XMind-RS-<tag>-<平台>.zip`（内含原始名 `xmind-rs` / `xmind-rs.exe` 与 `xmind-cli`），生成 `.sha256` 后自动上传到 Release。

   当前矩阵只有 **Windows-x86_64** 与 **Linux-x86_64**：本 fork 环境下 macOS runner 不可用（报 `configuration 'macos-14-arm64-us-default' is not supported`），`macos-14` 项以注释形式留在文件里，在支持 macOS runner 的账号下取消注释即可恢复（注意 `matrix.include` 不能写成"先 include 再 exclude 同一项"，GitHub 会判为 workflow 解析失败）。

   注意：`gh release upload` 要求 Release 已存在，所以 **先建 Release 再等 CI 上传**：

```bash
gh release create vX.Y.Z --repo tjq99tjq/XMind-rs \
  --title "vX.Y.Z — <标题>" --notes-file notes.md --verify-tag
```

5. 产物全部就位后 `gh release view vX.Y.Z` 核对 assets 数量与平台是否齐全。

## 一键发版（纯 Rust）

上面 1–4 步由仓库自带的 `xtask` 一次做完（改版本 → 编译刷新 lock → 提交 → tag → 推送 → 建 Release）：

```bash
cargo xtask release --version X.Y.Z --notes notes.md --proxy http://127.0.0.1:7897
```

`cargo xtask` 的别名定义在 `.cargo/config.toml`（`[alias] xtask = "run --package xtask --"`），没有它就得写 `cargo run -p xtask -- release …`。发版前它先校验 `CHANGELOG.md` 里已有 `## [X.Y.Z]` 段，没有就直接拒绝；GitHub 凭据从 `git credential fill` 自动读取（本机 Git 凭据管理器里已保存登录，无需再要 token），`--proxy` 在网络慢时指定本地代理。中途断了可以原地重跑：没有新改动会跳过提交，tag 已存在会跳过创建，只补剩下的推送 / 建 Release。

## Windows 代码签名（SignPath 开源免费）

裸 exe 没有签名、下载量又是零，Defender / SmartScreen 会给 `Trojan:Win32/Wacatac.B!ml` 这类启发式判词（`!ml` 即机器学习误判）。CI 里已接好 SignPath，但需要先在 SignPath 侧建好项目并回填 GitHub 配置，**没配之前签名步骤自动跳过，出包流程不变**。

SignPath 侧一次性配置：

1. 用 GitHub 账号注册 <https://signpath.io>，在 [SignPath Foundation](https://signpath.org/) 申请开源免费额度（仓库公开、许可证为 OSI 认可即符合，本项目是 MIT）。
2. 新建 Organization → Project（slug 例如 `xmind-rs`），把 GitHub.com 这个 Trusted Build System 关联到项目。
3. 建 Artifact Configuration，slug 例如 `windows-exe`，内容直接抄仓库里的 `.github/signpath/artifact-configuration.xml`。
4. 建 Signing Policy，slug 例如 `release-signing`，发布者选 `github.com`（自动发布，不卡人工审批）。
5. 个人设置里生成 API Token（对该项目有 submitter 权限）。

GitHub 侧回填（Settings → Secrets and variables → Actions）：

- Secret：`SIGNPATH_API_TOKEN`
- Variables：`SIGNPATH_ORGANIZATION_ID`、`SIGNPATH_PROJECT_SLUG`、`SIGNPATH_SIGNING_POLICY_SLUG`、`SIGNPATH_ARTIFACT_CONFIG_SLUG`

配好后 CI 的行为：Windows 编译完先把两个 exe 作为 artifact 上传 → 交 SignPath 签 → 用签好的覆盖 → `Get-AuthenticodeSignature` 校验 `Status = Valid` 才继续打 zip，校验不过直接失败，不会把未签名包发出去。

签名证书由 SignPath 提供，对 SmartScreen 是「已验证发布者」；信誉仍需随下载量积累，头几次下载别人仍可能看到提示，但 Defender 的 `!ml` 启发式误报会消失。

## 本机认证现状

- `git push` 依赖 Windows 凭据管理器里的 GitHub 凭据（GCM），首次推送会弹窗登录一次，之后自动复用。
- `gh` 未做持久 `auth login`（本机令牌缺 `read:org` 会导致 `gh auth login` 被拒），发布时用 `git credential fill` 取同一份凭据注入 `GH_TOKEN` 环境变量即可，`gh api` / `gh release` 全部可用。

## 手动重建 / 补产物

```bash
gh workflow run release-build --repo tjq99tjq/XMind-rs -f tag=vX.Y.Z
```

fork 仓库的 Actions 默认可能未启用，用 `gh api -X PUT repos/<owner>/<repo>/actions/permissions -F enabled=true` 打开。

## 日志的红线

- 「已知限制」必须如实写：PPTX / CSV 导出、Word / Excel 的导入、`.mpp` 二进制写入、甘特时间轴单位切换（小时 / 星期 / 月）与左侧任务内联编辑都还没做。用户按实际数据决策，掩盖限制比承认限制代价大得多。
- 「验证」只写实测数字与结论，不写预期值；改了功能但没复测的既有数字，要么重测要么标注测于哪个版本。
