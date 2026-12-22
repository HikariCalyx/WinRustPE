//! Default component selection for the installer window and `install all`.

pub(crate) const RUST_EXPLORER: &str = "rust-explorer";
pub(crate) const RECOMMENDED: &str = "recommended";

/// What "Recommended" installs. Normally the tools that replace nothing. In WinPE, where the shell is ours anyway, the whole
/// desktop: taskbar, Explorer replacement, Task Manager, disk analysis, photo viewer, Settings, Shortcuts, file manager.
pub(crate) fn is_recommended(name: &str, winpe: bool) -> bool {
    if winpe {
        matches!(name, "topbar" | RUST_EXPLORER | "rtaskmgr-win32" | "wiztree" | "photoview" | "rust-settings" | "rust-shortcuts" | "rust-explorer-app")
    } else {
        matches!(name, "wiztree" | "photoview" | "rust-settings")
    }
}

pub(crate) fn selected_by_default(name: &str, installed: bool) -> bool {
    name != RUST_EXPLORER || installed
}

/// Resolve explicit names and "all" in installer table order, regardless of the argument order.
/// `all` is the default components, `recommended` is what the window's "Recommended" choice installs here.
pub(crate) fn install_order<'a, I: Iterator<Item = usize>, R: Iterator<Item = usize>>(
    names: &[&'a str],
    defaults: impl Fn() -> I,
    recommended: impl Fn() -> R,
    find: impl Fn(&str) -> Option<usize>,
) -> Result<Vec<usize>, &'a str> {
    let mut indices = Vec::new();
    for &name in names {
        if name == "all" {
            indices.extend(defaults());
        } else if name == RECOMMENDED {
            indices.extend(recommended());
        } else {
            indices.push(find(name).ok_or(name)?);
        }
    }
    indices.sort_unstable();
    indices.dedup();
    Ok(indices)
}

/// What the window's button does with the switches: (to remove, to install). A switch says "I want this installed", so
/// only the difference is touched. `rows` is in install order; removal runs backwards (rust-explorer before topbar).
pub(crate) fn plan(rows: &[usize], installed: impl Fn(usize) -> bool, wanted: impl Fn(usize) -> bool) -> (Vec<usize>, Vec<usize>) {
    let remove = rows.iter().rev().copied().filter(|&i| installed(i) && !wanted(i)).collect();
    let install = rows.iter().copied().filter(|&i| !installed(i) && wanted(i)).collect();
    (remove, install)
}

/// A switch that drags another along: rust-explorer needs topbar (on pulls topbar on, topbar off pulls rust-explorer off).
pub(crate) fn linked(name: &str, on: bool) -> Option<(&'static str, bool)> {
    match (name, on) {
        (RUST_EXPLORER, true) => Some(("topbar", true)),
        ("topbar", false) => Some((RUST_EXPLORER, false)),
        _ => None,
    }
}

/// The window's "Recommended" choice: the tools that replace nothing. (the ones to add, true when all of them are
/// already there and the list is the installed ones instead).
pub(crate) fn safe_plan<'a>(components: impl IntoIterator<Item = (usize, &'a str, bool)>, winpe: bool) -> (Vec<usize>, bool) {
    let mut add = Vec::new();
    let mut installed = Vec::new();
    for (index, name, is_installed) in components {
        if is_recommended(name, winpe) {
            if is_installed {
                installed.push(index);
            } else {
                add.push(index);
            }
        }
    }
    if add.is_empty() { (installed, true) } else { (add, false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_order_expands_defaults_and_deduplicates_in_table_order() {
        let plugins = ["rust-search", "topbar", RUST_EXPLORER, "purge"];
        let defaults = || [0, 1].into_iter();
        let recommended = || [3, 1].into_iter();
        let find = |name: &str| plugins.iter().position(|&plugin| plugin == name);
        assert_eq!(install_order(&[RUST_EXPLORER, "all", "topbar"], defaults, recommended, find), Ok(vec![0, 1, 2]));
        assert_eq!(install_order(&["purge", "unknown"], defaults, recommended, find), Err("unknown"));
        assert_eq!(install_order(&[RECOMMENDED, "rust-search"], defaults, recommended, find), Ok(vec![0, 1, 3]));
    }

    #[test]
    fn plan_touches_only_the_difference() {
        // 0 installed+wanted, 1 installed+unwanted, 2 new+wanted, 3 new+unwanted, 4 installed+unwanted
        let inst = [true, true, false, false, true];
        let want = [true, false, true, false, false];
        let (rm, add) = plan(&[0, 1, 2, 3, 4], |i| inst[i], |i| want[i]);
        assert_eq!(rm, vec![4, 1]); // backwards
        assert_eq!(add, vec![2]);
    }

    #[test]
    fn explorer_and_topbar_go_together() {
        assert_eq!(linked(RUST_EXPLORER, true), Some(("topbar", true)));
        assert_eq!(linked("topbar", false), Some((RUST_EXPLORER, false)));
        assert_eq!(linked("topbar", true), None);
    }

    #[test]
    fn fresh_install_does_not_replace_explorer_by_default() {
        assert!(!selected_by_default(RUST_EXPLORER, false));
        assert!(selected_by_default("topbar", false));
        assert!(selected_by_default("rust-search", false));
    }

    #[test]
    fn existing_rust_explorer_is_selected_for_gui_updates() {
        assert!(selected_by_default(RUST_EXPLORER, true));
    }

    #[test]
    fn recommended_only_adds_the_tools_that_replace_nothing() {
        let names = [
            "rust-search", "rtaskmgr-win32", "topbar", RUST_EXPLORER, "wiztree", "photoview",
            "rust-settings", "debloat", "purge", "future-plugin",
        ];
        let plan = |installed: &[usize]| safe_plan(
            names.into_iter().enumerate().map(|(i, name)| (i, name, installed.contains(&i))), false
        );
        assert_eq!(plan(&[]), (vec![4, 5, 6], false));
        assert_eq!(plan(&[0, 1, 2, 3, 4, 7, 8]), (vec![5, 6], false));
        assert_eq!(plan(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]), (vec![4, 5, 6], true));
    }

    #[test]
    fn winpe_recommended_is_the_whole_desktop() {
        let names = [
            "rust-search", "rtaskmgr-win32", "topbar", RUST_EXPLORER, "wiztree", "photoview",
            "rust-settings", "rust-shortcuts", "wintools", "debloat", "purge", "rust-explorer-app",
        ];
        let plan = |installed: &[usize]| safe_plan(
            names.into_iter().enumerate().map(|(i, name)| (i, name, installed.contains(&i))), true
        );
        // table order: topbar (2) comes before rust-explorer (3); search, wintools, debloat and purge are never part of it
        assert_eq!(plan(&[]), (vec![1, 2, 3, 4, 5, 6, 7, 11], false));
        assert_eq!(plan(&[1, 2, 3, 4, 5, 6, 7, 11]), (vec![1, 2, 3, 4, 5, 6, 7, 11], true));
        assert_eq!(plan(&[2]).0, vec![1, 3, 4, 5, 6, 7, 11]);
    }
}