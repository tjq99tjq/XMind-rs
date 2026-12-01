//! 仓库自带的开发/发版工具，纯 Rust 实现（替代原来的 PowerShell 脚本）。
//!
//! ```text
//! cargo xtask version
//! cargo xtask release --version 0.3.1 [--notes notes.md] [--proxy http://127.0.0.1:7897]
//!                      [--repo owner/name] [--skip-push]
//! ```
//!
//! release 做五件事：改版本号并编译 → git 提交 → 打 tag → 推送 → 建 GitHub Release
//! （产物由 CI 自动灌进去）。前置：`CHANGELOG.md` 里已经有 `## [版本]` 段。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn main() {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "help".to_string());
    let mut opts: Vec<(String, String)> = Vec::new();
    while let Some(a) = args.next() {
        if let Some(rest) = a.strip_prefix("--") {
            match rest.split_once('=') {
                Some((k, v)) => opts.push((k.to_string(), v.to_string())),
                None => {
                    let v = args.next().unwrap_or_default();
                    opts.push((rest.to_string(), v));
                }
            }
        }
    }
    let get = |k: &str| opts.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone());

    let root = root_dir();
    let out: Result<(), String> = match cmd.as_str() {
        "version" => workspace_version(&root).map(|v| println!("{v}")),
        "release" => match get("version") {
            Some(v) => release(&root, &v, get("notes"), get("proxy"), get("repo"), opts.iter().any(|(k, _)| k == "skip-push")),
            None => Err("缺少 --version".to_string()),
        },
        _ => {
            println!("用法：");
            println!("  cargo xtask version");
            println!("  cargo xtask release --version 0.3.1 [--notes notes.md] [--proxy http://127.0.0.1:7897] [--repo owner/name] [--skip-push]");
            Ok(())
        }
    };
    if let Err(e) = out {
        eprintln!("失败：{e}");
        std::process::exit(1);
    }
}

fn root_dir() -> PathBuf {
    // xtask 的 CARGO_MANIFEST_DIR 是 <root>/xtask
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("写 {} 失败：{e}", path.display()))
}

/// 取 `[workspace.package]` 里的 version
fn workspace_version(root: &Path) -> Result<String, String> {
    let toml = read(&root.join("Cargo.toml"))?;
    let mut in_pkg = false;
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[workspace.package]";
            continue;
        }
        if in_pkg {
            if let Some(v) = t.strip_prefix("version") {
                if let Some(v) = v.trim_start().strip_prefix('=') {
                    return Ok(v.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    Err("Cargo.toml 里找不到 [workspace.package] version".to_string())
}

fn set_version(root: &Path, version: &str) -> Result<(), String> {
    let path = root.join("Cargo.toml");
    let toml = read(&path)?;
    let mut in_pkg = false;
    let mut out = String::with_capacity(toml.len());
    let mut hit = false;
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[workspace.package]";
        }
        if in_pkg && !hit && t.starts_with("version") && t.contains('=') {
            out.push_str(&format!("version = \"{version}\""));
            out.push('\n');
            hit = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !hit {
        return Err("Cargo.toml 里找不到 [workspace.package] 的 version 行".to_string());
    }
    write(&path, &out)
}

fn run(cwd: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    let shown = format!("{program} {}", args.join(" "));
    println!("$ {shown}");
    let st = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("启动 {program} 失败：{e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("{shown} 退出码 {:?}", st.code()))
    }
}

fn release(
    root: &Path,
    version: &str,
    notes: Option<String>,
    proxy: Option<String>,
    repo: Option<String>,
    skip_push: bool,
) -> Result<(), String> {
    let tag = format!("v{version}");
    let repo = repo.unwrap_or_else(|| "tjq99tjq/XMind-rs".to_string());

    // 0. 发版前先看日志有没有这一段，免得 tag 打出去才发现版本说明缺失
    let changelog = read(&root.join("CHANGELOG.md"))?;
    if !changelog.contains(&format!("## [{version}]")) {
        return Err(format!("CHANGELOG.md 里没有 `## [{version}]` 段，先补日志再发版"));
    }

    // 1. 版本号 + 编译
    set_version(root, version)?;
    run(root, "cargo", &["build", "--release", "-p", "xmind-app", "-p", "xmind-cli"])?;

    // 2. 提交（上次发到一半中断、这次没有新改动时不报错）
    run(root, "git", &["add", "-A"])?;
    let staged = Command::new("git")
        .args(["diff", "--cached", "--quiet"])
        .current_dir(root)
        .output()
        .map(|o| !o.status.success())
        .unwrap_or(true);
    if staged {
        run(root, "git", &["commit", "-m", &format!("chore(release): {version}")])?;
    } else {
        println!("没有需要提交的改动，跳过提交");
    }

    // 3. tag（已存在就跳过，方便推送中断后重试）
    let tag_exists = Command::new("git")
        .args(["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}")])
        .current_dir(root)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if tag_exists {
        println!("tag {tag} 已存在，跳过创建");
    } else {
        run(root, "git", &["tag", "-a", &tag, "-m", &tag])?;
    }

    if skip_push {
        println!("已跳过推送（--skip-push），本地 tag 已建：{tag}");
        return Ok(());
    }

    // 4. 推送 main 与 tag（可选走代理）
    let mut base: Vec<String> = Vec::new();
    if let Some(p) = &proxy {
        base.push("-c".into());
        base.push(format!("http.proxy={p}"));
    }
    let push_main: Vec<&str> = base
        .iter()
        .map(|s| s.as_str())
        .chain(["push", "origin", "main"])
        .collect();
    run(root, "git", &push_main)?;
    let push_tag: Vec<&str> = base
        .iter()
        .map(|s| s.as_str())
        .chain(["push", "origin", tag.as_str()])
        .collect();
    run(root, "git", &push_tag)?;

    // 5. 建 Release（token 复用 git 里已登录的 GitHub 凭据）
    let token = gh_token().ok_or("取不到 GitHub 凭据，先手动 git push 一次完成登录")?;
    let gh = gh_exe();
    // 直接 spawn，别拼命令行走 cmd /C —— 带引号的绝对路径会被 cmd 当成命令名，
    // 报 "'\"C:\Program Files\GitHub CLI\gh.exe\"' 不是内部或外部命令"。
    let mut c = Command::new(&gh);
    c.arg("release")
        .arg("create")
        .arg(&tag)
        .arg("--repo")
        .arg(&repo)
        .arg("--title")
        .arg(&tag)
        .arg("--verify-tag")
        .current_dir(root)
        .env("GH_TOKEN", token);
    match &notes {
        Some(f) => {
            c.arg("--notes-file").arg(f);
        }
        None => {
            c.arg("--notes").arg(format!("见 CHANGELOG.md 的 {version} 段"));
        }
    }
    println!("$ {gh} release create {tag} --repo {repo} --notes-file …");
    let st = c.status().map_err(|e| format!("启动 gh 失败：{e}"))?;
    if !st.success() {
        return Err(format!("创建 Release 失败（退出码 {:?}）", st.code()));
    }

    println!("发布完成：https://github.com/{repo}/releases/tag/{tag}");
    println!("等 CI 出包后用 `gh release view {tag}` 核对产物是否齐全");
    Ok(())
}

/// 从 git 凭据管理器里取 GitHub token（等价于 `git credential fill`）
fn gh_token() -> Option<String> {
    let mut c = Command::new("git")
        .args(["credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(si) = c.stdin.as_mut() {
        let _ = si.write_all(b"protocol=https\nhost=github.com\n\n");
    }
    let out = c.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.lines()
        .find_map(|l| l.strip_prefix("password="))
        .map(|v| v.trim().to_string())
}

fn gh_exe() -> String {
    let p = r"C:\Program Files\GitHub CLI\gh.exe";
    if Path::new(p).exists() {
        p.to_string()
    } else {
        "gh".to_string()
    }
}
