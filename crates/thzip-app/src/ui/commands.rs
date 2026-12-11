use eframe::egui;

use crate::app::ThzipApp;
use crate::i18n::{Locale, TextKey, builtin};

/// 命令面板里可执行的命令。顺序即默认展示顺序。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Open,
    Extract,
    Test,
    Pack,
    Settings,
    RefreshDir,
    DirUp,
    Properties,
    ToggleTheme,
    ToggleLanguage,
}

impl Command {
    const ALL: [Command; 10] = [
        Command::Open,
        Command::Extract,
        Command::Test,
        Command::Pack,
        Command::Settings,
        Command::RefreshDir,
        Command::DirUp,
        Command::Properties,
        Command::ToggleTheme,
        Command::ToggleLanguage,
    ];

    /// 命令面板里显示的快捷键提示；没有全局快捷键的命令返回 None。
    fn shortcut(self) -> Option<&'static str> {
        match self {
            Command::Open => Some("Ctrl+O"),
            Command::Extract => Some("Ctrl+E"),
            Command::Test => Some("Ctrl+T"),
            Command::Pack => Some("Ctrl+P"),
            Command::RefreshDir => Some("F5"),
            // Settings / DirUp / Properties / ToggleTheme / ToggleLanguage
            // 没有全局快捷键：设置与属性从菜单进，DirUp 是表格内 ↑ 键的事。
            _ => None,
        }
    }

    fn key(self) -> TextKey {
        match self {
            Command::Open => TextKey::Open,
            Command::Extract => TextKey::Extract,
            Command::Test => TextKey::TestArchive,
            Command::Pack => TextKey::Pack,
            Command::Settings => TextKey::Settings,
            Command::RefreshDir => TextKey::Refresh,
            Command::DirUp => TextKey::GoUp,
            Command::Properties => TextKey::Properties,
            Command::ToggleTheme => TextKey::CmdToggleTheme,
            Command::ToggleLanguage => TextKey::CmdToggleLanguage,
        }
    }

    /// 需要已打开归档的命令在无归档时禁用，避免回车后只得到一条错误状态。
    fn enabled(self, app: &ThzipApp) -> bool {
        match self {
            Command::Extract | Command::Test | Command::Properties | Command::DirUp => {
                app.reader.is_some()
            }
            _ => true,
        }
    }

    fn run(self, app: &mut ThzipApp, ctx: &egui::Context) {
        match self {
            Command::Open => app.open_archive_dialog(),
            Command::Extract => app.begin_extract_dialog(),
            Command::Test => app.start_test(),
            Command::Pack => app.open_pack_dialog(),
            Command::Settings => app.show_settings = true,
            Command::RefreshDir => app.refresh_dir(),
            Command::DirUp => app.archive_dir_up(),
            Command::Properties => app.show_properties = true,
            Command::ToggleTheme => app.cycle_theme(ctx),
            // 语言切换要重建托盘与右键菜单，沿用统一入口。
            Command::ToggleLanguage => {
                app.locale = app.locale.toggled();
                app.sync_locale();
            }
        }
    }
}

pub fn show(app: &mut ThzipApp, ctx: &egui::Context) {
    if !app.commands.open {
        return;
    }

    let palette = app.themes.palette();
    // 中文界面下也允许用英文关键词过滤，键盘用户不必切输入法。
    let entries: Vec<(Command, String, String, bool)> = Command::ALL
        .iter()
        .map(|&command| {
            (
                command,
                app.tr.t(command.key()),
                builtin(Locale::EnUs, command.key()).to_owned(),
                command.enabled(app),
            )
        })
        .collect();

    let mut filter = std::mem::take(&mut app.commands.filter);
    let mut highlight = app.commands.highlight;
    let mut run = None;
    let mut close = false;
    let title = app.tr.t(TextKey::CommandPalette);
    let hint = app.tr.t(TextKey::CommandPaletteHint);
    let empty = app.tr.t(TextKey::CommandNoMatch);

    let mut open = true;
    egui::Window::new(title)
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .title_bar(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 96.0))
        .default_width(420.0)
        .show(ctx, |ui| {
            egui::Frame::default()
                .fill(palette.bg_panel)
                .stroke(egui::Stroke::new(1.0, palette.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut filter)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                    // 打开即聚焦；每帧请求不会打断输入，因为焦点本来就在这个框里。
                    response.request_focus();
                    // 过滤词一变，高亮回到第一项。
                    if response.changed() {
                        highlight = 0;
                    }

                    let needle = filter.trim().to_lowercase();
                    let matches: Vec<(Command, String)> = entries
                        .iter()
                        .filter(|(_, zh, en, enabled)| {
                            *enabled
                                && (zh.to_lowercase().contains(&needle)
                                    || en.to_lowercase().contains(&needle))
                        })
                        .map(|(command, zh, _, _)| (*command, zh.clone()))
                        .collect();
                    // 过滤把列表收短后高亮可能越界；回到最后一项。
                    if highlight >= matches.len() {
                        highlight = matches.len().saturating_sub(1);
                    }

                    ui.add_space(6.0);
                    ui.separator();
                    if matches.is_empty() {
                        ui.label(egui::RichText::new(empty).color(palette.text_sub));
                    }
                    // 指针本帧是否移动：用于区分「真的悬停过去」与「只是停在那里」。
                    let pointer_moved = ui.input(|input| input.pointer.delta().length_sq() > 0.0);
                    for (position, (command, label)) in matches.iter().enumerate() {
                        let mut row_hover = false;
                        let mut clicked = false;
                        ui.horizontal(|ui| {
                            // 右侧留 96px 给快捷键提示。
                            let width = (ui.available_width() - 96.0).max(100.0);
                            let mut button = egui::Button::new(label.clone()).frame(false);
                            if position == highlight {
                                button = button.fill(palette.accent_soft).frame(true);
                            }
                            let response = ui.add_sized([width, 26.0], button);
                            clicked = response.clicked();
                            row_hover = response.hovered();
                            if let Some(shortcut) = command.shortcut() {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(shortcut)
                                                .size(11.0)
                                                .color(palette.text_sub),
                                        );
                                    },
                                );
                            }
                        });
                        // 鼠标悬停同步键盘高亮：回车执行的永远是看得见的那条。
                        // 只在指针本帧真的移动时同步——否则鼠标恰好停在某行上时，
                        // 每帧的 hovered() 会把方向键的高亮按回去，键盘导航像失效。
                        if row_hover && pointer_moved {
                            highlight = position;
                        }
                        if clicked {
                            run = Some(*command);
                        }
                    }

                    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                    // ↑↓ 移动高亮；回车执行高亮项，与鼠标点击等价。
                    if !matches.is_empty() {
                        if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) {
                            highlight = (highlight + 1).min(matches.len() - 1);
                        }
                        if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) {
                            highlight = highlight.saturating_sub(1);
                        }
                    }
                    if ui.input(|input| input.key_pressed(egui::Key::Enter))
                        && let Some((command, _)) = matches.get(highlight)
                    {
                        run = Some(*command);
                    }
                });
        });

    app.commands.filter = filter;
    app.commands.highlight = highlight;
    if let Some(command) = run {
        app.commands.open = false;
        command.run(app, ctx);
        return;
    }
    if close || !open {
        app.commands.open = false;
    }
}
