//! Mods: small text files in %APPDATA%\WinRust\mods\*.txt that add hotkeys, search-card commands and programs to start
//! at logon. This fork has no mod store: a mod is a file the user puts into that folder.
//!
//! ```text
//! # Quick terminal
//! hotkey Win+Shift+T = wt.exe
//! command Restart Wi-Fi = netsh interface set interface "Wi-Fi" disable
//! startup Clipboard tool = ditto.exe
//! ```
//!
//! rs-launcher reads them (with the user's own rights, never elevated) each time the card opens.
use std::path::PathBuf;

#[derive(Debug, PartialEq, Clone)]
pub enum Mod {
    /// RegisterHotKey modifiers (MOD_ALT 1, MOD_CONTROL 2, MOD_SHIFT 4, MOD_WIN 8), virtual key, command line.
    Hotkey { mods: u32, vk: u32, cmd: String },
    Command { name: String, cmd: String },
    /// Started once when the search card starts (at logon).
    Startup { name: String, cmd: String },
}

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"WinRust\mods"))
}

/// Every mod line of every file, files in name order. Bad lines are skipped.
pub fn load() -> Vec<Mod> {
    let Some(d) = dir() else { return vec![] };
    let mut files: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))).collect();
    files.sort();
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| parse(&t)).collect()
}

pub fn parse(text: &str) -> Vec<Mod> {
    text.lines().filter_map(line).collect()
}

fn line(l: &str) -> Option<Mod> {
    let l = l.trim().trim_start_matches('\u{FEFF}');
    let (kind, rest) = l.split_once(char::is_whitespace)?;
    let (what, cmd) = rest.split_once('=')?;
    let (what, cmd) = (what.trim(), cmd.trim());
    if cmd.is_empty() || what.is_empty() {
        return None;
    }
    match kind.to_ascii_lowercase().as_str() {
        "hotkey" => combo(what).map(|(mods, vk)| Mod::Hotkey { mods, vk, cmd: cmd.into() }),
        "command" => Some(Mod::Command { name: what.into(), cmd: cmd.into() }),
        "startup" => Some(Mod::Startup { name: what.into(), cmd: cmd.into() }),
        _ => None,
    }
}

/// "Win+Shift+T" → (MOD_WIN | MOD_SHIFT, 'T'). At least one modifier: a bare key would be taken from every app.
pub fn combo(s: &str) -> Option<(u32, u32)> {
    let sc = crate::shortcuts::Shortcut::parse(s, true)?;
    (sc.mods != 0 && !sc.is_none()).then_some((sc.mods, sc.vk))
}

/// A text file over HTTPS with the curl.exe that ships with Windows 10 1803+ (no window, 15 s at most).
pub fn fetch(url: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let curl = PathBuf::from(std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\curl.exe");
    let o = std::process::Command::new(curl).args(["-fsSL", "--max-time", "15", "--proto", "=https", url]).creation_flags(0x0800_0000).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let m = parse("# comment\nhotkey Win+Shift+T = wt.exe\ncommand Restart Wi-Fi = netsh a = b\nhotkey T = x\nbogus line\ncommand = x\nstartup Tool = t.exe\n");
        assert_eq!(
            m,
            vec![
                Mod::Hotkey { mods: 12, vk: b'T' as u32, cmd: "wt.exe".into() },
                Mod::Command { name: "Restart Wi-Fi".into(), cmd: "netsh a = b".into() },
                Mod::Startup { name: "Tool".into(), cmd: "t.exe".into() },
            ]
        );
    }

    #[test]
    fn combos() {
        assert_eq!(combo("Ctrl+Alt+F5"), Some((3, 0x74)));
        assert_eq!(combo("win+space"), Some((8, 0x20)));
        assert_eq!(combo("Win+A+B"), None);
        assert_eq!(combo("Q"), None);
    }
}
