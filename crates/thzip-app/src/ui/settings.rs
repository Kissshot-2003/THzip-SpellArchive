use eframe::egui;

use crate::app::ThzipApp;
use crate::i18n::{Locale, TextKey, limit_field_label, limit_profile_label};
use crate::limit_fields::{LimitField, PROFILES, normalize};
use crate::theme::ResKey;

pub fn show(app: &mut ThzipApp, root: &mut egui::Ui) {
    if !app.show_settings {
        return;
    }

    let ctx = root.ctx().clone();
    let prev_standard = app.tr.prefer_standard;
    let prev_close_to_tray = app.close_to_tray;
    let mut reduce_motion = app.reduce_motion;
    let mut high_contrast = app.high_contrast;
    let mut remember_password = app.remember_password;
    // 注册表读数走 500ms 缓存；勾选/取消后由 invalidate_shell_state 刷新。
    let (shell_installed, classic_menu_on) = app.shell_menu_state();
    let mut shell_want = shell_installed;
    let mut classic_menu_want = classic_menu_on;
    let mut import_theme = false;
    let mut export_theme = false;
    let mut open = true;
    let title = app.tr.t(TextKey::Settings);
    let theme_label = app.tr.t(TextKey::Theme);
    let language_label = app.tr.t(TextKey::Language);
    let standard_terms = app.tr.t(TextKey::StandardTerms);
    let close_to_tray_label = app.tr.t(TextKey::CloseToTray);
    let shell_menu_label = app.tr.t(TextKey::ShellMenu);
    let classic_menu_label = app.tr.t(TextKey::ShellClassicMenu);
    let classic_menu_note = app.tr.t(TextKey::ShellClassicMenuNote);
    let reduce_motion_label = app.tr.t(TextKey::ReduceMotion);
    let high_contrast_label = app.tr.t(TextKey::HighContrast);
    let restore_session_label = app.tr.t(TextKey::RestoreSession);
    let prev_restore_session = app.restore_session;
    let appearance_label = app.tr.t(TextKey::Appearance);
    let follow_system = app.tr.t(TextKey::FollowSystem);
    let theme_dark = app.tr.t(TextKey::ThemeDark);
    let theme_light = app.tr.t(TextKey::ThemeLight);
    let prev_light_mode = app.light_mode;
    let remember_label = app.tr.t(TextKey::RememberPassword);
    let remember_note = app.tr.t(TextKey::RememberPasswordNote);
    let limits_title = app.tr.t(TextKey::LimitsTitle);
    let limits_preset = app.tr.t(TextKey::LimitsPreset);
    let locale = app.locale;
    let import_theme_label = app.tr.t(TextKey::ImportTheme);
    let export_theme_label = app.tr.t(TextKey::ExportTheme);
    let feature_summary = app.tr.t(TextKey::FeatureSummary);
    let names = app.themes.names();
    let mut selected = app.themes.current_index();
    let theme = app.themes.current();
    let avatar = theme
        .texture(ResKey::AvatarMain)
        .map(|texture| texture.id());
    let palette = app.themes.palette();
    let theme_name = theme.name.clone();
    let theme_author = theme.author.clone();
    let theme_homepage = theme.homepage.clone();
    let theme_version = theme.version.clone();
    let theme_license = theme.license.clone();
    let theme_description = theme.description.clone();
    let theme_resources = theme.resources.len();
    let theme_sampling_pixel = theme.sampling_pixel;
    let theme_scale = theme.scale;
    let sampling = if theme_sampling_pixel {
        app.tr.t(TextKey::SamplingNearest)
    } else {
        app.tr.t(TextKey::SamplingLinear)
    };
    let theme_stats = app.tr.tf(
        TextKey::ThemeStats,
        &[
            ("resources", &theme_resources.to_string()),
            ("sampling", &sampling),
            ("scale", &theme_scale.to_string()),
        ],
    );
    let limits_info = app.tr.tf(
        TextKey::LimitsInfo,
        &[
            (
                "total",
                &(app.limits.max_total_bytes / (1024 * 1024 * 1024)).to_string(),
            ),
            (
                "entry",
                &(app.limits.max_entry_bytes / (1024 * 1024 * 1024)).to_string(),
            ),
            ("entries", &app.limits.max_entries.to_string()),
        ],
    );
    let config_label = crate::prefs::config_path().map(|path| {
        app.tr.tf(
            TextKey::ConfigPath,
            &[("path", &path.display().to_string())],
        )
    });
    let log_label = crate::prefs::log_path().map(|path| {
        app.tr
            .tf(TextKey::LogPath, &[("path", &path.display().to_string())])
    });

    egui::Window::new(title)
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size([520.0, 660.0])
        .scroll([false, true])
        .show(&ctx, |ui| {
            egui::Frame::default()
                .fill(palette.bg_panel)
                .stroke(egui::Stroke::new(1.0, palette.border.gamma_multiply(0.65)))
                .corner_radius(egui::CornerRadius::same(9))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(id) = avatar {
                            egui::Frame::default()
                                .fill(palette.accent_soft)
                                .corner_radius(egui::CornerRadius::same(9))
                                .inner_margin(egui::Margin::same(6))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Image::new(egui::load::SizedTexture::new(
                                            id,
                                            egui::vec2(56.0, 56.0),
                                        ))
                                        .fit_to_exact_size(egui::vec2(56.0, 56.0)),
                                    );
                                });
                        }
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(theme_name.clone()).size(18.0).strong());
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · v{} · {}",
                                    theme_author, theme_version, theme_license
                                ))
                                .size(12.0)
                                .color(palette.text_sub),
                            );
                            ui.label(
                                egui::RichText::new(theme_description.clone())
                                    .size(12.0)
                                    .color(palette.text_sub),
                            );
                            if !theme_homepage.is_empty() {
                                ui.add(egui::Hyperlink::from_label_and_url(
                                    egui::RichText::new(theme_homepage.clone())
                                        .size(11.0)
                                        .color(palette.accent),
                                    theme_homepage.clone(),
                                ));
                            }
                        });
                    });
                });

            ui.add_space(16.0);
            ui.label(
                egui::RichText::new(theme_label)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            ui.add_space(6.0);
            egui::ComboBox::from_id_salt("settings_theme")
                .selected_text(names[selected].clone())
                .show_ui(ui, |ui| {
                    for (index, name) in names.iter().enumerate() {
                        ui.selectable_value(&mut selected, index, name);
                    }
                });

            ui.add_space(14.0);
            ui.label(
                egui::RichText::new(language_label)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.locale, Locale::ZhCn, Locale::ZhCn.label());
                ui.selectable_value(&mut app.locale, Locale::EnUs, Locale::EnUs.label());
                ui.selectable_value(&mut app.locale, Locale::JaJp, Locale::JaJp.label());
                ui.checkbox(&mut app.tr.prefer_standard, standard_terms);
            });

            ui.add_space(14.0);
            ui.label(
                egui::RichText::new(appearance_label)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let current = match app.light_mode {
                    None => follow_system.clone(),
                    Some(false) => theme_dark.clone(),
                    Some(true) => theme_light.clone(),
                };
                egui::ComboBox::from_id_salt("appearance_mode")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.light_mode, None, follow_system);
                        ui.selectable_value(&mut app.light_mode, Some(false), theme_dark);
                        ui.selectable_value(&mut app.light_mode, Some(true), theme_light);
                    });
            });

            ui.add_space(14.0);
            ui.checkbox(&mut app.close_to_tray, close_to_tray_label);
            if cfg!(windows) {
                ui.add_space(4.0);
                ui.checkbox(&mut shell_want, shell_menu_label);
                ui.add_space(4.0);
                // Win11 把注册表动词全塞进「显示更多选项」，用户常常以为菜单没装上。
                // 这个开关用 CLSID 掩码把资源管理器退回 Win10 风格菜单。
                ui.checkbox(&mut classic_menu_want, classic_menu_label);
                ui.label(
                    egui::RichText::new(&classic_menu_note)
                        .size(11.0)
                        .color(palette.text_sub),
                );
            }
            ui.add_space(8.0);
            ui.checkbox(&mut reduce_motion, reduce_motion_label);
            ui.checkbox(&mut high_contrast, high_contrast_label);
            ui.checkbox(&mut app.restore_session, restore_session_label);
            ui.checkbox(&mut remember_password, remember_label);
            if remember_password {
                ui.label(
                    egui::RichText::new(&remember_note)
                        .size(11.0)
                        .color(palette.text_sub),
                );
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(&limits_title)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&limits_preset)
                        .size(12.0)
                        .color(palette.text_sub),
                );
                for profile in PROFILES {
                    if ui.button(limit_profile_label(locale, profile)).clicked() {
                        app.limits = profile.preset();
                        app.touch_settings();
                    }
                }
            });
            egui::Grid::new("limits_grid")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    for field in LimitField::ALL {
                        ui.label(limit_field_label(locale, field));
                        limit_editor(app, ui, field);
                        ui.end_row();
                    }
                });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if crate::ui::primary_button(ui, &palette, import_theme_label).clicked() {
                    import_theme = true;
                }
                if crate::ui::primary_button(ui, &palette, export_theme_label).clicked() {
                    export_theme = true;
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);
            egui::CollapsingHeader::new(egui::RichText::new(theme_stats).size(12.0))
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(limits_info)
                            .size(12.0)
                            .color(palette.text_sub),
                    );
                    ui.label(
                        egui::RichText::new(feature_summary)
                            .size(12.0)
                            .color(palette.text_sub),
                    );
                    if let Some(label) = config_label {
                        ui.label(
                            egui::RichText::new(label)
                                .size(11.0)
                                .color(palette.text_sub),
                        );
                    }
                    if let Some(label) = log_label {
                        ui.label(
                            egui::RichText::new(label)
                                .size(11.0)
                                .color(palette.text_sub),
                        );
                    }
                });
        });

    if selected != app.themes.current_index() {
        app.set_theme(selected, &ctx);
    }
    app.set_reduce_motion(reduce_motion, &ctx);
    app.set_high_contrast(high_contrast, &ctx);
    if app.light_mode != prev_light_mode {
        let mode = app.light_mode;
        app.set_light_mode(mode, &ctx);
    }
    if remember_password != app.remember_password {
        app.remember_password = remember_password;
        // 关掉时立刻删掉密文，避免"开关已关但文件还在"造成误解。
        if !remember_password {
            crate::secret_store::clear();
        }
        app.touch_settings();
    }
    app.sync_locale();
    if app.tr.prefer_standard != prev_standard || app.close_to_tray != prev_close_to_tray {
        app.touch_settings();
    }
    if app.restore_session != prev_restore_session {
        app.touch_settings();
    }

    if import_theme {
        app.import_theme_dialog();
    }
    if export_theme {
        app.export_theme_dialog();
    }

    if shell_want != shell_installed {
        let result = if shell_want {
            match std::env::current_exe() {
                Ok(exe) => crate::shell_menu::install(&exe, app.locale),
                Err(err) => {
                    let text = app
                        .tr
                        .tf(TextKey::ExePathFailed, &[("error", &err.to_string())]);
                    Err(std::io::Error::other(text))
                }
            }
        } else {
            crate::shell_menu::uninstall()
        };
        let status = match result {
            Ok(()) if shell_want => app.tr.t(TextKey::ShellMenuAdded),
            Ok(()) => app.tr.t(TextKey::ShellMenuRemoved),
            Err(err) => app
                .tr
                .tf(TextKey::ShellMenuFailed, &[("error", &err.to_string())]),
        };
        app.status = status;
        // 注册表变了，通知资源管理器重读，否则菜单要等下次开 explorer.exe 才更新。
        crate::shell_menu::notify_shell_change();
        // 缓存立即失效，下一帧复选框反映新状态而不是旧读数。
        app.invalidate_shell_state();
    }

    if classic_menu_want != classic_menu_on {
        let result = crate::shell_menu::set_classic_menu(classic_menu_want);
        app.status = match result {
            Ok(true) if classic_menu_want => app.tr.t(TextKey::ShellClassicMenuOn),
            Ok(_) => app.tr.t(TextKey::ShellClassicMenuOff),
            Err(err) => app
                .tr
                .tf(TextKey::ShellMenuFailed, &[("error", &err.to_string())]),
        };
        app.invalidate_shell_state();
    }

    app.show_settings = open;
}

/// 字节类字段按 MiB 编辑：直接填字节数既难读也容易越界。
/// 非法值（超出 u32/usize 可表示范围）由 `Limits::set` 拒绝，界面不写回。
fn limit_editor(app: &mut ThzipApp, ui: &mut egui::Ui, field: LimitField) {
    const MIB: u64 = 1024 * 1024;
    let raw = app.limits.get(field);
    let bytes = field.is_bytes();
    let mut shown = if bytes { raw / MIB } else { raw };
    let (max, speed) = if bytes {
        (1_048_576u64, 16.0)
    } else {
        (u64::from(u32::MAX), 1.0)
    };

    let mut drag = egui::DragValue::new(&mut shown).speed(speed).range(0..=max);
    if bytes {
        drag = drag.suffix(" MiB");
    }
    if !ui.add(drag).changed() {
        return;
    }

    let value = if bytes {
        shown.saturating_mul(MIB)
    } else {
        shown
    };
    let mut limits = app.limits;
    if limits.set(field, value) {
        // normalize 保证单条目不超过总量、路径长度有下限，避免保存出互相矛盾的组合。
        normalize(&mut limits);
        app.limits = limits;
        app.touch_settings();
    } else {
        app.status = app.tr.t(TextKey::LimitsInvalid);
    }
}
