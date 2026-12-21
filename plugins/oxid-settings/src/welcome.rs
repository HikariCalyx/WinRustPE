//! The welcome page: the five choices that shape the dock most, a few things that are good to know, and the dock's
//! preview under them. The bar opens it once after a first install (`oxid-settings --welcome`); "Welcome page" in the
//! sidebar of the settings brings it back.
//!
//! Nothing is written until something is chosen: what the page shows first is what the dock already is, the defaults
//! of `st::GLASS_DEFAULT`.

use super::*;
use rust_glass::context::HostCommand;

/// The window the page opens in: room for every choice without scrolling.
pub(crate) const WINDOW: (f32, f32) = (880.0, 680.0);

/// The three sizes offered here, as places in `st::DOCK_HEIGHTS` and `st::DOCK_ICONS`: S, M and XL of the settings.
const SIZES: [usize; 3] = [1, 2, 4];

fn tips() -> [(Icon, Color, &'static str); 5] {
    [
        (Icon::Gear, Color::INDIGO, t!("Нажмите правой кнопкой по доку и выберите «Настройки Oxid», чтобы вернуться к этим параметрам.", "Right-click the dock and choose Oxid settings to come back to all of this.", ja: "ドックを右クリックして「Oxid の設定」を選ぶと、ここに戻れます。", zh: "右键单击程序坞并选择“Oxid 设置”，即可回到这里。", tw: "在 Dock 上按一下滑鼠右鍵並選擇「Oxid 設定」，即可回到這裡。", ko: "Dock을 마우스 오른쪽 단추로 클릭하고 'Oxid 설정'을 선택하면 여기로 돌아올 수 있습니다.")),
        (Icon::Camera, Color::BLUE, t!("Print Screen позволяет выбрать область экрана. Нажмите на уведомление после снимка, чтобы сделать пометки.", "Print Screen lets you pick an area. Click the notice that follows to mark the picture up.", ja: "Print Screen キーで範囲を選択できます。撮影後に表示される通知をクリックすると、画像に書き込みできます。", zh: "按 Print Screen 可选取屏幕区域。单击随后出现的通知即可在图片上添加标注。", tw: "按 Print Screen 可選取螢幕區域。按一下隨後出現的通知，即可在圖片上加上註解。", ko: "Print Screen 키로 영역을 선택할 수 있습니다. 이어서 나타나는 알림을 클릭하면 이미지에 표시를 할 수 있습니다.")),
        (Icon::Layers, Color::PURPLE, t!("Наведите курсор на приложение на доке, чтобы увидеть его окна, и нажмите на нужное.", "Point at an app on the dock to see its windows, then click the one you want.", ja: "ドック上のアプリをポイントするとそのウィンドウが表示されます。目的のウィンドウをクリックしてください。", zh: "指向程序坞上的应用即可查看其窗口，然后单击所需的窗口。", tw: "指向 Dock 上的應用程式即可檢視其視窗，然後按一下所需的視窗。", ko: "Dock의 앱에 포인터를 가져가면 해당 창이 표시됩니다. 원하는 창을 클릭하세요.")),
        (Icon::Window, Color::TEAL, t!("Нажмите в правый нижний угол экрана, чтобы показать рабочий стол.", "Click the bottom right corner of the screen to show the desktop.", ja: "画面の右下隅をクリックするとデスクトップが表示されます。", zh: "单击屏幕右下角即可显示桌面。", tw: "按一下螢幕右下角即可顯示桌面。", ko: "화면 오른쪽 아래 모서리를 클릭하면 바탕 화면이 표시됩니다.")),
        (Icon::Info, Color::ORANGE, t!("Не подошло? Переключите стиль через контекстное меню панели или удалите WinRust через WinRust.exe или Параметры Windows -> Установленные приложения.", "Not for you? Switch style from the bar's right-click menu, or uninstall via WinRust.exe or Windows Settings -> Installed apps.", ja: "合わなかった場合は、バーの右クリック メニューからスタイルを切り替えるか、WinRust.exe または Windows の設定 -> インストールされているアプリからアンインストールしてください。", zh: "不合适？可通过任务栏的右键菜单切换样式，或通过 WinRust.exe 或 Windows 设置 -> 已安装的应用将其卸载。", tw: "不適合嗎？可透過列的滑鼠右鍵功能表切換樣式，或透過 WinRust.exe 或 Windows 設定 -> 已安裝的應用程式將其解除安裝。", ko: "맞지 않나요? 막대의 마우스 오른쪽 단추 메뉴에서 스타일을 바꾸거나, WinRust.exe 또는 Windows 설정 -> 설치된 앱에서 제거하세요.")),
    ]
}

/// Which of the three sizes a dock `dock` logical px high is nearest to.
pub(crate) fn size_of(dock: u8) -> usize {
    st::nearest_size(&SIZES.map(|i| st::DOCK_HEIGHTS[i]), dock as f32)
}

/// What a maximized window does, in the user's words.
fn maximized(fill: usize, float: usize) -> &'static str {
    match (fill, float) {
        (0, _) => t!("Развёрнутые окна останавливаются над доком, поэтому он всегда на виду.", "Windows you maximize stop above the dock, so it is always in view.", ja: "最大化したウィンドウはドックの上で止まるため、ドックが常に見えます。", zh: "最大化的窗口停在程序坞上方，因此程序坞始终可见。", tw: "最大化的視窗會停在 Dock 上方，因此 Dock 一直可見。", ko: "최대화한 창이 Dock 위에서 멈추므로 Dock이 항상 보입니다."),
        (_, 0) => t!("Развёрнутые окна занимают весь экран. Док сворачивается в небольшой выступ у нижнего края: наведите на него, и док поднимется.", "Windows you maximize take the whole screen. The dock folds into a small notch on the bottom edge: point at it and the dock stands up.", ja: "最大化したウィンドウは画面全体を使います。ドックは下端の小さな切り込みに折りたたまれ、ポイントすると元の大きさに戻ります。", zh: "最大化的窗口占满整个屏幕。程序坞会折叠成下边缘的一个小凹槽，指向它时程序坞会升起。", tw: "最大化的視窗會佔滿整個螢幕。Dock 會收合成下緣的一個小凹槽，指向它時 Dock 會升起。", ko: "최대화한 창이 화면 전체를 차지합니다. Dock이 아래쪽 가장자리의 작은 노치로 접히며, 포인터를 가져가면 Dock이 올라옵니다."),
        (_, 1) => t!("Развёрнутые окна занимают весь экран. Док скрывается, пока курсор не коснётся нижнего края экрана.", "Windows you maximize take the whole screen. The dock hides until the pointer reaches the bottom edge.", ja: "最大化したウィンドウは画面全体を使います。ポインターが下端に触れるまでドックは隠れます。", zh: "最大化的窗口占满整个屏幕。程序坞会隐藏，直到指针触及下边缘。", tw: "最大化的視窗會佔滿整個螢幕。Dock 會隱藏，直到指標碰到下緣。", ko: "최대화한 창이 화면 전체를 차지합니다. 포인터가 아래쪽 가장자리에 닿을 때까지 Dock이 숨겨집니다."),
        _ => t!("Развёрнутые окна занимают весь экран, а док остаётся поверх них.", "Windows you maximize take the whole screen, and the dock stays on top of them.", ja: "最大化したウィンドウは画面全体を使い、ドックはその上に表示されたままになります。", zh: "最大化的窗口占满整个屏幕，程序坞仍显示在它们上方。", tw: "最大化的視窗會佔滿整個螢幕，Dock 仍會顯示在它們上方。", ko: "최대화한 창이 화면 전체를 차지하고 Dock은 그 위에 계속 표시됩니다."),
    }
}

impl Glass {
    pub(crate) fn welcome(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let preview_h = 112.0;
        let body = Rect { min: vec2(16.0, 16.0), max: vec2(screen.max.x - 16.0, screen.max.y - 16.0 - preview_h) };
        let split = (body.min.x + (body.width() - 16.0) * 0.62).round();
        let left = Rect { min: body.min, max: vec2(split, body.max.y) };
        let right = Rect { min: vec2(split + 16.0, body.min.y), max: body.max };

        let logo = self.logo_id;
        let (mut appearance, mut accent, mut search, mut fill) = (self.appearance, self.accent, self.search, self.fill);
        let float = self.float;
        let was = size_of(self.cfg.dock);
        let mut size = was;
        Panel::new("welcome", left).padding(18.0).show(ctx, |ui| {
            ScrollArea::new().show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(id) = logo {
                        ui.image(id, vec2(46.0, 46.0), 0.0);
                        ui.space(4.0);
                    }
                    let w = ui.available_width();
                    ui.vertical(w, |ui| {
                        ui.spacing = 2.0;
                        ui.heading(t!("Добро пожаловать в Oxid", "Welcome to Oxid", ja: "Oxid へようこそ", zh: "欢迎使用 Oxid", tw: "歡迎使用 Oxid", ko: "Oxid에 오신 것을 환영합니다"));
                        ui.secondary(t!("Пять настроек задают вид дока. Изменения применяются сразу.", "Five choices set up your dock. It changes as you pick.", ja: "5 つの選択でドックを設定します。選ぶとすぐに反映されます。", zh: "五项设置即可配置程序坞，选择后立即生效。", tw: "五項設定即可設定 Dock，選擇後立即生效。", ko: "다섯 가지 선택으로 Dock을 설정합니다. 선택하면 바로 적용됩니다."));
                    });
                });
                ui.space(4.0);
                section(ui, t!("Внешний вид", "Look", ja: "外観", zh: "外观", tw: "外觀", ko: "모양"), |ui| {
                    ui.spacing = 4.0;
                    SettingsRow::new(t!("Тема", "Appearance", ja: "テーマ", zh: "主题", tw: "主題", ko: "테마")).icon(Icon::Moon, Color::PURPLE).show(ui, |ui| {
                        ui.add(Segmented::new(&mut appearance, &[t!("Светлая", "Light", ja: "ライト", zh: "浅色", tw: "淺色", ko: "라이트"), t!("Тёмная", "Dark", ja: "ダーク", zh: "深色", tw: "深色", ko: "다크"), t!("Авто", "Auto", ja: "自動", zh: "自动", tw: "自動", ko: "자동")]).width(280.0));
                    });
                    ui.caption(t!("Режим «Авто» следует светлой или тёмной теме Windows.", "Auto follows the light or dark mode of Windows.", ja: "「自動」は Windows のライト／ダーク モードに従います。", zh: "“自动”会跟随 Windows 的浅色或深色模式。", tw: "「自動」會跟隨 Windows 的淺色或深色模式。", ko: "'자동'은 Windows의 라이트 또는 다크 모드를 따릅니다."));
                    ui.separator();
                    SettingsRow::new(t!("Акцент", "Accent", ja: "アクセント", zh: "强调色", tw: "輔色", ko: "강조 색")).icon(Icon::Palette, Color::PINK).show(ui, |ui| swatches(ui, &mut accent));
                });
                section(ui, t!("Док", "Dock", ja: "ドック", zh: "程序坞", tw: "Dock", ko: "Dock"), |ui| {
                    ui.spacing = 4.0;
                    SettingsRow::new(t!("Размер", "Size", ja: "サイズ", zh: "大小", tw: "大小", ko: "크기")).icon(Icon::Grid, Color::BLUE).show(ui, |ui| {
                        ui.add(Segmented::new(&mut size, &[t!("Маленький", "Small", ja: "小", zh: "小", tw: "小", ko: "작게"), t!("Средний", "Medium", ja: "中", zh: "中", tw: "中", ko: "보통"), t!("Большой", "Large", ja: "大", zh: "大", tw: "大", ko: "크게")]).width(280.0));
                    });
                    ui.separator();
                    SettingsRow::new(t!("Поиск", "Search", ja: "検索", zh: "搜索", tw: "搜尋", ko: "검색")).icon(Icon::Search, Color::ORANGE).show(ui, |ui| {
                        ui.add(Segmented::new(&mut search, &[t!("Выкл", "Off", ja: "オフ", zh: "关", tw: "關", ko: "끔"), t!("Значок", "Icon", ja: "アイコン", zh: "图标", tw: "圖示", ko: "아이콘"), t!("Поле", "Pill", ja: "ボックス", zh: "搜索框", tw: "搜尋方塊", ko: "검색 상자")]).width(280.0));
                    });
                    ui.separator();
                    SettingsRow::new(t!("Развёрнутые окна", "Maximized windows", ja: "最大化したウィンドウ", zh: "最大化的窗口", tw: "最大化的視窗", ko: "최대화한 창")).icon(Icon::Window, Color::TEAL).show(ui, |ui| {
                        ui.add(Segmented::new(&mut fill, &[t!("Над доком", "Above the dock", ja: "ドックの上", zh: "在程序坞上方", tw: "在 Dock 上方", ko: "Dock 위"), t!("Весь экран", "Whole screen", ja: "全画面", zh: "全屏", tw: "全螢幕", ko: "전체 화면")]).width(280.0));
                    });
                    ui.caption(maximized(fill, float));
                });
            });
        });

        let mut go = None; // Some(true): done, the window closes; Some(false): on to the settings
        Panel::new("welcome-tips", right).padding(18.0).show(ctx, |ui| {
            ui.subheading(t!("Полезно знать", "Good to know", ja: "知っておくと便利なこと", zh: "实用提示", tw: "實用提示", ko: "알아두면 좋은 점"));
            ui.space(6.0);
            let w = ui.available_width();
            for (icon, color, text) in tips() {
                ui.horizontal(|ui| {
                    let r = ui.allocate(vec2(28.0, 28.0));
                    {
                        let mut p = ui.painter();
                        p.gradient(r, 8.0, color.lerp(Color::WHITE, 0.14), color, vec2(0.0, 1.0));
                        p.icon(r.center(), 17.0, icon, Color::WHITE);
                    }
                    ui.space(4.0);
                    ui.vertical(w - 44.0, |ui| {
                        ui.label(text);
                    });
                });
                ui.space(8.0);
            }
            let row = Rect { min: vec2(right.min.x + 18.0, right.max.y - 18.0 - 34.0), max: vec2(right.max.x - 18.0, right.max.y - 18.0) };
            let half = ((row.width() - 8.0) / 2.0).floor();
            ui.row_in_rect("go", row, |ui| {
                if ui.add(Button::new(t!("Все настройки", "More settings", ja: "その他の設定", zh: "更多设置", tw: "更多設定", ko: "설정 더 보기")).width(half)).clicked() {
                    go = Some(false);
                }
                if ui.add(Button::new(t!("Готово", "Done", ja: "完了", zh: "完成", tw: "完成", ko: "완료")).prominent().width(half)).clicked() {
                    go = Some(true);
                }
            });
        });

        (self.appearance, self.accent, self.search, self.fill) = (appearance, accent, search, fill);
        if size != was {
            self.icon = SIZES[size];
            self.cfg.dock = st::DOCK_HEIGHTS[SIZES[size]];
        }
        self.preview(ctx, Rect { min: vec2(screen.min.x, screen.max.y - preview_h), max: screen.max });

        match go {
            Some(true) => ctx.host_commands.push(HostCommand::Close),
            Some(false) => {
                self.welcome = false;
                ctx.request_relayout();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_sizes_are_sizes_the_settings_offer() {
        // each one a dock the settings also have, with an icon that fits it (7 px of the height stay free)
        for i in SIZES {
            let (icon, dock) = st::dock_sizes(st::DOCK_ICONS[i], st::DOCK_HEIGHTS[i], 0.0);
            assert_eq!((icon, dock), (st::DOCK_ICONS[i] as f32, st::DOCK_HEIGHTS[i] as f32));
        }
        // every size offered is found again
        assert_eq!(size_of(47), 2);
        assert_eq!(SIZES.map(|i| size_of(st::DOCK_HEIGHTS[i])), [0, 1, 2]);
        assert_eq!((size_of(34), size_of(44)), (0, 1)); // XS and L of the settings: the nearest of the three
    }

    #[test]
    fn a_first_install_is_greeted_once() {
        assert!(st::welcome_due_of(false, false)); // nothing shown, nothing chosen
        assert!(!st::welcome_due_of(true, false)); // shown
        assert!(!st::welcome_due_of(false, true)); // settings from before the page existed: an update, not a first install
    }

    #[test]
    fn maximized_windows_are_said_as_they_behave() {
        assert!(maximized(0, 0).contains("над доком"));
        assert!(maximized(1, 0).contains("выступ") && maximized(1, 1).contains("скрывается") && maximized(1, 2).contains("поверх них"));
    }
}
