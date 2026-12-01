//! `.xmind` 的默认打开方式：在本程序里注册 ProgId，并判断当前默认是不是自己。
//!
//! 只写 `HKCU\Software\Classes`，不需要管理员权限。Windows 10/11 的「默认应用」
//! 如果已经被用户明确指定过别的程序（`FileExts\.xmind\UserChoice`，带哈希校验、
//! 无法用程序覆盖），这里只负责把本程序注册成候选，并提示去系统设置里改一次。

pub const PROG_ID: &str = "XMindRS.Document";

#[cfg(windows)]
mod imp {
    use super::PROG_ID;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    /// 别让 `reg.exe` 弹控制台黑框：默认建立会闪一个窗口，
    /// 菜单里每帧查一次的话就是满屏黑框 + 卡死。
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    const EXT_KEY: &str = r"HKCU\Software\Classes\.xmind";
    const PROG_KEY: &str = r"HKCU\Software\Classes\XMindRS.Document";
    const USER_CHOICE: &str =
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.xmind\UserChoice";

    /// 读某个注册表键的值（`name` 为空表示该键的默认值）
    fn reg_value(key: &str, name: &str) -> Option<String> {
        let mut args: Vec<&str> = vec!["query", key];
        if name.is_empty() {
            args.push("/ve");
        } else {
            args.push("/v");
            args.push(name);
        }
        let out = Command::new("reg")
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).replace('\0', "");
        for line in s.lines() {
            for tag in ["REG_EXPAND_SZ", "REG_SZ"] {
                if let Some((_, v)) = line.split_once(tag) {
                    let v = v.trim();
                    // 未设置的默认值会写成 "(value not set)"，不能当成有效的程序 id
                    if !v.is_empty() && v != "(value not set)" && v != "(未设置)" {
                        return Some(v.to_string());
                    }
                }
            }
        }
        None
    }

    fn reg_set(key: &str, value: &str) -> Result<(), String> {
        let st = Command::new("reg")
            .args(["add", key, "/ve", "/d", value, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("调用 reg 失败：{e}"))?;
        if st.success() {
            Ok(())
        } else {
            Err(format!("写入注册表失败（reg 退出码 {:?}）", st.code()))
        }
    }

    /// 系统的「打开方式」会把手动选过的程序记成 `Applications\xxx.exe`，
    /// 这种形式同样要认成本程序，否则每次启动都误报“还不是由本程序打开”。
    fn is_our_progid(prog: &str) -> bool {
        if prog == PROG_ID {
            return true;
        }
        let Some(name) = prog.strip_prefix("Applications\\") else {
            return false;
        };
        let me = match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return false,
        };
        let my_name = me
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.eq_ignore_ascii_case(&my_name) {
            return false;
        }
        // 同名程序可能装在别的目录，能读到注册的启动命令就再核对一次路径
        let key = format!(r"HKCU\Software\Classes\Applications\{name}\shell\open\command");
        match reg_value(&key, "") {
            Some(cmd) => {
                let exe = me.to_string_lossy().to_lowercase();
                cmd.to_lowercase().contains(&exe)
            }
            None => true,
        }
    }

    /// 当前 `.xmind` 的默认打开方式是不是本程序
    pub fn is_default_handler() -> bool {
        // 用户在系统「默认应用」里选过的那一项记在 UserChoice 的 ProgId 上
        if let Some(uc) = reg_value(USER_CHOICE, "ProgId") {
            return is_our_progid(&uc);
        }
        reg_value(EXT_KEY, "")
            .map(|v| is_our_progid(&v))
            .unwrap_or(false)
    }

    /// 用户已经在系统里明确指定了别的程序（这种情况程序改不动，只能引导去系统设置）
    pub fn pinned_to_other() -> bool {
        reg_value(USER_CHOICE, "ProgId")
            .map(|v| !is_our_progid(&v))
            .unwrap_or(false)
    }

    /// 写入 ProgId 与 `.xmind` 关联（写入后双击 .xmind 时「打开方式」里就有本程序）
    pub fn register() -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("取不到程序路径：{e}"))?
            .display()
            .to_string();
        reg_set(PROG_KEY, "XMind 思维图")?;
        reg_set(
            r"HKCU\Software\Classes\XMindRS.Document\DefaultIcon",
            &format!("\"{exe}\",0"),
        )?;
        reg_set(
            r"HKCU\Software\Classes\XMindRS.Document\shell\open\command",
            &format!("\"{exe}\" \"%1\""),
        )?;
        reg_set(EXT_KEY, PROG_ID)?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_default_handler() -> bool {
        true
    }
    pub fn pinned_to_other() -> bool {
        false
    }
    pub fn register() -> Result<(), String> {
        Err("当前平台暂不支持自动设置默认打开方式".to_string())
    }
}

pub use imp::{is_default_handler, pinned_to_other, register};
