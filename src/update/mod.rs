//! The installer's own copy in Program Files and its "Installed apps" entry. This fork has no automatic updates: no
//! scheduled task, no check against a release feed, nothing that replaces installed files by itself.
use crate::*;
mod version;
use i18n::install::{ARP_KEY as ARP, home, self_exe, version_file};
use version::marker_outdated;

/// The scheduled task older versions registered; it is deleted wherever it is found.
const TASK: &str = "WinRust-update";

/// This build's version. Not the installed one: an old WinRust.exe then called itself new.
pub(crate) fn current() -> &'static str {
    concat!("v", env!("CARGO_PKG_VERSION"))
}

/// After install / uninstall: the installer copy and its Installed apps entry exist exactly while at least one plugin is installed.
pub(crate) fn updater_sync() {
    if PLUGINS.iter().any(|p| (p.installed)()) {
        soft(t!("установщик не сохранён", "the installer copy was not kept", ja: "インストーラーのコピーを保存できませんでした", zh: "未能保存安装程序副本", tw: "未能儲存安裝程式副本", ko: "설치 프로그램 사본을 저장하지 못했습니다"), enable());
    } else {
        let _ = crate::task::delete(TASK);
        let _ = run("reg", &["delete", ARP, "/f"]);
        let _ = fs::remove_dir_all(home()); // fails harmlessly if this very copy is running
    }
}

fn enable() -> Result<(), String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let same = me.canonicalize().ok().zip(self_exe().canonicalize().ok()).is_some_and(|(a, b)| a == b);
    if !same {
        put(&me, &self_exe())?;
        // installed by hand over an older release (or fresh install with no marker yet): keep version.txt current (#836)
        let marker = version_file();
        let existing = fs::read_to_string(&marker).ok();
        if existing.as_deref().is_none_or(|s| s.trim().is_empty() || marker_outdated(s, current())) {
            soft("version.txt", fs::write(&marker, current()).map_err(|e| e.to_string()));
        }
    }
    let exe = self_exe().display().to_string();
    let uninstall = format!("\"{exe}\" rollback --yes");
    let vals = [("DisplayName", "REG_SZ", "WinRustPE"), ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")), ("Publisher", "REG_SZ", "Hikari Calyx Tech"), ("DisplayIcon", "REG_SZ", &exe), ("UninstallString", "REG_SZ", &uninstall), ("NoModify", "REG_DWORD", "1"), ("NoRepair", "REG_DWORD", "1")];
    for (name, kind, data) in vals {
        soft(t!("нет записи в «Установленных приложениях»", "no entry in Installed apps", ja: "インストール済みアプリに登録されませんでした", pt: "sem entrada em Aplicativos instalados", zh: "未添加到“已安装的应用”", es: "no hay entrada en Aplicaciones instaladas", de: "kein Eintrag unter „Installierte Apps“", fr: "aucune entrée dans les applications installées", tr: "Yüklü uygulamalar listesinde kayıt yok", tw: "「已安裝的應用程式」中沒有項目", ko: "설치된 앱에 항목이 없습니다"), run("reg", &["add", ARP, "/v", name, "/t", kind, "/d", data, "/f"]));
    }
    // this fork has no automatic updates: a WinRust-update task left by an older install goes
    let _ = crate::task::delete(TASK);
    Ok(())
}
