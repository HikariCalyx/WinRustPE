//! topbar and rust-explorer: no shortcut arrow and no UAC shield on icons. Both plugins share one journal, so the original
//! values come back only when the last of the two is removed.
use crate::*;
use super::blank_ico::blank_ico;

const KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";
/// Shell Icons values: 29 is the shortcut arrow, 77 the UAC shield. Each is replaced by a transparent icon.
const OVERLAYS: [&str; 2] = ["29", "77"];

/// In Program Files (admin-only): the shell loads this file for every icon, so a user must not be able to replace it.
fn ico_path() -> PathBuf {
    program_files().join(r"WinRust\blank.ico")
}

fn journal() -> Result<Journal, String> {
    Journal::open("shell-icons", Vec::new)
}

/// Takes effect when the shell next builds its icon list: after the next sign-in.
pub(crate) fn hide_overlays() -> Result<(), String> {
    let j = journal()?;
    let ico = ico_path();
    fs::create_dir_all(ico.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&ico, blank_ico()).map_err(|e| format!("{}: {e}", ico.display()))?;
    for n in OVERLAYS {
        j.set_reg(KEY, n, "REG_SZ", &format!("{},0", ico.display()))?;
    }
    Ok(())
}

/// `other_installed`: the other plugin that hides the overlays is still there, so they stay hidden.
pub(crate) fn show_overlays(other_installed: bool) -> Result<(), String> {
    if other_installed {
        return Ok(());
    }
    journal()?.undo()?;
    let _ = fs::remove_file(ico_path());
    let _ = fs::remove_dir(ico_path().parent().unwrap()); // only when empty
    Ok(())
}

pub(crate) fn hide_overlays_soft() {
    soft(t!("значки ярлыков и щита UAC не скрыты", "the shortcut arrow and UAC shield were not hidden"), hide_overlays());
}

pub(crate) fn show_overlays_soft(other_installed: bool) {
    soft(t!("значки ярлыков и щита UAC не возвращены", "the shortcut arrow and UAC shield were not restored"), show_overlays(other_installed));
}
