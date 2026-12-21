//! Oxid's settings: a Liquid Glass dock for WinRust. Drawn with rust-glass over the user's wallpaper.
//!
//! Every change is written at once to %ProgramData%\WinRust (glass.txt, icon-size.txt and the accent in colors.txt);
//! the bar re-reads those files every second and repaints, so the dock changes while the slider moves.
//!
//!   oxid-settings --welcome             opens on the welcome page (the bar does this once, after a first install)
//!   oxid-settings --shot <file.png>     draws the window into a picture instead of opening it (with --welcome: that page)
//!                                       --page <0..2> picks the page of the settings, --tall <height> a taller window
#![windows_subsystem = "windows"]

#[macro_use]
extern crate winrust_common;

use rust_glass::prelude::*;
use winrust_common::style::{self as st, GlassCfg};

mod welcome; // the first-run page

/// The accent colours of macOS, as `colors.txt` writes them.
const ACCENTS: [(&str, &str, u32); 8] = [
    ("Синий", "Blue", 0x0A84FF),
    ("Фиолетовый", "Purple", 0xBF5AF2),
    ("Розовый", "Pink", 0xFF375F),
    ("Красный", "Red", 0xFF453A),
    ("Оранжевый", "Orange", 0xFF9F0A),
    ("Жёлтый", "Yellow", 0xFFD60A),
    ("Зелёный", "Green", 0x30D158),
    ("Графитовый", "Graphite", 0x8E8E93),
];

struct Glass {
    cfg: GlassCfg,
    tint: f32,
    clarity: f32,
    appearance: usize,
    search: usize,
    fill: usize,
    float: usize,
    apps: Vec<String>,
    seen: Vec<(String, String)>,
    frame: u32,
    round: f32,
    font: usize,
    icon: usize,
    accent: usize,
    wall: Option<(u32, u32, Vec<u8>)>,
    wall_id: Option<ImageId>,
    logo_id: Option<ImageId>,
    wall_size: (f32, f32),
    page: usize,
    /// The welcome page is up instead of the settings.
    welcome: bool,
    /// True during headless --shot rendering (avoid persisting welcome_seen).
    shot: bool,
}

fn hex(c: u32) -> Color {
    Color::hex(c)
}

fn colors_path() -> Option<std::path::PathBuf> {
    std::env::var_os("ProgramData").map(|p| std::path::PathBuf::from(p).join("WinRust").join("colors.txt"))
}

/// The accent now in colors.txt, as an index into ACCENTS (blue when unset or another colour).
fn read_accent() -> usize {
    let t = colors_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.split(['\n', ';'])
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "accent")
        .and_then(|(_, v)| u32::from_str_radix(v.trim(), 16).ok())
        .and_then(|v| ACCENTS.iter().position(|a| a.2 == v))
        .unwrap_or(0)
}

/// Converts an `ACCENTS` index into a Win32 COLORREF (`None` for default Blue or out-of-range).
fn accent_colorref(i: usize) -> Option<u32> {
    ACCENTS.get(i).filter(|_| i != 0).map(|a| st::rgb((a.2 >> 16) as u8, (a.2 >> 8) as u8, a.2 as u8))
}

/// Sets the accent colour (slot 4) through winrust_common::style, preserving other colours and broadcasting a repaint.
fn write_accent(i: usize) {
    let _ = st::try_set_custom_color(4, accent_colorref(i));
}

/// The accents as a row of round swatches; a click picks one.
fn swatches(ui: &mut Ui, accent: &mut usize) {
    for (i, (ru, en, c)) in ACCENTS.iter().enumerate() {
        let r = ui.allocate_response(vec2(30.0, 30.0), Sense::Click);
        if r.clicked() {
            *accent = i;
        }
        let col = hex(*c);
        let mut p = ui.painter();
        p.fill(r.rect.shrink(3.0), Corner::Capsule, col);
        if i == *accent {
            p.stroke(r.rect, Corner::Capsule, 2.0, Color::WHITE.alpha(0.9));
            p.icon(r.rect.center(), 14.0, Icon::Check, Color::WHITE);
        }
        r.on_hover_text(ui, winrust_common::tables::extra(en, t!(*ru, *en)));
    }
}

/// Oxid's ring, as RGBA.
fn logo() -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(include_bytes!("../oxid.png")).ok()?.to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// The desktop wallpaper, scaled down, as RGBA: the glass of this window bends it.
fn wallpaper() -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    if std::env::var_os("OXID_PLAIN").is_some() {
        return None; // for screenshots: the gradient instead of somebody's wallpaper
    }
    let mut buf = [0u16; 520];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as _, 0) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let mut path = String::from_utf16_lossy(&buf[..n]);
    if path.is_empty() || !std::path::Path::new(&path).is_file() {
        // the copy Windows keeps of the current wallpaper
        path = std::env::var("APPDATA").ok()? + r"\Microsoft\Windows\Themes\TranscodedWallpaper";
    }
    let bytes = std::fs::read(&path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let img = img.resize(1600, 1600, image::imageops::FilterType::Triangle).to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

impl Glass {
    fn load() -> Self {
        let mut cfg = st::glass_cfg();
        // sizes never set apart yet: shown as the nearest of the ones offered to what the dock has now
        let old = 22.0 + 16.0 * st::icon_size() as f32 / 100.0;
        let height = st::dock_sizes(cfg.icon, cfg.dock, old).1;
        let icon = st::nearest_size(&st::DOCK_ICONS, if cfg.icon > 0 { cfg.icon as f32 } else { old });
        cfg.dock = st::DOCK_HEIGHTS[st::nearest_size(&st::DOCK_HEIGHTS, height)];
        Glass {
            tint: cfg.tint as f32 / 100.0,
            clarity: cfg.clarity as f32 / 100.0,
            appearance: (cfg.appearance as usize).min(2),
            search: [0, 2, 1][(cfg.search as usize).min(2)], // shown as Off, Icon, Pill
            fill: cfg.fill as usize,
            float: if cfg.float { 2 } else if cfg.shelf { 0 } else { 1 }, // shown as Notch, Hides, Stays
            apps: st::dock_apps(),
            seen: st::dock_seen(),
            frame: 0,
            round: cfg.round as f32 / 100.0,
            font: if st::custom_ui_font().is_some() { 3 } else { (cfg.font as usize).min(3) },
            icon,
            accent: read_accent(),
            cfg,
            wall: wallpaper(),
            wall_id: None,
            logo_id: None,
            wall_size: (16.0, 9.0),
            page: 0,
            welcome: false,
            shot: false,
        }
    }

    fn save(&mut self) {
        self.cfg.tint = (self.tint * 100.0).round() as u8;
        self.cfg.clarity = (self.clarity * 100.0).round() as u8;
        let appearance_changed = self.cfg.appearance != self.appearance as u8;
        self.cfg.appearance = self.appearance as u8;
        self.cfg.search = [0, 2, 1][self.search.min(2)];
        self.cfg.fill = self.fill == 1;
        self.cfg.float = self.float == 2;
        self.cfg.shelf = self.float != 1;
        self.cfg.round = (self.round * 100.0).round() as u8;
        let font_changed = self.cfg.font != self.font.min(3) as u8;
        self.cfg.font = self.font.min(3) as u8;
        self.cfg.icon = st::DOCK_ICONS[self.icon];
        let _ = st::save_glass(&self.cfg);
        if self.font < 3 && st::custom_ui_font().is_some() {
            let _ = st::set_custom_ui_font("");
        } else if font_changed || appearance_changed {
            st::broadcast();
        }
    }

    /// Dark glass, as the settings (or Windows) have it.
    fn dark(&self) -> bool {
        match self.appearance {
            0 => false,
            1 => true,
            _ => !st::mac_light(),
        }
    }

    /// The glass of the dock with these settings, as liquid.rs in the bar makes it: rust-glass's REGULAR glass,
    /// moving towards its CLEAR glass as the clarity rises.
    fn dock_material(&self) -> Material {
        let (r, c, t) = (Material::REGULAR, Material::CLEAR, self.clarity * 0.85);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        Material {
            refraction: mix(r.refraction, c.refraction, t),
            depth: mix(r.depth, c.depth, t),
            outer_refraction: mix(r.outer_refraction, c.outer_refraction, t),
            dispersion: mix(r.dispersion, c.dispersion, t),
            blur: mix(r.blur * 1.25, c.blur, t),
            light_range: (mix(r.light_range.0, c.light_range.0, t), 1.0),
            dark_range: (mix(r.dark_range.0, c.dark_range.0, t), mix(r.dark_range.1, c.dark_range.1, t * 0.6)),
            saturation: mix(r.saturation, c.saturation, t),
            rim: mix(r.rim, c.rim, t),
            inner_glow: mix(r.inner_glow, c.inner_glow, t),
            inner_shadow: mix(r.inner_shadow, c.inner_shadow, t),
            shadow: 0.0,
            light_spill: 0.0,
            ..r
        }
    }

    /// A small dock over the wallpaper that follows the settings as they change: Start, the search pill, apps.
    fn preview(&self, ctx: &mut Context, area: Rect) {
        let n = 6;
        let (icon, h) = st::dock_sizes(st::DOCK_ICONS[self.icon], self.cfg.dock, 0.0);
        let cell = icon + 18.0;
        let search = [0.0, 40.0, 150.0][self.search.min(2)];
        let pill = self.search == 2;
        let tv = if self.cfg.taskview { 40.0 } else { 0.0 };
        let w = 12.0 + cell + search + tv + 29.0 + cell * n as f32 + 12.0;
        let dock = Rect::from_center_size(vec2(area.center().x, area.max.y - h / 2.0 - 22.0), vec2(w, h));
        let radius = (h / 2.0) * (0.12 + 0.88 * self.round);
        ctx.theme.glass_tint = self.tint;
        let dark = self.dark();
        ctx.theme.dark = dark;
        let ink = if dark { Color::WHITE } else { Color::gray(0.1) };
        let accent = hex(ACCENTS[self.accent].2);
        let colors = [accent, Color::ORANGE, Color::GREEN, Color::PINK, Color::INDIGO, Color::TEAL];
        let icons = [Icon::Folder, Icon::Mail, Icon::Music, Icon::Photo, Icon::Calendar, Icon::Gear];
        let dots = self.cfg.dots;
        Panel::new("preview-dock", dock).corner(Corner::Radius(radius)).material(self.dock_material()).padding(0.0).show(ctx, |ui| {
            let mut p = ui.painter();
            let mid = dock.center().y;
            let mut x = dock.min.x + 12.0;
            p.icon(vec2(x + cell / 2.0, mid), icon * 0.6, Icon::Grid, ink.alpha(0.9));
            x += cell;
            if pill {
                let r = rect(x + 8.0, dock.min.y + 6.0, search - 8.0, h - 12.0);
                p.fill(r, Corner::Capsule, Color::WHITE.alpha(if dark { 0.1 } else { 0.5 }));
                p.icon(vec2(r.min.x + 18.0, mid), 13.0, Icon::Search, ink.alpha(0.6));
            } else if search > 0.0 {
                p.icon(vec2(x + search / 2.0, mid), 16.0, Icon::Search, ink.alpha(0.9));
            }
            x += search;
            if tv > 0.0 {
                p.icon(vec2(x + tv / 2.0, mid), 17.0, Icon::Layers, ink.alpha(0.9));
                x += tv;
            }
            p.fill(rect(x + 14.0, dock.min.y + 13.0, 1.0, h - 26.0), Corner::Radius(0.0), ink.alpha(0.2));
            x += 29.0;
            for i in 0..n {
                let cx = x + cell * (i as f32 + 0.5);
                if i == 1 {
                    p.fill(rect(cx - cell / 2.0 + 4.0, dock.min.y + 3.0, cell - 8.0, h - 6.0), Corner::Radius(9.0), ink.alpha(0.13));
                }
                let r = Rect::from_center_size(vec2(cx, mid - 1.0), vec2(icon, icon));
                p.gradient(r, icon * 0.23, colors[i].lerp(Color::WHITE, 0.18), colors[i], vec2(0.0, 1.0));
                p.icon(r.center(), icon * 0.5, icons[i], Color::WHITE);
                if dots && i < 3 {
                    let lw = if i == 1 { 14.0 } else { 5.0 };
                    p.fill(Rect::from_center_size(vec2(cx, dock.max.y - 3.5), vec2(lw, 2.0)), Corner::Capsule, ink.alpha(if i == 1 { 0.8 } else { 0.46 }));
                }
            }
        });
        ctx.theme.dark = true;
    }
}

impl App for Glass {
    fn setup(&mut self, ctx: &mut Context) {
        if self.welcome && !self.shot {
            st::welcome_seen();
        }
        ctx.theme.dark = true;
        ctx.theme.accent = hex(ACCENTS[self.accent].2);
        if let Some((w, h, px)) = self.wall.take() {
            self.wall_size = (w as f32, h as f32);
            self.wall_id = Some(ctx.add_image(w, h, px));
        }
        if let Some((w, h, px)) = logo() {
            self.logo_id = Some(ctx.add_image(w, h, px));
        }
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        let screen = ctx.screen;
        ctx.theme.dark = true;
        ctx.theme.accent = hex(ACCENTS[self.accent].2);
        // the wallpaper, cropped to fill the window
        match self.wall_id {
            Some(id) => {
                let (iw, ih) = self.wall_size;
                let s = screen.expand(64.0);
                let (sw, sh) = (s.width(), s.height());
                let (u, v) = if iw / ih > sw / sh { ((sw / sh) * ih / iw, 1.0) } else { (1.0, (sh / sw) * iw / ih) };
                let uv = rect((1.0 - u) / 2.0, (1.0 - v) / 2.0, u, v);
                ctx.background().image(s, 0.0, id, uv, Color::WHITE);
            }
            None => ctx.background().gradient(screen.expand(64.0), 0.0, hex(0x2A7F8C), hex(0xD07A2C), vec2(0.5, 0.5)), // the ring's own teal and amber
        }

        let before = (self.cfg, self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent, self.search, self.fill, self.float);
        if self.welcome {
            self.welcome(ctx);
        } else {
            self.settings(ctx);
        }
        if before != (self.cfg, self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent, self.search, self.fill, self.float) {
            if before.7 != self.accent {
                write_accent(self.accent);
            }
            self.save();
        }
    }
}

impl Glass {
    /// The settings: a sidebar, the page it picks and the dock's preview under it.
    fn settings(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        // the sidebar
        let side = rect(16.0, 16.0, 200.0, screen.height() - 32.0);
        Panel::new("side", side).padding(14.0).show(ctx, |ui| {
            ui.space(6.0);
            if let Some(id) = self.logo_id {
                ui.image(id, vec2(54.0, 54.0), 0.0);
                ui.space(8.0);
            }
            ui.heading("Oxid");
            ui.secondary(t!("Liquid Glass для WinRust", "Liquid Glass for WinRust", ja: "WinRust 向けの Liquid Glass", zh: "适用于 WinRust 的 Liquid Glass", tw: "適用於 WinRust 的 Liquid Glass", ko: "WinRust용 Liquid Glass"));
            ui.space(14.0);
            nav_list(ui, &mut self.page, &[(Icon::Drop, t!("Оформление", "Appearance", ja: "外観", zh: "外观", tw: "外觀", ko: "모양")), (Icon::Grid, t!("Док", "Dock", ja: "ドック", zh: "程序坞", tw: "Dock", ko: "Dock")), (Icon::Home, t!("Пуск и часы", "Start & Clock", ja: "スタートと時計", zh: "开始菜单和时钟", tw: "開始功能表與時鐘", ko: "시작 및 시계"))]);
            ui.space(10.0);
            if ui.link(t!("Приветствие", "Welcome page", ja: "ウェルカム ページ", zh: "欢迎页面", tw: "歡迎頁面", ko: "시작 페이지")).clicked() {
                self.welcome = true;
            }
        });

        let main = Rect { min: vec2(side.max.x + 16.0, 16.0), max: vec2(screen.max.x - 16.0, screen.max.y - 16.0) };
        let preview_h = 150.0;
        let content = Rect { min: main.min, max: vec2(main.max.x, main.max.y - preview_h) };
        let mut cfg = self.cfg;
        if self.font != 3 && st::custom_ui_font().is_some() {
            self.font = 3;
        }
        let (mut tint, mut clarity, mut appearance, mut round, mut font, mut icon, mut accent) = (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent);
        let (mut search, mut fill, mut float) = (self.search, self.fill, self.float);
        // the apps to offer: the ones on the dock now, and the ones already chosen
        self.frame += 1;
        if self.frame % 90 == 1 {
            self.seen = st::dock_seen();
        }
        let mut offer = self.seen.clone();
        for a in &self.apps {
            if !offer.iter().any(|x| &x.0 == a) {
                offer.push((a.clone(), a.trim_end_matches(".exe").to_string()));
            }
        }
        let mut apps = self.apps.clone();
        let page = self.page;
        Panel::new("main", content).padding(18.0).show(ctx, |ui| {
            ScrollArea::new().show(ui, |ui| match page {
                0 => {
                    section(ui, t!("Материал", "Material", ja: "マテリアル", zh: "材质", tw: "材質", ko: "재질"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new("Liquid Glass").icon(Icon::Drop, Color::TEAL).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.liquid));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Тема", "Appearance", ja: "テーマ", zh: "主题", tw: "主題", ko: "테마")).icon(Icon::Moon, Color::PURPLE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut appearance, &[t!("Светлая", "Light", ja: "ライト", zh: "浅色", tw: "淺色", ko: "라이트"), t!("Тёмная", "Dark", ja: "ダーク", zh: "深色", tw: "深色", ko: "다크"), t!("Авто", "Auto", ja: "自動", zh: "自动", tw: "自動", ko: "자동")]).width(250.0));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Оттенок", "Tint", ja: "色合い", zh: "色调", tw: "色調", ko: "색조")).icon(Icon::Layers, Color::INDIGO).show(ui, |ui| {
                            ui.add(Slider::new(&mut tint, 0.0..=1.0).width(200.0));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Прозрачность", "Clarity", ja: "透明度", zh: "透明度", tw: "透明度", ko: "투명도")).icon(Icon::Eye, Color::BLUE).show(ui, |ui| {
                            ui.add(Slider::new(&mut clarity, 0.0..=1.0).width(200.0));
                        });
                        if cfg.liquid {
                            ui.separator();
                            SettingsRow::new(t!("Обновление", "Refresh", ja: "更新", zh: "刷新", tw: "重新整理", ko: "새로 고침")).icon(Icon::Layers, Color::GREEN).show(ui, |ui| {
                                const EVERY: [u8; 5] = [0, 1, 2, 5, 10];
                                let was = EVERY.iter().rposition(|&s| s <= cfg.look).unwrap_or(0);
                                let mut pick = was;
                                ui.add(Segmented::new(&mut pick, &[t!("Выкл", "Off", ja: "オフ", zh: "关", tw: "關", ko: "끔"), t!("1 с", "1 s", ja: "1 秒", zh: "1 秒", tw: "1 秒", ko: "1초"), t!("2 с", "2 s", ja: "2 秒", zh: "2 秒", tw: "2 秒", ko: "2초"), t!("5 с", "5 s", ja: "5 秒", zh: "5 秒", tw: "5 秒", ko: "5초"), t!("10 с", "10 s", ja: "10 秒", zh: "10 秒", tw: "10 秒", ko: "10초")]).width(280.0));
                                if pick != was {
                                    cfg.look = EVERY[pick];
                                }
                            });
                            ui.caption(match cfg.look {
                                0 => t!("Стекло обновляет фон только когда окно появляется, исчезает или двигается под доком.", "The glass looks at what is behind it only when a window comes, goes or moves under the dock.", ja: "ガラスは、ウィンドウがドックの下に現れたとき、消えたとき、動いたときにだけ背後を更新します。", zh: "仅当窗口出现在程序坞下方、离开或移动时，玻璃才会刷新其背后的内容。", tw: "只有當視窗出現在 Dock 下方、離開或移動時，玻璃才會更新其後方的內容。", ko: "창이 Dock 아래에 나타나거나 사라지거나 움직일 때만 유리가 뒤쪽 화면을 갱신합니다."),
                                1 => t!("Стекло обновляет фон каждую секунду, пока под доком есть окно, плавно переходя к новому кадру. Больше всего нагружает процессор.", "The glass looks at what is behind it every second while a window lies under the dock, and blends each look into the next: it never stands still. Uses the most processor time.", ja: "ドックの下にウィンドウがある間、ガラスは 1 秒ごとに背後を更新し、新しいフレームへなめらかに切り替えます。止まることはありません。プロセッサの負荷が最も高くなります。", zh: "只要程序坞下方有窗口，玻璃就每秒刷新一次背后的内容，并平滑过渡到新画面，不会静止。占用的处理器时间最多。", tw: "只要 Dock 下方有視窗，玻璃就會每秒更新一次後方的內容，並平滑過渡到新畫面，不會靜止。佔用的處理器時間最多。", ko: "Dock 아래에 창이 있는 동안 유리가 1초마다 뒤쪽 화면을 갱신하고 새 화면으로 부드럽게 전환하므로 멈추지 않습니다. 프로세서를 가장 많이 사용합니다."),
                                _ => t!("Как часто стекло обновляет фон, пока под доком есть окно. Каждый новый кадр плавно проявляется за секунду.", "How often the glass looks at what is behind it while a window lies under the dock. Each new look is blended in over a second.", ja: "ドックの下にウィンドウがある間、ガラスが背後を更新する頻度です。新しい画面は 1 秒かけてなめらかに切り替わります。", zh: "程序坞下方有窗口时，玻璃刷新背后内容的频率。每个新画面会在一秒内平滑过渡。", tw: "Dock 下方有視窗時，玻璃更新後方內容的頻率。每個新畫面會在一秒內平滑過渡。", ko: "Dock 아래에 창이 있는 동안 유리가 뒤쪽 화면을 갱신하는 빈도입니다. 새 화면은 1초에 걸쳐 부드럽게 전환됩니다."),
                            });
                        }
                    });
                    section(ui, t!("Акцент", "Accent", ja: "アクセント", zh: "强调色", tw: "輔色", ko: "강조 색"), |ui| {
                        ui.horizontal(|ui| swatches(ui, &mut accent));
                    });
                    section(ui, t!("Шрифт", "Font", ja: "フォント", zh: "字体", tw: "字型", ko: "글꼴"), |ui| {
                        ui.add(Segmented::new(&mut font, &["Inter", "Segoe UI Variable", "Segoe UI", t!("Другой", "Other", ja: "その他", zh: "其他", tw: "其他", ko: "기타")]).fit());
                        if font == 3 {
                            let name = st::custom_ui_font().unwrap_or_default();
                            if name.is_empty() {
                                ui.caption(t!("Выберите шрифт в настройках WinRust (Персонализация → Оформление).", "Choose a custom font in WinRust Settings (Personalization → Appearance).", ja: "WinRust の設定（個人用設定 → 外観）でフォントを選んでください。", zh: "请在 WinRust 设置（个性化 → 外观）中选择字体。", tw: "請在 WinRust 設定（個人化 → 外觀）中選擇字型。", ko: "WinRust 설정(개인 설정 → 모양)에서 글꼴을 선택하세요."));
                            } else {
                                let note = format!("{}: {name}", t!("Выбрано в настройках WinRust", "Selected in WinRust Settings", ja: "WinRust の設定で選択済み", zh: "已在 WinRust 设置中选择", tw: "已在 WinRust 設定中選擇", ko: "WinRust 설정에서 선택됨"));
                                ui.caption(&note);
                            }
                        } else {
                            ui.caption(t!("Inter: открытый шрифт, наиболее близкий к шрифту macOS.", "Inter is the open font closest to the Mac's own.", ja: "Inter は macOS の標準フォントに最も近いオープンなフォントです。", zh: "Inter 是最接近 macOS 自带字体的开源字体。", tw: "Inter 是最接近 macOS 內建字型的開放原始碼字型。", ko: "Inter는 macOS 기본 글꼴에 가장 가까운 오픈 글꼴입니다."));
                        }
                    });
                }
                1 => {
                    section(ui, t!("Док", "Dock", ja: "ドック", zh: "程序坞", tw: "Dock", ko: "Dock"), |ui| {
                        ui.spacing = 4.0;
                        let mut height = st::nearest_size(&st::DOCK_HEIGHTS, cfg.dock as f32);
                        SettingsRow::new(t!("Размер дока", "Dock size", ja: "ドックのサイズ", zh: "程序坞大小", tw: "Dock 大小", ko: "Dock 크기")).icon(Icon::Window, Color::TEAL).show(ui, |ui| {
                            ui.add(Segmented::new(&mut height, &["XS", "S", "M", "L", "XL"]).width(230.0));
                        });
                        cfg.dock = st::DOCK_HEIGHTS[height.min(4)];
                        ui.separator();
                        SettingsRow::new(t!("Размер значков", "Icon size", ja: "アイコンのサイズ", zh: "图标大小", tw: "圖示大小", ko: "아이콘 크기")).icon(Icon::Grid, Color::BLUE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut icon, &["XS", "S", "M", "L", "XL"]).width(230.0));
                        });
                        ui.caption(t!("Часы и значки состояния подстраиваются под высоту дока. У значков остаётся отступ сверху и снизу, поэтому на небольшом доке они меньше.", "The clock and the status symbols follow the dock size. An icon keeps a little air above and below, so a small dock holds a smaller icon.", ja: "時計とステータス アイコンはドックの高さに合わせて変わります。アイコンは上下に少し余白を取るため、小さいドックではアイコンも小さくなります。", zh: "时钟和状态图标会随程序坞的高度调整。图标上下会留出一点空隙，因此较小的程序坞中图标也较小。", tw: "時鐘和狀態圖示會隨 Dock 的高度調整。圖示上下會留出一點空隙，因此較小的 Dock 中圖示也較小。", ko: "시계와 상태 아이콘은 Dock 높이에 맞춰 조정됩니다. 아이콘은 위아래로 약간의 여백을 두므로 작은 Dock에서는 아이콘도 작아집니다."));
                        ui.separator();
                        SettingsRow::new(t!("Скругление", "Roundness", ja: "角の丸み", zh: "圆角", tw: "圓角", ko: "모서리 둥글기")).icon(Icon::Window, Color::PURPLE).show(ui, |ui| {
                            ui.add(Slider::new(&mut round, 0.0..=1.0).width(200.0));
                        });
                    });
                    section(ui, t!("Развёрнутые окна", "Maximized apps", ja: "最大化したウィンドウ", zh: "最大化的窗口", tw: "最大化的視窗", ko: "최대화한 창"), |ui| {
                        ui.spacing = 4.0;
                        ui.add(Segmented::new(&mut fill, &[t!("Над доком", "With the dock below", ja: "ドックの上", zh: "在程序坞上方", tw: "在 Dock 上方", ko: "Dock 위"), t!("Во весь экран", "Full screen", ja: "全画面", zh: "全屏", tw: "全螢幕", ko: "전체 화면")]).fit());
                        ui.caption(if fill == 1 { t!("Развёрнутые окна занимают весь экран. Выбранные ниже приложения останавливаются над доком.", "Maximized apps take the whole screen. The apps switched on below keep the dock under them instead.", ja: "最大化したウィンドウは画面全体を使います。下でオンにしたアプリは、代わりにドックを下に残します。", zh: "最大化的窗口占满整个屏幕。下方开启的应用则会保留其下方的程序坞。", tw: "最大化的視窗會佔滿整個螢幕。下方開啟的應用程式則會保留其下方的 Dock。", ko: "최대화한 창이 화면 전체를 차지합니다. 아래에서 켠 앱은 대신 Dock을 아래에 유지합니다.") } else { t!("Развёрнутые окна останавливаются над доком. Выбранные ниже приложения занимают весь экран.", "Maximized apps stop above the dock. The apps switched on below take the whole screen instead.", ja: "最大化したウィンドウはドックの上で止まります。下でオンにしたアプリは、代わりに画面全体を使います。", zh: "最大化的窗口停在程序坞上方。下方开启的应用则会占满整个屏幕。", tw: "最大化的視窗會停在 Dock 上方。下方開啟的應用程式則會佔滿整個螢幕。", ko: "최대화한 창이 Dock 위에서 멈춥니다. 아래에서 켠 앱은 대신 화면 전체를 차지합니다.") });
                        ui.separator();
                        SettingsRow::new(t!("Док поверх полноэкранного окна", "Dock over a full-screen app", ja: "全画面アプリ上のドック", zh: "全屏应用上的程序坞", tw: "全螢幕應用程式上的 Dock", ko: "전체 화면 앱 위의 Dock")).icon(Icon::Eye, Color::TEAL).show(ui, |ui| {
                            ui.add(Segmented::new(&mut float, &[t!("Выступ", "Notch", ja: "切り込み", zh: "凹槽", tw: "凹槽", ko: "노치"), t!("Скрыт", "Hides", ja: "隠す", zh: "隐藏", tw: "隱藏", ko: "숨김"), t!("Поверх", "Stays", ja: "前面に表示", zh: "置顶", tw: "置頂", ko: "위에 표시")]).width(280.0));
                        });
                        ui.caption(match float {
                            0 => t!("Док сворачивается в компактный выступ у нижнего края с запущенными приложениями и часами. Наведите на него, чтобы поднять док.", "The dock folds into a small notch on the bottom edge with the running apps and the clock. It stands up when you point at it.", ja: "ドックは、実行中のアプリと時計を載せた小さな切り込みとして下端に折りたたまれます。ポイントすると元の大きさに戻ります。", zh: "程序坞会折叠成屏幕下边缘的一个小凹槽，其中带有正在运行的应用和时钟。指向它时程序坞会升起。", tw: "Dock 會收合成螢幕下緣的一個小凹槽，其中帶有執行中的應用程式和時鐘。指向它時 Dock 會升起。", ko: "Dock이 실행 중인 앱과 시계를 담은 작은 노치로 아래쪽 가장자리에 접힙니다. 포인터를 가져가면 Dock이 올라옵니다."),
                            1 => t!("Док полностью скрывается, пока курсор не коснётся нижнего края экрана.", "The dock hides completely until the pointer reaches the bottom edge of the screen.", ja: "ポインターが画面の下端に触れるまで、ドックは完全に隠れます。", zh: "程序坞会完全隐藏，直到指针触及屏幕下边缘。", tw: "Dock 會完全隱藏，直到指標碰到螢幕下緣。", ko: "포인터가 화면 아래쪽 가장자리에 닿을 때까지 Dock이 완전히 숨겨집니다."),
                            _ => t!("Док остаётся видимым поверх полноэкранных приложений.", "The dock stays visible over full-screen apps.", ja: "ドックは全画面アプリの上に表示されたままになります。", zh: "程序坞会一直显示在全屏应用上方。", tw: "Dock 會一直顯示在全螢幕應用程式上方。", ko: "Dock이 전체 화면 앱 위에 계속 표시됩니다."),
                        });
                        for (exe, name) in &offer {
                            ui.separator();
                            let mut on = apps.contains(exe);
                            SettingsRow::new(name).icon(Icon::Window, if on { Color::BLUE } else { Color::gray(0.45) }).show(ui, |ui| {
                                ui.add(Toggle::new(&mut on));
                            });
                            if on != apps.contains(exe) {
                                if on { apps.push(exe.clone()) } else { apps.retain(|a| a != exe) }
                            }
                        }
                    });
                    section(ui, t!("На доке", "On the dock", ja: "ドック上の項目", zh: "程序坞上的项目", tw: "Dock 上的項目", ko: "Dock의 항목"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Поиск", "Search", ja: "検索", zh: "搜索", tw: "搜尋", ko: "검색")).icon(Icon::Search, Color::ORANGE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut search, &[t!("Выкл", "Off", ja: "オフ", zh: "关", tw: "關", ko: "끔"), t!("Значок", "Icon", ja: "アイコン", zh: "图标", tw: "圖示", ko: "아이콘"), t!("Поле", "Pill", ja: "ボックス", zh: "搜索框", tw: "搜尋方塊", ko: "검색 상자")]).width(240.0));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Представление задач и рабочие столы", "Task View and desktops", ja: "タスク ビューと仮想デスクトップ", zh: "任务视图和桌面", tw: "工作檢視與桌面", ko: "작업 보기 및 데스크톱")).icon(Icon::Layers, Color::INDIGO).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.taskview));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Уведомления", "Notifications", ja: "通知", zh: "通知", tw: "通知", ko: "알림")).icon(Icon::Bell, Color::RED).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.bell));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Индикаторы запущенных приложений", "Show running apps", ja: "実行中のアプリのインジケーター", zh: "运行中应用的指示点", tw: "執行中應用程式的指示點", ko: "실행 중인 앱 표시기")).icon(Icon::Flash, Color::GREEN).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.dots));
                        });
                    });
                }
                _ => {
                    section(ui, t!("Пуск", "Start", ja: "スタート", zh: "开始", tw: "開始", ko: "시작"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Быстрый доступ", "Quick access", ja: "クイック アクセス", zh: "快速访问", tw: "快速存取", ko: "빠른 액세스")).icon(Icon::Star, Color::YELLOW).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.favorites));
                        });
                        if cfg.favorites {
                            SettingsRow::new(t!("Строки", "Rows", ja: "行数", zh: "行数", tw: "列數", ko: "행 수")).show(ui, |ui| {
                                let mut rows = (cfg.rows as usize).clamp(1, 4) - 1;
                                ui.add(Segmented::new(&mut rows, &["1", "2", "3", "4"]).width(200.0));
                                cfg.rows = rows as u8 + 1;
                            });
                            SettingsRow::new(t!("Заполнять часто открываемыми приложениями", "Fill up with the apps you open most", ja: "よく使うアプリで埋める", zh: "用常用应用补全", tw: "以常用應用程式補滿", ko: "자주 여는 앱으로 채우기")).show(ui, |ui| {
                                ui.add(Toggle::new(&mut cfg.mostused));
                            });
                        }
                        ui.caption(if cfg.mostused {
                            t!("По шесть приложений в строке: закреплённые в Пуске, затем часто открываемые. Если закреплено больше, добавляется строка. Правый клик по плитке закрепляет или открепляет её.", "Six apps a row: the ones pinned to Start, then the ones you open most. More pins than the rows hold add a row. Right-click a tile to pin it or take it off.", ja: "1 行に 6 個のアプリを表示します。スタートにピン留めしたアプリ、続いてよく使うアプリの順です。ピン留めが行数を超える場合は行が追加されます。タイルを右クリックするとピン留め／解除できます。", zh: "每行六个应用：先是固定到开始菜单的应用，然后是常用应用。固定的应用超出现有行数时会增加一行。右键单击磁贴可固定或取消固定。", tw: "每列六個應用程式：先是釘選到開始功能表的應用程式，接著是常用的應用程式。釘選的應用程式超出現有列數時會新增一列。在磚上按一下滑鼠右鍵即可釘選或取消釘選。", ko: "한 줄에 앱 6개: 시작에 고정한 앱이 먼저, 그다음 자주 여는 앱이 표시됩니다. 고정한 앱이 더 많으면 줄이 추가됩니다. 타일을 마우스 오른쪽 단추로 클릭하면 고정하거나 해제할 수 있습니다.")
                        } else {
                            t!("По шесть приложений в строке: только закреплённые в Пуске. Если закреплено больше, добавляется строка. Правый клик по приложению в списке закрепляет его.", "Six apps a row: only the ones pinned to Start. More pins than the rows hold add a row. Right-click an app in the list to pin it.", ja: "1 行に 6 個のアプリを表示します。スタートにピン留めしたアプリのみです。ピン留めが行数を超える場合は行が追加されます。リスト内のアプリを右クリックするとピン留めできます。", zh: "每行六个应用：仅显示固定到开始菜单的应用。固定的应用超出现有行数时会增加一行。右键单击列表中的应用可将其固定。", tw: "每列六個應用程式：僅顯示釘選到開始功能表的應用程式。釘選的應用程式超出現有列數時會新增一列。在清單中的應用程式上按一下滑鼠右鍵即可釘選。", ko: "한 줄에 앱 6개: 시작에 고정한 앱만 표시됩니다. 고정한 앱이 더 많으면 줄이 추가됩니다. 목록의 앱을 마우스 오른쪽 단추로 클릭하면 고정할 수 있습니다.")
                        });
                    });
                    section(ui, t!("Список приложений", "App list", ja: "アプリ リスト", zh: "应用列表", tw: "應用程式清單", ko: "앱 목록"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Недавние приложения сверху", "Recent apps first", ja: "最近のアプリを先頭に表示", zh: "最近的应用置顶", tw: "最近的應用程式置頂", ko: "최근 앱을 맨 위에")).icon(Icon::Layers, Color::BLUE).show(ui, |ui| {
                            let mut pick = match cfg.recent { 0 => 0, 1..=4 => 1, 5..=6 => 2, _ => 3 };
                            ui.add(Segmented::new(&mut pick, &[t!("Выкл", "Off", ja: "オフ", zh: "关", tw: "關", ko: "끔"), "4", "6", "8"]).width(200.0));
                            cfg.recent = [0, 4, 6, 8][pick];
                        });
                        ui.caption(if cfg.recent == 0 { t!("Список идёт по алфавиту.", "The list runs from A to Z.", ja: "リストは名前順に並びます。", zh: "列表按字母顺序排列。", tw: "清單依字母順序排列。", ko: "목록이 가나다순으로 정렬됩니다.") } else { t!("Сначала идут недавно установленные приложения (пока вы их не откроете), затем последние открытые. Остальные по алфавиту.", "Apps you just installed lead the list until you open them, then the ones you used last. The rest follows from A to Z.", ja: "インストールしたばかりのアプリが開くまで先頭に表示され、その後に最後に使ったアプリが続きます。残りは名前順です。", zh: "刚安装的应用在打开之前排在最前，其后是最近使用的应用。其余按字母顺序排列。", tw: "剛安裝的應用程式在開啟之前會排在最前面，接著是最近使用的應用程式。其餘依字母順序排列。", ko: "방금 설치한 앱은 열기 전까지 맨 위에 표시되고, 그다음 최근에 사용한 앱이 표시됩니다. 나머지는 가나다순입니다.") });
                        ui.separator();
                        SettingsRow::new(t!("Магазин модов", "Mod store", ja: "MOD ストア", zh: "模组商店", tw: "模組商店", ko: "모드 스토어")).icon(Icon::Download, Color::PURPLE).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.store));
                        });
                        ui.caption(t!("Строка магазина модов WinRust вверху меню Пуск. Требует поиск WinRust.", "A row for WinRust's mod store at the top of Start. It needs WinRust's search.", ja: "スタートの上部に WinRust の MOD ストアの行を表示します。WinRust の検索が必要です。", zh: "在开始菜单顶部显示 WinRust 模组商店一行。需要 WinRust 搜索。", tw: "在開始功能表頂端顯示 WinRust 模組商店一列。需要 WinRust 搜尋。", ko: "시작 맨 위에 WinRust 모드 스토어 줄을 표시합니다. WinRust 검색이 필요합니다."));
                    });
                    section(ui, t!("Боковой список", "Side list", ja: "サイド リスト", zh: "侧边列表", tw: "側邊清單", ko: "사이드 목록"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Папки и инструменты рядом со списком", "Places and tools beside the list", ja: "リストの横にフォルダーとツールを表示", zh: "在列表旁显示文件夹和工具", tw: "在清單旁顯示資料夾和工具", ko: "목록 옆에 폴더와 도구 표시")).icon(Icon::Folder, Color::TEAL).show(ui, |ui| {
                            let mut on = cfg.links != 0;
                            ui.add(Toggle::new(&mut on));
                            if on != (cfg.links != 0) {
                                cfg.links = if on { st::START_LINKS_DEFAULT } else { 0 };
                            }
                        });
                        if cfg.links != 0 {
                            let half = st::START_LINKS.len().div_ceil(2);
                            let mut links = cfg.links;
                            ui.grid(2, 16.0, |ui, col| {
                                for (i, link) in st::START_LINKS.iter().enumerate().filter(|(i, _)| (*i >= half) == (col == 1)) {
                                    let mut on = links & (1 << i) != 0;
                                    ui.checkbox(&mut on, winrust_common::tables::extra(link.1, t!(link.2, link.1)));
                                    links = links & !(1 << i) | (on as u32) << i;
                                }
                            });
                            cfg.links = links;
                            ui.caption(t!("Показываются в этом порядке. В Пуске помещается десять пунктов. Во время ввода их заменяют результаты поиска.", "Shown in this order. Start has room for ten. Search results take their place while you type.", ja: "この順序で表示されます。スタートには 10 項目まで入ります。入力中は検索結果に置き換わります。", zh: "按此顺序显示。开始菜单最多可容纳十项。输入时会由搜索结果取代。", tw: "依此順序顯示。開始功能表最多可容納十個項目。輸入時會由搜尋結果取代。", ko: "이 순서로 표시됩니다. 시작에는 10개까지 들어갑니다. 입력하는 동안에는 검색 결과로 대체됩니다."));
                        }
                    });
                    section(ui, t!("Часы", "Clock", ja: "時計", zh: "时钟", tw: "時鐘", ko: "시계"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Показывать секунды", "Show seconds", ja: "秒を表示", zh: "显示秒数", tw: "顯示秒數", ko: "초 표시")).icon(Icon::Calendar, Color::RED).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.seconds));
                        });
                    });
                }
            });
        });
        self.cfg = cfg;
        (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent) = (tint, clarity, appearance, round, font, icon, accent);
        (self.search, self.fill, self.float) = (search, fill, float);
        if apps != self.apps {
            st::set_dock_apps(&apps);
            self.apps = apps;
        }

        let area = Rect { min: vec2(main.min.x, main.max.y - preview_h), max: main.max };
        self.preview(ctx, area);
    }
}

/// Draws the window into a PNG without opening it: for the screenshots, and to look at a page while working on it.
fn shot(file: &str, app: &mut Glass, (w, h): (f32, f32)) -> Result<(), String> {
    app.shot = true;
    let scale = 2.0;
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let mut host = rust_glass::headless::Headless::new(pw, ph, scale)?;
    app.setup(&mut host.ctx);
    host.settle(app, 3.0);
    image::save_buffer(file, &host.pixels(), pw, ph, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut app = Glass::load();
    // asked for, or nobody has been here yet: the bar opens the page after a first install, this covers its failing to
    app.welcome = args.iter().any(|a| a == "--welcome") || st::welcome_due();
    let size = if app.welcome { welcome::WINDOW } else { (820.0, 640.0) };
    if let Some(file) = args.iter().position(|a| a == "--shot").and_then(|i| args.get(i + 1)) {
        // --page <n> [--tall <height>]: that page of the settings, in a window tall enough to see all of it
        let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)?.parse::<f32>().ok());
        app.page = arg("--page").map_or(0, |n| n as usize).min(2);
        return shot(file, &mut app, (size.0, arg("--tall").unwrap_or(size.1)));
    }
    let options = Options { title: "Oxid".into(), size, min_size: (700.0, 540.0), title_bar_follows_theme: true, icon: logo().map(|(width, height, rgba)| rust_glass::WindowIcon { width, height, rgba }), ..Default::default() };
    run(options, app)
}

#[cfg(test)]
mod accent_tests {
    use super::*;

    #[test]
    fn accent_index_converts_to_colorref() {
        assert_eq!(accent_colorref(0), None);
        assert_eq!(accent_colorref(1), Some(st::rgb(0xBF, 0x5A, 0xF2)));
        assert_eq!(accent_colorref(3), Some(st::rgb(0xFF, 0x45, 0x3A)));
        assert_eq!(accent_colorref(ACCENTS.len()), None);
    }
}
