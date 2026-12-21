//! Disks, partitions and volumes; open, rename, re-letter, format, delete, resize and create (all but open need
//! administrator). Format is Windows' own dialog, the rest its Storage cmdlets, so their refusals apply too.
//! On top of that: only lettered volumes can be destroyed (never EFI, recovery or the like), never the system
//! drive or the one this program runs from, and only after the letter is typed.
use crate::gui::*;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::*,
    System::{IO::DeviceIoControl, Ioctl::*},
    UI::Shell::{SHFMT_ERROR, SHFMT_ID_DEFAULT, SHFMT_NOFORMAT, SHFormatDrive, ShellExecuteW},
};
use winrust_common::{t, tf};

#[derive(Clone, Default)]
struct Volume {
    guid: String, // \\?\Volume{..}\
    mount: String, // "C:\" or empty
    label: String,
    fs: String,
    free: u64,
    disk: Option<(u32, i64)>, // disk number, starting offset
}

thread_local! {
    static ROWS: RefCell<Vec<Option<Volume>>> = const { RefCell::new(Vec::new()) }; // one per list row
    static LIST: Cell<isize> = const { Cell::new(0) };
    static HEADS: RefCell<Vec<(usize, u32)>> = const { RefCell::new(Vec::new()) }; // (list row, disk number) of disk lines
}

fn list_h() -> HWND {
    LIST.get() as HWND
}

pub fn size_text(n: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < units.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{n} B") } else { format!("{v:.1} {}", units[u]) }
}

/// Opened with no access rights: the queries below need none, so no administrator either.
fn device(path: &str) -> Option<HANDLE> {
    let h = unsafe { CreateFileW(w(path).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
    (h != INVALID_HANDLE_VALUE).then_some(h)
}

/// The result of an ioctl in a buffer aligned for its structures.
fn ioctl(h: HANDLE, code: u32, input: &[u8]) -> Option<Vec<u64>> {
    let mut out = vec![0u64; 4096];
    let mut n = 0;
    let ok = unsafe { DeviceIoControl(h, code, input.as_ptr().cast(), input.len() as u32, out.as_mut_ptr().cast(), (out.len() * 8) as u32, &mut n, null_mut()) };
    (ok != 0).then_some(out)
}

fn volumes() -> Vec<Volume> {
    let mut all = vec![];
    let mut name = [0u16; 64];
    let find = unsafe { FindFirstVolumeW(name.as_mut_ptr(), 64) };
    if find == INVALID_HANDLE_VALUE {
        return all;
    }
    loop {
        let mut v = Volume { guid: from_w(&name), ..Default::default() };
        let mut paths = [0u16; 1024];
        let mut n = 0;
        if unsafe { GetVolumePathNamesForVolumeNameW(name.as_ptr(), paths.as_mut_ptr(), 1024, &mut n) } != 0 {
            v.mount = from_w(&paths);
        }
        let (mut label, mut fs) = ([0u16; 261], [0u16; 261]);
        if unsafe { GetVolumeInformationW(name.as_ptr(), label.as_mut_ptr(), 261, null_mut(), null_mut(), null_mut(), fs.as_mut_ptr(), 261) } != 0 {
            (v.label, v.fs) = (from_w(&label), from_w(&fs));
        }
        unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut v.free, null_mut(), null_mut()) };
        if let Some(h) = device(v.guid.trim_end_matches('\\')) {
            if let Some(b) = ioctl(h, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[]) {
                let e = unsafe { &*(b.as_ptr() as *const VOLUME_DISK_EXTENTS) };
                if e.NumberOfDiskExtents > 0 {
                    v.disk = Some((e.Extents[0].DiskNumber, e.Extents[0].StartingOffset));
                }
            }
            unsafe { CloseHandle(h) };
        }
        all.push(v);
        if unsafe { FindNextVolumeW(find, name.as_mut_ptr(), 64) } == 0 {
            break;
        }
    }
    unsafe { FindVolumeClose(find) };
    all
}

fn model(h: HANDLE) -> String {
    let mut q: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    q.PropertyId = StorageDeviceProperty;
    q.QueryType = PropertyStandardQuery;
    let q = unsafe { std::slice::from_raw_parts(&q as *const _ as *const u8, size_of::<STORAGE_PROPERTY_QUERY>()) };
    let Some(b) = ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, q) else { return String::new() };
    let off = unsafe { (*(b.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR)).ProductIdOffset } as usize;
    let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr() as *const u8, b.len() * 8) };
    if off == 0 || off >= bytes.len() {
        return String::new();
    }
    String::from_utf8_lossy(bytes[off..].split(|&c| c == 0).next().unwrap_or(&[])).trim().to_string()
}

fn load() {
    let mut volumes = volumes();
    let mut rows: Vec<Option<Volume>> = vec![];
    clear(list_h());
    let mut add = |cells: [&str; 6], v: Option<Volume>| {
        row(list_h(), &cells);
        rows.push(v);
    };
    let mut heads = vec![];
    let mut at = 0;
    let volume_cells = |v: &Volume| (v.mount.clone(), v.label.clone(), v.fs.clone(), if v.fs.is_empty() { String::new() } else { size_text(v.free) });
    for n in 0..64u32 {
        let Some(h) = device(&format!(r"\\.\PhysicalDrive{n}")) else { continue };
        let size = ioctl(h, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[]).map_or(0, |b| unsafe { (*(b.as_ptr() as *const DISK_GEOMETRY_EX)).DiskSize } as u64);
        heads.push((at, n));
        add([&tf!("Диск {n}: {}", "Disk {n}: {}", ja: "ディスク {n}: {}", zh: "磁盘 {n}：{}", tw: "磁碟 {n}：{}", ko: "디스크 {n}: {}", model(h)), "", "", "", &size_text(size), ""], None);
        at += 1;
        if let Some(b) = ioctl(h, IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[]) {
            let layout = b.as_ptr() as *const DRIVE_LAYOUT_INFORMATION_EX;
            let count = unsafe { (*layout).PartitionCount as usize }.min(128);
            let first = unsafe { std::ptr::addr_of!((*layout).PartitionEntry) as *const PARTITION_INFORMATION_EX };
            for i in 0..count {
                let p = unsafe { &*first.add(i) };
                if p.PartitionLength == 0 || p.PartitionNumber == 0 {
                    continue;
                }
                let v = volumes.iter().position(|v| v.disk == Some((n, p.StartingOffset))).map(|i| volumes.remove(i));
                let (mount, label, fs, free) = v.as_ref().map(volume_cells).unwrap_or_default();
                add([&format!("    {} {}", t!("Раздел", "Partition", ja: "パーティション", zh: "分区", tw: "磁碟分割", ko: "파티션"), p.PartitionNumber), &mount, &label, &fs, &size_text(p.PartitionLength as u64), &free], v);
                at += 1;
            }
        }
        unsafe { CloseHandle(h) };
    }
    // optical drives, RAM disks: volumes on no listed disk
    for v in volumes {
        let (mount, label, fs, free) = volume_cells(&v);
        add([t!("Другой том", "Other volume", ja: "その他のボリューム", zh: "其他卷", tw: "其他磁碟區", ko: "기타 볼륨"), &mount, &label, &fs, "", &free], Some(v));
    }
    ROWS.set(rows);
    HEADS.set(heads);
}

fn current(h: HWND) -> Option<Volume> {
    let v = selected(list_h()).and_then(|i| ROWS.with_borrow(|r| r.get(i).cloned().flatten()));
    if v.is_none() {
        info(h, t!("Выберите том", "Select a volume", ja: "ボリュームを選択してください", zh: "请选择一个卷", tw: "請選取一個磁碟區", ko: "볼륨을 선택하세요"));
    }
    v
}

fn denied(h: HWND) {
    let e = std::io::Error::last_os_error();
    info(h, &format!("{e}\n\n{}", t!("Нужны права администратора: меню «Действие».", "Administrator rights are needed: see the Action menu.", ja: "管理者権限が必要です。「操作」メニューを参照してください。", zh: "需要管理员权限：请查看“操作”菜单。", tw: "需要系統管理員權限：請參閱「動作」功能表。", ko: "관리자 권한이 필요해요. 동작 메뉴를 확인하세요.")));
}

fn rename(h: HWND) {
    let Some(v) = current(h) else { return };
    let Some(label) = prompt(h, t!("Новая метка тома", "New volume label", ja: "新しいボリューム ラベル", zh: "新的卷标", tw: "新的磁碟區標籤", ko: "새 볼륨 레이블"), &v.label) else { return };
    if unsafe { SetVolumeLabelW(w(&v.guid).as_ptr(), w(&label).as_ptr()) } == 0 {
        denied(h);
    }
    load();
}

/// "d", "D:" -> "D:\". A and B are left alone.
pub fn mount_point(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches(['\\', ':']);
    let c = s.chars().next()?.to_ascii_uppercase();
    (s.len() == 1 && ('C'..='Z').contains(&c)).then(|| format!("{c}:\\"))
}

fn letter(h: HWND) {
    let Some(v) = current(h) else { return };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
    if v.mount.eq_ignore_ascii_case(&system) {
        return info(h, t!("Букву системного диска менять нельзя", "The system drive keeps its letter", ja: "システム ドライブのドライブ文字は変更できません", zh: "不能更改系统驱动器的盘符", tw: "無法變更系統磁碟機的磁碟機代號", ko: "시스템 드라이브의 문자는 변경할 수 없어요"));
    }
    if !v.mount.is_empty() && v.mount.len() != 3 {
        return info(h, t!("Том подключён в папку, здесь его не переназначить", "The volume is mounted in a folder; it cannot be changed here", ja: "このボリュームはフォルダーにマウントされているため、ここでは変更できません", zh: "该卷已挂载到文件夹，无法在此更改", tw: "此磁碟區已掛接到資料夾，無法在此變更", ko: "볼륨이 폴더에 탑재되어 있어 여기서는 변경할 수 없어요"));
    }
    let Some(s) = prompt(h, t!("Новая буква (пусто — убрать)", "New letter (empty removes it)", ja: "新しいドライブ文字（空欄で削除）", zh: "新盘符（留空则移除）", tw: "新的磁碟機代號（留空則移除）", ko: "새 드라이브 문자(비워 두면 제거)"), v.mount.get(..1).unwrap_or("")) else { return };
    let new = if s.trim().is_empty() {
        None
    } else {
        match mount_point(&s) {
            Some(m) if unsafe { GetLogicalDrives() } & (1 << (m.as_bytes()[0] - b'A')) == 0 => Some(m),
            _ => return info(h, t!("Эта буква занята или не подходит", "That letter is taken or not valid", ja: "このドライブ文字は使用中か、無効です", zh: "该盘符已被占用或无效", tw: "此磁碟機代號已被使用或無效", ko: "이 문자는 이미 사용 중이거나 올바르지 않아요")),
        }
    };
    if !v.mount.is_empty() && !confirm(h, &tf!("Программы, которые обращаются к {}, перестанут находить файлы. Продолжить?", "Programs that use {} will no longer find their files. Continue?", ja: "{} を使用しているプログラムはファイルを見つけられなくなります。続行しますか？", zh: "使用 {} 的程序将无法再找到其文件。要继续吗？", tw: "使用 {} 的程式將無法再找到其檔案。要繼續嗎？", ko: "{}을(를) 사용하는 프로그램이 파일을 찾지 못하게 돼요. 계속할까요?", v.mount)) {
        return;
    }
    // a volume holds one letter here: free the old one first and give it back if the new one fails
    if !v.mount.is_empty() && unsafe { DeleteVolumeMountPointW(w(&v.mount).as_ptr()) } == 0 {
        return denied(h);
    }
    if let Some(m) = new {
        if unsafe { SetVolumeMountPointW(w(&m).as_ptr(), w(&v.guid).as_ptr()) } == 0 {
            denied(h);
            if !v.mount.is_empty() {
                unsafe { SetVolumeMountPointW(w(&v.mount).as_ptr(), w(&v.guid).as_ptr()) };
            }
        }
    }
    load();
}

fn open(h: HWND) {
    let Some(v) = current(h) else { return };
    if !v.mount.is_empty() {
        unsafe { ShellExecuteW(h, w("open").as_ptr(), w(&v.mount).as_ptr(), null(), null(), SW_SHOW) };
    }
}

/// The letter of a volume that may be formatted, deleted or resized: "D:\\" that is neither the system drive
/// nor the one holding `exe`.
pub fn destructible(mount: &str, system: &str, exe: &str) -> Option<char> {
    let m = mount_point(mount).filter(|m| mount.len() == 3 && m.eq_ignore_ascii_case(mount))?;
    let on = |path: &str| path.get(..2).is_some_and(|p| p.eq_ignore_ascii_case(&m[..2]));
    (!on(system) && !on(exe)).then(|| m.as_bytes()[0] as char)
}

fn target(h: HWND) -> Option<(Volume, char)> {
    let v = current(h)?;
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    match destructible(&v.mount, &system, &exe) {
        Some(c) => Some((v, c)),
        None => {
            info(h, t!("Здесь можно менять только тома с буквой, кроме системного", "Only lettered volumes other than the system one can be changed here", ja: "ここで変更できるのは、システム ボリューム以外のドライブ文字付きボリュームだけです", zh: "此处只能更改带盘符的非系统卷", tw: "此處只能變更有磁碟機代號的非系統磁碟區", ko: "여기서는 시스템 볼륨을 제외한 드라이브 문자가 있는 볼륨만 변경할 수 있어요"));
            None
        }
    }
}

fn typed_letter(h: HWND, what: &str, letter: char) -> bool {
    let ask = tf!("{what} Введите {letter}, чтобы подтвердить", "{what} Type {letter} to confirm", ja: "{what} 確認のため {letter} と入力してください", zh: "{what} 请输入 {letter} 以确认", tw: "{what} 請輸入 {letter} 以確認", ko: "{what} 확인하려면 {letter}을(를) 입력하세요");
    prompt(h, &ask, "").is_some_and(|s| s.trim().eq_ignore_ascii_case(&letter.to_string()))
}

/// One Storage command; only numbers and a checked letter ever go into it.
fn storage(h: HWND, command: String) {
    use std::os::windows::process::CommandExt;
    let script = format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; try {{ {command} | Out-Null }} catch {{ [Console]::Out.Write($_.Exception.Message); exit 1 }}");
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    // shortcut: the window waits for the command; move to a thread if a resize takes too long to sit through
    let out = std::process::Command::new(format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000)
        .output();
    match out {
        Ok(o) if o.status.success() => {}
        Ok(o) => info(h, &format!("{}\n\n{}", String::from_utf8_lossy(&o.stdout).trim(), t!("Возможно, нужны права администратора: меню «Действие».", "Administrator rights may be needed: see the Action menu.", ja: "管理者権限が必要な可能性があります。「操作」メニューを参照してください。", zh: "可能需要管理员权限：请查看“操作”菜单。", tw: "可能需要系統管理員權限：請參閱「動作」功能表。", ko: "관리자 권한이 필요할 수 있어요. 동작 메뉴를 확인하세요."))),
        Err(e) => info(h, &e.to_string()),
    }
    load();
}

fn format_volume(h: HWND) {
    let Some((_, c)) = target(h) else { return };
    // Windows' own dialog: it shows what will be lost and asks again
    let code = unsafe { SHFormatDrive(h, (c as u8 - b'A') as u32, SHFMT_ID_DEFAULT, 0) };
    if code == SHFMT_ERROR || code == SHFMT_NOFORMAT {
        info(h, t!("Форматирование не выполнено (нужны права администратора?)", "Not formatted (administrator rights needed?)", ja: "フォーマットされませんでした（管理者権限が必要ですか？）", zh: "未格式化（是否需要管理员权限？）", tw: "未格式化（是否需要系統管理員權限？）", ko: "포맷하지 못했어요(관리자 권한이 필요한가요?)"));
    }
    load();
}

fn delete(h: HWND) {
    let Some((v, c)) = target(h) else { return };
    let what = tf!("Удалить раздел {c}: «{}» и все файлы на нём? Это не отменить.", "Delete partition {c}: '{}' and every file on it? This cannot be undone.", ja: "パーティション {c}:「{}」とその中のすべてのファイルを削除しますか？ この操作は元に戻せません。", zh: "要删除分区 {c}：“{}”及其中所有文件吗？此操作无法撤销。", tw: "要刪除磁碟分割 {c}：「{}」及其中所有檔案嗎？此動作無法復原。", ko: "파티션 {c}: '{}'와(과) 그 안의 모든 파일을 삭제할까요? 되돌릴 수 없어요.", v.label);
    if confirm(h, &what) && typed_letter(h, &what, c) {
        storage(h, format!("Remove-Partition -DriveLetter {c} -Confirm:$false"));
    }
}

/// "12,5" GB -> bytes.
pub fn gigabytes(s: &str) -> Option<u64> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    (0.01..1e7).contains(&v).then_some((v * (1u64 << 30) as f64) as u64)
}

fn resize(h: HWND) {
    let Some((_, c)) = target(h) else { return };
    let Some(s) = prompt(h, &tf!("Новый размер {c}: в гигабайтах", "New size of {c}: in gigabytes", ja: "{c}: の新しいサイズ（GB 単位）", zh: "{c}: 的新大小（单位 GB）", tw: "{c}: 的新大小（單位 GB）", ko: "{c}: 의 새 크기(GB 단위)"), "") else { return };
    let Some(bytes) = gigabytes(&s) else { return info(h, t!("Это не размер", "That is not a size", ja: "サイズが正しくありません", zh: "这不是有效的大小", tw: "這不是有效的大小", ko: "올바른 크기가 아니에요")) };
    let what = tf!("Изменить размер {c}: на {s} ГБ?", "Resize {c}: to {s} GB?", ja: "{c}: のサイズを {s} GB に変更しますか？", zh: "要将 {c}: 的大小调整为 {s} GB 吗？", tw: "要將 {c}: 的大小調整為 {s} GB 嗎？", ko: "{c}: 의 크기를 {s}GB로 변경할까요?");
    if confirm(h, &what) && typed_letter(h, &what, c) {
        storage(h, format!("Resize-Partition -DriveLetter {c} -Size {bytes}"));
    }
}

/// A new NTFS volume in the free space of the selected disk; nothing existing is touched.
fn create(h: HWND) {
    let row = selected(list_h());
    let Some(n) = HEADS.with_borrow(|v| v.iter().find(|d| Some(d.0) == row).map(|d| d.1)) else {
        return info(h, t!("Выберите строку диска", "Select a disk line", ja: "ディスクの行を選択してください", zh: "请选择磁盘所在的行", tw: "請選取磁碟所在的列", ko: "디스크 줄을 선택하세요"));
    };
    let Some(s) = prompt(h, t!("Размер в гигабайтах (пусто — всё свободное)", "Size in gigabytes (empty = all free space)", ja: "サイズ（GB 単位、空欄で空き領域すべて）", zh: "大小（单位 GB，留空则使用全部可用空间）", tw: "大小（單位 GB，留空則使用全部可用空間）", ko: "크기(GB 단위, 비워 두면 모든 여유 공간)"), "") else { return };
    let size = if s.trim().is_empty() {
        "-UseMaximumSize".to_string()
    } else {
        match gigabytes(&s) {
            Some(b) => format!("-Size {b}"),
            None => return info(h, t!("Это не размер", "That is not a size", ja: "サイズが正しくありません", zh: "这不是有效的大小", tw: "這不是有效的大小", ko: "올바른 크기가 아니에요")),
        }
    };
    if confirm(h, &tf!("Создать новый том NTFS на диске {n}?", "Create a new NTFS volume on disk {n}?", ja: "ディスク {n} に新しい NTFS ボリュームを作成しますか？", zh: "要在磁盘 {n} 上创建新的 NTFS 卷吗？", tw: "要在磁碟 {n} 上建立新的 NTFS 磁碟區嗎？", ko: "디스크 {n}에 새 NTFS 볼륨을 만들까요?")) {
        // only the partition made here is formatted
        storage(h, format!("New-Partition -DiskNumber {n} {size} -AssignDriveLetter | Format-Volume -FileSystem NTFS -Confirm:$false"));
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            LIST.set(list(h, 1, &[(t!("Диск / раздел", "Disk / partition", ja: "ディスク / パーティション", zh: "磁盘 / 分区", tw: "磁碟 / 磁碟分割", ko: "디스크 / 파티션"), 260), (t!("Буква", "Letter", ja: "文字", zh: "盘符", tw: "代號", ko: "문자"), 60), (t!("Метка", "Label", ja: "ラベル", zh: "卷标", tw: "標籤", ko: "레이블"), 150), (t!("Файловая система", "File system", ja: "ファイル システム", zh: "文件系统", tw: "檔案系統", ko: "파일 시스템"), 110), (t!("Размер", "Size", ja: "サイズ", zh: "大小", tw: "大小", ko: "크기"), 90), (t!("Свободно", "Free", ja: "空き", zh: "可用", tw: "可用", ko: "여유"), 90)]) as isize);
            menu(h, &[(t!("Действие", "Action", ja: "操作", zh: "操作", tw: "動作", ko: "동작"), &[
                (1, t!("Открыть", "Open", ja: "開く", zh: "打开", tw: "開啟", ko: "열기")),
                (2, t!("Изменить метку…", "Change label…", ja: "ラベルの変更…", zh: "更改卷标…", tw: "變更標籤…", ko: "레이블 변경…")),
                (3, t!("Изменить букву…", "Change letter…", ja: "ドライブ文字の変更…", zh: "更改盘符…", tw: "變更磁碟機代號…", ko: "드라이브 문자 변경…")),
                (0, ""),
                (6, t!("Форматировать…", "Format…", ja: "フォーマット…", zh: "格式化…", tw: "格式化…", ko: "포맷…")),
                (7, t!("Изменить размер…", "Resize…", ja: "サイズの変更…", zh: "调整大小…", tw: "調整大小…", ko: "크기 변경…")),
                (8, t!("Создать том на диске…", "New volume on disk…", ja: "ディスクに新しいボリューム…", zh: "在磁盘上新建卷…", tw: "在磁碟上新增磁碟區…", ko: "디스크에 새 볼륨…")),
                (9, t!("Удалить раздел…", "Delete partition…", ja: "パーティションの削除…", zh: "删除分区…", tw: "刪除磁碟分割…", ko: "파티션 삭제…")),
                (0, ""),
                (4, t!("Обновить\tF5", "Refresh\tF5", ja: "最新の情報に更新\tF5", zh: "刷新\tF5", tw: "重新整理\tF5", ko: "새로 고침\tF5")),
                (5, t!("Перезапустить от администратора", "Restart as administrator", ja: "管理者として再起動", zh: "以管理员身份重新启动", tw: "以系統管理員身分重新啟動", ko: "관리자 권한으로 다시 시작")),
            ])]);
            load();
        }
        WM_SIZE => {
            let (cx, cy) = client(h);
            place(list_h(), 0, 0, cx, cy);
        }
        WM_NOTIFY => {
            if notification(lp) == (1, NM_DBLCLK) {
                open(h);
            }
        }
        WM_COMMAND => match wp & 0xffff {
            1 => open(h),
            2 => rename(h),
            3 => letter(h),
            4 => load(),
            5 => elevate(h, "disks"),
            6 => format_volume(h),
            7 => resize(h),
            8 => create(h),
            9 => delete(h),
            _ => {}
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

pub fn run() {
    let h = window("wintools-disks", t!("Управление дисками", "Disk Management", ja: "ディスクの管理", zh: "磁盘管理", tw: "磁碟管理", ko: "디스크 관리"), 840, 480, proc, MAIN, 0);
    crate::gui::run(h, &[(false, VK_F5, 4)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_letters() {
        assert_eq!(destructible("D:\\", "C:", r"C:\a\w.exe"), Some('D'));
        for (mount, exe) in [("C:\\", r"C:\w.exe"), ("c:\\", "x"), ("E:\\", r"e:\w.exe"), ("", "x"), ("D:\\mnt\\", "x"), ("A:\\", "x")] {
            assert_eq!(destructible(mount, "C:", exe), None, "{mount}");
        }
        assert_eq!(gigabytes("1,5"), Some(3 << 29));
        for bad in ["", "-1", "0", "1; format c:", "inf", "nan"] {
            assert_eq!(gigabytes(bad), None, "{bad}");
        }
        assert_eq!(size_text(512), "512 B");
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(size_text(2 << 40), "2.0 TB");
        assert_eq!(mount_point(" d: ").as_deref(), Some("D:\\"));
        for bad in ["", "a", "dd", "1", "ё"] {
            assert_eq!(mount_point(bad), None);
        }
    }
}
