//! rust-explorer: the "Checksum" window of a file's menu. The algorithms are ticked in a grid (MD5, SHA-1, SHA-256 and CRC32
//! at first, the choice is kept in %APPDATA%\WinRust\checksum.txt), the file is read once on a thread for the ones that are
//! missing, and the results are listed in a box that can be copied. Standard controls on a plain window: the maths is in hashes.rs.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::appchooser::centred;
use super::hashes::{self, ALL, Algo};
use super::sumfiles::{self, Expected};
use super::ui::{font, pal, pill, sc, ui_face};
use winrust_common::style::mix;
use std::{
    cell::RefCell,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
};
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Controls::SetWindowTheme, Input::KeyboardAndMouse::EnableWindow}};

const WM_CS_DONE: u32 = WM_APP + 50; // worker -> window: lp = Box<(job, Result<the checksums, error>)>
const WM_CS_PROGRESS: u32 = WM_APP + 51; // worker -> window: wp = percent, lp = job
const ID_CHECK0: i32 = 100; // the ticks: ID_CHECK0 + the index in ALL
const ID_COPY: i32 = 200;
const ID_COMPARE: i32 = 300; // the box for a value from another source
const EN_CHANGE: u32 = 0x0300;
const ID_CLOSE: i32 = 2; // IDCANCEL: Esc and the Close button
const ROWS: usize = 10; // ticks per column
const SS_LEFT: u32 = 0; // static control styles, not in the enabled windows-sys features
const SS_PATHELLIPSIS: u32 = 0x8000;
const BS_OWNERDRAW: u32 = 0xB; // the ticks are drawn by draw_tick

type Results = Vec<(Algo, String)>;

struct Cs {
    edit: HWND,
    status: HWND,
    file: PathBuf,
    sel: Vec<Algo>,
    results: Results,
    job: u32,
    cancel: Arc<AtomicBool>,
    busy: bool,
    done: bool,
    cmp: String, // what was typed or pasted in the compare box
    expect: Vec<Expected>, // what the checksum files next to the file promise
}

thread_local! {
    static CS: RefCell<Option<Cs>> = const { RefCell::new(None) };
    static BR: std::cell::Cell<(isize, isize)> = const { std::cell::Cell::new((0, 0)) }; // the window's and the fields' brushes
    // The results box, kept apart from CS: setting a control's text repaints it at once, which asks this window for its colours while
    // CS is borrowed for the change (a second borrow there would panic and, with panic = abort, end the whole program).
    static EDIT_H: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static TICKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; // bit i: ALL[i] is ticked (what draw_tick shows)
}

fn ticked_bits(sel: &[Algo]) -> u32 {
    ALL.iter().enumerate().filter(|(_, a)| sel.contains(a)).fold(0, |m, (i, _)| m | 1 << i)
}

fn choice_file() -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(r"WinRust\checksum.txt")
}

fn save_choice(sel: &[Algo]) {
    let f = choice_file();
    if let Some(dir) = f.parent() { let _ = fs::create_dir_all(dir); }
    let _ = fs::write(f, hashes::choice_text(sel));
}

/// The box's text: a line per ticked algorithm, a dash until its answer is in. With marks, a checksum file's promise is judged on the
/// line (OK, or MISMATCH with what it expects); copied text has none.
fn text_of(c: &Cs, marks: bool) -> String {
    ALL.iter()
        .filter(|a| c.sel.contains(a))
        .map(|a| {
            let got = c.results.iter().find(|r| r.0 == *a).map(|r| r.1.as_str());
            let mut line = format!("{:<16}{}", a.name(), got.unwrap_or("…"));
            if let Some(g) = got.filter(|_| marks) {
                for e in c.expect.iter().filter(|e| e.algo == *a) {
                    if e.value.eq_ignore_ascii_case(g) {
                        line.push_str(&format!("   OK ({})", e.source));
                    } else {
                        line.push_str(&format!("   MISMATCH: {} expects {}", e.source, e.value));
                    }
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn set_text(h: HWND, s: &str) {
    unsafe { SetWindowTextW(h, w(s).as_ptr()) };
}

fn refresh(c: &Cs) {
    set_text(c.edit, &text_of(c, true));
}

/// What the checksum files next to the file say about the results: for each file, whether everything it lists for this file agrees.
fn files_verdict(c: &Cs) -> Vec<String> {
    let mut sources: Vec<&str> = vec![];
    for e in &c.expect {
        if !sources.contains(&e.source.as_str()) { sources.push(&e.source); }
    }
    sources
        .into_iter()
        .filter_map(|s| {
            let mine: Vec<&Expected> = c.expect.iter().filter(|e| e.source == s).collect();
            let got = |e: &&Expected| c.results.iter().find(|r| r.0 == e.algo).map(|r| r.1.eq_ignore_ascii_case(&e.value));
            if mine.iter().any(|e| got(e) == Some(false)) {
                Some(tf!("НЕ совпадает с {}", "does NOT match {}", ja: "{} と一致しません", zh: "与 {} 不一致", tw: "與 {} 不一致", ko: "{}와(과) 일치하지 않음", s))
            } else if mine.iter().all(|e| got(e) == Some(true)) {
                Some(tf!("совпадает с {}", "matches {}", ja: "{} と一致", zh: "与 {} 一致", tw: "與 {} 一致", ko: "{}와(과) 일치", s))
            } else {
                None
            }
        })
        .collect()
}

/// What the compare box says about the results: which algorithms agree with it, or that none does.
fn verdict(c: &Cs) -> String {
    if c.cmp.trim().is_empty() || c.results.is_empty() {
        return String::new();
    }
    let m = hashes::matching(&c.results, &c.cmp);
    if m.is_empty() {
        t!("не совпадает ни с одной суммой", "does not match any checksum", ja: "どのチェックサムとも一致しません", zh: "与任何校验和都不一致", tw: "與任何雜湊值都不一致", ko: "어떤 체크섬과도 일치하지 않습니다").to_string()
    } else {
        let names: Vec<&str> = m.iter().map(|a| a.name()).collect();
        tf!("совпадает: {}", "matches {}", ja: "{} と一致します", zh: "与 {} 一致", tw: "與 {} 一致", ko: "{}와(과) 일치", names.join(", "))
    }
}

fn status(c: &Cs, pct: Option<usize>) {
    let s = match pct {
        Some(p) => tf!("Вычисление… {} %", "Calculating… {} %", ja: "計算中… {} %", zh: "正在计算… {} %", tw: "正在計算… {} %", ko: "계산 중… {} %", p),
        None => {
            let done = t!("Готово", "Done", ja: "完了", zh: "完成", tw: "完成", ko: "완료");
            let mut parts = vec![done.to_string()];
            parts.extend(files_verdict(c));
            parts.push(verdict(c));
            parts.retain(|p| !p.is_empty());
            parts.join("  ·  ")
        }
    };
    set_text(c.status, &s);
}

/// Starts reading the file for the ticked algorithms that have no answer yet (an earlier read that is still going is dropped).
fn start_job(c: &mut Cs, win: HWND) {
    c.cancel.store(true, Ordering::Relaxed);
    let missing: Vec<Algo> = c.sel.iter().copied().filter(|a| !c.results.iter().any(|r| r.0 == *a)).collect();
    if missing.is_empty() {
        c.busy = false;
        status(c, None);
        return;
    }
    c.cancel = Arc::new(AtomicBool::new(false));
    c.job += 1;
    c.busy = true;
    status(c, Some(0));
    let (path, cancel, job, id) = (c.file.clone(), c.cancel.clone(), c.job, win as isize);
    std::thread::spawn(move || {
        let mut last = usize::MAX;
        let r = hashes::compute(&path, &missing, &cancel, &mut |done, total| {
            let pct = (done.saturating_mul(100) / total.max(1)).min(100) as usize;
            if pct != last {
                last = pct;
                unsafe { PostMessageW(id as HWND, WM_CS_PROGRESS, pct, job as isize) };
            }
        });
        let raw = Box::into_raw(Box::new((job, r)));
        if unsafe { PostMessageW(id as HWND, WM_CS_DONE, 0, raw as isize) } == 0 {
            drop(unsafe { Box::from_raw(raw) }); // the window is gone
        }
    });
}

/// A tick box in the bar's palette: a rounded square, filled in the accent with a check mark when ticked, then the name. The
/// themed native one cannot take the palette's text colour and falls back to the old square look in dark mode.
unsafe fn draw_tick(d: &DRAWITEMSTRUCT) {
    let (dc, rc) = (d.hDC, d.rcItem);
    let idx = (d.CtlID as i32 - ID_CHECK0).max(0) as u32;
    let on = TICKED.get() >> idx & 1 == 1;
    let back = CreateSolidBrush(pal().bg);
    FillRect(dc, &rc, back);
    DeleteObject(back as _);
    let side = sc(16);
    let top = (rc.top + rc.bottom - side) / 2;
    let mut bx = RECT { left: rc.left + sc(2), top, right: rc.left + sc(2) + side, bottom: top + side };
    let pressed = d.itemState & ODS_SELECTED != 0;
    let (fill, line) = if on {
        (pal().accent, pal().accent)
    } else {
        (if pressed { mix(pal().bg, pal().text, 0.12) } else { pal().bg }, mix(pal().bg, pal().text, 0.55))
    };
    let (pen, brush) = (CreatePen(PS_SOLID, 1, line), CreateSolidBrush(fill));
    let (old_pen, old_brush) = (SelectObject(dc, pen as _), SelectObject(dc, brush as _));
    RoundRect(dc, bx.left, bx.top, bx.right, bx.bottom, sc(5), sc(5));
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    DeleteObject(pen as _);
    DeleteObject(brush as _);
    SetBkMode(dc, 1); // TRANSPARENT
    if on {
        let icons = font(11, 400, winrust_common::style::icon_face());
        let old = SelectObject(dc, icons as _);
        SetTextColor(dc, 0xFF_FF_FF);
        DrawTextW(dc, w("\u{E73E}").as_ptr(), -1, &mut bx, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, old);
        DeleteObject(icons as _);
    }
    let mut name = [0u16; 64];
    let n = GetWindowTextW(d.hwndItem, name.as_mut_ptr(), name.len() as i32).max(0);
    let mut label = RECT { left: bx.right + sc(8), right: rc.right, ..rc };
    let old = SelectObject(dc, SendMessageW(d.hwndItem, WM_GETFONT, 0, 0) as _);
    SetTextColor(dc, pal().text);
    DrawTextW(dc, name.as_ptr(), n, &mut label, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    if d.itemState & ODS_FOCUS != 0 {
        let f = RECT { left: label.left - sc(3), top: rc.top + sc(1), right: (label.left + sc(8) + sc(7) * n).min(rc.right - 1), bottom: rc.bottom - sc(1) };
        DrawFocusRect(dc, &f);
    }
    SelectObject(dc, old);
}
unsafe fn command(win: HWND, id: i32, code: u32, ctl: HWND) {
    match id {
        ID_COMPARE if code == EN_CHANGE => {
            let mut buf = [0u16; 1024];
            let n = GetWindowTextW(ctl, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
            let typed = String::from_utf16_lossy(&buf[..n]);
            CS.with_borrow_mut(|c| if let Some(c) = c { c.cmp = typed; if !c.busy { status(c, None); } });
        }
        ID_CLOSE => CS.with_borrow_mut(|c| if let Some(c) = c { c.cancel.store(true, Ordering::Relaxed); c.done = true; }),
        ID_COPY => {
            let text = CS.with_borrow(|c| c.as_ref().map(|c| text_of(c, false))).unwrap_or_default();
            let _ = sh::clip_text(win, &text);
        }
        i if (ID_CHECK0..ID_CHECK0 + ALL.len() as i32).contains(&i) => {
            let a = ALL[(i - ID_CHECK0) as usize];
            CS.with_borrow_mut(|c| {
                let Some(c) = c else { return };
                let on = !c.sel.contains(&a); // a click flips the tick
                if on {
                    if !c.sel.contains(&a) { c.sel = ALL.into_iter().filter(|x| *x == a || c.sel.contains(x)).collect(); }
                } else {
                    c.sel.retain(|x| *x != a);
                    c.results.retain(|r| r.0 != a);
                }
                TICKED.set(ticked_bits(&c.sel));
                InvalidateRect(ctl, std::ptr::null(), 0);
                save_choice(&c.sel);
                refresh(c);
                start_job(c, win);
            });
        }
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND => {
            command(h, (wp & 0xFFFF) as i32, (wp >> 16) as u32, lp as HWND);
            0
        }
        WM_CS_PROGRESS => {
            CS.with_borrow(|c| if let Some(c) = c.as_ref().filter(|c| c.busy && c.job == lp as u32) { status(c, Some(wp)); });
            0
        }
        WM_CS_DONE => {
            let (job, r) = *Box::from_raw(lp as *mut (u32, Result<Results, String>));
            CS.with_borrow_mut(|c| {
                let Some(c) = c.as_mut().filter(|c| c.job == job) else { return };
                c.busy = false;
                match r {
                    Ok(v) => {
                        for (a, s) in v {
                            if c.sel.contains(&a) && !c.results.iter().any(|r| r.0 == a) { c.results.push((a, s)); }
                        }
                        refresh(c);
                        status(c, None);
                    }
                    Err(e) => set_text(c.status, &e),
                }
            });
            0
        }
        WM_ERASEBKGND => {
            let bg = BR.get().0;
            if bg == 0 { return DefWindowProcW(h, m, wp, lp); }
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(h, &mut rc);
            FillRect(wp as HDC, &rc, bg as HBRUSH);
            1
        }
        WM_DRAWITEM => {
            draw_tick(&*(lp as *const DRAWITEMSTRUCT));
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            // the palette of the bar (dark or light): labels on its background, the fields on theirs
            let (bg, field) = BR.get();
            if bg == 0 { return DefWindowProcW(h, m, wp, lp); }
            let is_field = m == WM_CTLCOLOREDIT || (m == WM_CTLCOLORSTATIC && lp == EDIT_H.get());
            let (back, brush) = if is_field { (pill(), field) } else { (pal().bg, bg) };
            SetTextColor(wp as HDC, pal().text);
            SetBkColor(wp as HDC, back);
            brush as LRESULT
        }
        WM_CLOSE => {
            command(h, ID_CLOSE, 0, std::ptr::null_mut());
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// The window for `file`; modal over `h`, it returns when it is closed.
pub(super) unsafe fn show(h: HWND, file: &Path) {
    let mut sel = hashes::parse_choice(&fs::read_to_string(choice_file()).unwrap_or_default());
    // the algorithms a checksum file next to the file speaks in are ticked for this window, so that it can be checked at once
    let expect = sumfiles::find_expected(file);
    sel = ALL.into_iter().filter(|a| sel.contains(a) || expect.iter().any(|e| e.algo == *a)).collect();
    let (inst, class) = (GetModuleHandleW(std::ptr::null()), w("RxChecksum"));
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: inst,
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(0 as _, IDC_ARROW),
        hbrBackground: std::ptr::null_mut(), // painted in WM_ERASEBKGND, in the bar's palette
        ..std::mem::zeroed()
    });
    let dark = !winrust_common::style::style().light();
    BR.set((CreateSolidBrush(pal().bg) as isize, CreateSolidBrush(pill()) as isize));
    let owner = if desk() { std::ptr::null_mut() } else { GetAncestor(h, GA_ROOT) };
    let (style, ex) = (WS_POPUP | WS_CAPTION | WS_SYSMENU, WS_EX_DLGMODALFRAME);
    let mut r = RECT { left: 0, top: 0, right: sc(640), bottom: sc(596) };
    AdjustWindowRectEx(&mut r, style, 0, ex);
    let (ww, wh) = (r.right - r.left, r.bottom - r.top);
    let (x, y) = centred(owner, ww, wh);
    let title = w(t!("Контрольная сумма", "Checksum", ja: "チェックサム", pt: "Checksum", zh: "校验和", es: "Suma de verificación", de: "Prüfsumme", fr: "Somme de contrôle", tr: "Sağlama toplamı", tw: "雜湊值", ko: "체크섬"));
    let win = CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), style, x, y, ww, wh, owner, std::ptr::null_mut(), inst, std::ptr::null());
    if win.is_null() {
        let (a, b) = BR.replace((0, 0));
        for br in [a, b] { DeleteObject(br as _); }
        return;
    }
    let (ui_font, mono) = (font(14, 400, ui_face()), font(14, 400, "Consolas"));
    let child = |ex: u32, class: &str, text: &str, style: u32, (l, t, rr, b): (i32, i32, i32, i32), id: i32, f: isize| {
        let c = CreateWindowExW(ex, w(class).as_ptr(), w(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, sc(l), sc(t), sc(rr - l), sc(b - t), win, id as usize as HMENU, inst, std::ptr::null());
        SendMessageW(c, WM_SETFONT, f as usize, 1);
        if dark {
            // Windows' dark theme for the buttons, edit borders and scroll bars (the ticks are drawn by draw_tick)
            SetWindowTheme(c, w("DarkMode_Explorer").as_ptr(), std::ptr::null());
        }
        c
    };
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    child(0, "STATIC", &name, SS_LEFT | SS_PATHELLIPSIS, (12, 12, 628, 32), -1, ui_font);
    for (i, a) in ALL.iter().enumerate() {
        let (col, row) = ((i / ROWS) as i32, (i % ROWS) as i32);
        child(0, "BUTTON", a.name(), WS_TABSTOP | BS_OWNERDRAW, (12 + col * 206, 40 + row * 24, 12 + col * 206 + 200, 40 + row * 24 + 22), ID_CHECK0 + i as i32, ui_font);
    }
    TICKED.set(ticked_bits(&sel));
    let status_h = child(0, "STATIC", "", SS_LEFT, (12, 290, 628, 308), -1, ui_font);
    let edit = child(WS_EX_CLIENTEDGE, "EDIT", "", WS_VSCROLL | WS_TABSTOP | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32, (12, 312, 628, 492), -1, mono);
    child(0, "STATIC", t!("Сравнить с:", "Compare with:", ja: "比較する値:", zh: "对比：", tw: "比對：", ko: "비교할 값:"), SS_LEFT, (12, 506, 124, 526), -1, ui_font);
    child(WS_EX_CLIENTEDGE, "EDIT", "", (ES_AUTOHSCROLL as u32) | WS_TABSTOP, (128, 502, 628, 526), ID_COMPARE, mono);
    child(0, "BUTTON", t!("Копировать", "Copy", ja: "コピー", zh: "复制", tw: "複製", ko: "복사"), WS_TABSTOP | BS_PUSHBUTTON as u32, (440, 548, 532, 578), ID_COPY, ui_font);
    child(0, "BUTTON", t!("Закрыть", "Close", ja: "閉じる", zh: "关闭", tw: "關閉", ko: "닫기"), WS_TABSTOP | BS_DEFPUSHBUTTON as u32, (540, 548, 628, 578), ID_CLOSE, ui_font);
    EDIT_H.set(edit as isize);
    ui::dark_title(win);
    let mut cs = Cs { edit, status: status_h, file: file.to_path_buf(), sel, results: vec![], job: 0, cancel: Arc::new(AtomicBool::new(false)), busy: false, done: false, cmp: String::new(), expect };
    refresh(&cs);
    start_job(&mut cs, win);
    CS.set(Some(cs));
    if !owner.is_null() { EnableWindow(owner, 0); }
    ShowWindow(win, SW_SHOW);
    SetForegroundWindow(win);
    let mut msg: MSG = std::mem::zeroed();
    while !CS.with_borrow(|c| c.as_ref().is_none_or(|c| c.done)) {
        let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
        if got <= 0 {
            if got == 0 { PostQuitMessage(msg.wParam as i32); } // not ours: the program is quitting
            break;
        }
        if IsDialogMessageW(win, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    if !owner.is_null() { EnableWindow(owner, 1); } // before the window goes: or another program's window comes to the front
    DestroyWindow(win);
    if !owner.is_null() { SetForegroundWindow(owner); }
    if let Some(c) = CS.take() { c.cancel.store(true, Ordering::Relaxed); }
    for f in [ui_font, mono] { DeleteObject(f as _); }
    EDIT_H.set(0);
    let (a, b) = BR.replace((0, 0));
    for br in [a, b] { DeleteObject(br as _); }
}
