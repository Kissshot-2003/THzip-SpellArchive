use std::path::PathBuf;

use eframe::egui;

use crate::app::ThzipApp;
use crate::i18n::TextKey;
use crate::theme::ResKey;

pub fn show(app: &mut ThzipApp, root: &mut egui::Ui) {
    let palette = app.themes.palette();
    let local_files = app.tr.t(TextKey::LocalFiles);
    let go_up = app.tr.t(TextKey::GoUp);
    let refresh = app.tr.t(TextKey::Refresh);
    let open_in_explorer = app.tr.t(TextKey::OpenInExplorer);
    let dir_label = app.dir.display().to_string();
    let filter_hint = app.tr.t(TextKey::FilterHint);
    let no_matches = app.tr.t(TextKey::NoMatches);
    let needle = app.dir_filter.trim().to_lowercase();
    let items = app
        .dir_items
        .iter()
        .filter(|item| crate::app::search_matches(&needle, &item.name))
        .map(|item| (item.name.clone(), item.is_dir))
        .collect::<Vec<_>>();
    let count_text = app
        .tr
        .tf(TextKey::ItemCount, &[("count", &items.len().to_string())]);

    let folder_icon = app.themes.texture(ResKey::IconFolder).map(|tex| tex.id());
    let file_icon = app.themes.texture(ResKey::IconFile).map(|tex| tex.id());
    // 固定 Id：进入编辑态的那一帧直接请求焦点，不必维护额外的“首次”标志。
    let edit_id = egui::Id::unique("file_browser_path_edit");

    egui::Panel::left("file_browser")
        .resizable(true)
        .default_size(244.0)
        .min_size(180.0)
        .frame(
            egui::Frame::default()
                .fill(palette.bg_window)
                .inner_margin(egui::Margin::symmetric(12, 12)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(local_files).size(16.0).strong());
                    ui.label(
                        egui::RichText::new(&count_text)
                            .size(11.0)
                            .color(palette.text_sub),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("↑").on_hover_text(go_up).clicked() {
                        app.up_dir();
                    }
                    if ui.button("⟳").on_hover_text(refresh).clicked() {
                        app.refresh_dir();
                    }
                    if ui.button("↗").on_hover_text(open_in_explorer).clicked() {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(&app.dir)
                            .spawn();
                    }
                });
            });
            ui.add_space(10.0);
            egui::Frame::default()
                .fill(palette.bg_panel)
                .stroke(egui::Stroke::new(1.0, palette.border.gamma_multiply(0.65)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(9, 7))
                .show(ui, |ui| {
                    if let Some(mut text) = app.dir_edit.take() {
                        let response = ui.add_sized(
                            [ui.available_width(), 18.0],
                            egui::TextEdit::singleline(&mut text)
                                .id(edit_id)
                                .desired_width(f32::INFINITY),
                        );
                        // 回车提交、Esc 放弃；无效路径留在编辑态，方便直接改。
                        let submitted = response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
                        if submitted {
                            let path = std::path::PathBuf::from(text.trim());
                            if path.is_dir() {
                                app.navigate(path);
                            } else {
                                app.status =
                                    app.tr.tf(TextKey::DirectoryNotFound, &[("path", &text)]);
                                app.dir_edit = Some(text);
                            }
                        } else if !cancelled {
                            app.dir_edit = Some(text);
                        }
                    } else {
                        let response = ui.add_sized(
                            [ui.available_width(), 18.0],
                            egui::Label::new(
                                egui::RichText::new(&dir_label)
                                    .size(11.0)
                                    .color(palette.text_sub),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        );
                        if response.on_hover_text(&dir_label).clicked() {
                            app.dir_edit = Some(dir_label.clone());
                            ui.memory_mut(|memory| memory.request_focus(edit_id));
                        }
                    }
                });
            ui.add_space(10.0);

            // 书签与历史：★ 收藏当前目录；书签左键跳转、右键删除；历史下拉。
            let add_bookmark = app.tr.t(TextKey::AddBookmark);
            let remove_bookmark = app.tr.t(TextKey::RemoveBookmark);
            let history_label = app.tr.t(TextKey::History);
            let starred = app.bookmarks.iter().any(|item| item == &dir_label);
            let mut bookmark_pick: Option<PathBuf> = None;
            let mut remove_index: Option<usize> = None;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .small_button(if starred { "★" } else { "☆" })
                    .on_hover_text(add_bookmark)
                    .clicked()
                {
                    app.toggle_bookmark_current();
                }
                for (index, bookmark) in app.bookmarks.iter().enumerate() {
                    let name = std::path::Path::new(bookmark)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| bookmark.clone());
                    let response = ui.small_button(name).on_hover_text(bookmark.clone());
                    if response.clicked() {
                        bookmark_pick = Some(PathBuf::from(bookmark));
                    }
                    response.context_menu(|ui| {
                        if ui.button(&remove_bookmark).clicked() {
                            remove_index = Some(index);
                            ui.close();
                        }
                    });
                }
                if !app.history.is_empty() {
                    ui.menu_button(&history_label, |ui| {
                        ui.set_min_width(320.0);
                        for item in &app.history {
                            if ui.button(item).clicked() {
                                bookmark_pick = Some(PathBuf::from(item));
                                ui.close();
                            }
                        }
                    });
                }
            });
            if let Some(index) = remove_index {
                app.remove_bookmark(index);
            }
            if let Some(path) = bookmark_pick {
                if path.is_dir() {
                    app.navigate(path);
                } else {
                    let text = path.display().to_string();
                    app.status = app.tr.tf(TextKey::DirectoryNotFound, &[("path", &text)]);
                }
            }

            // 目录名过滤：与归档表共用同一套子串 / 通配 / 正则语法。
            ui.horizontal(|ui| {
                if !app.dir_filter.is_empty() && ui.small_button("×").clicked() {
                    app.dir_filter.clear();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut app.dir_filter)
                        .hint_text(filter_hint)
                        .desired_width(f32::INFINITY),
                );
            });
            ui.add_space(6.0);

            let mut navigate_to = None;
            let mut open_to = None;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (name, is_dir) in &items {
                        let color = if *is_dir {
                            palette.text_normal
                        } else {
                            palette.text_sub
                        };
                        let row = ui.horizontal(|ui| {
                            let icon = if *is_dir { folder_icon } else { file_icon };
                            if let Some(id) = icon {
                                ui.add(
                                    egui::Image::new(egui::load::SizedTexture::new(
                                        id,
                                        egui::vec2(15.0, 15.0),
                                    ))
                                    .fit_to_exact_size(egui::vec2(15.0, 15.0)),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(if *is_dir { "▰" } else { "·" }).color(
                                        if *is_dir {
                                            palette.warning
                                        } else {
                                            palette.accent
                                        },
                                    ),
                                );
                            }
                            ui.add(
                                egui::Label::new(egui::RichText::new(name).size(13.0).color(color))
                                    .truncate(),
                            )
                        });
                        let response = row.inner.on_hover_text(name);
                        if response.double_clicked() && !*is_dir {
                            open_to = Some(app.dir.join(name));
                        } else if response.clicked() {
                            if *is_dir {
                                navigate_to = Some(app.dir.join(name));
                            } else {
                                let path = app.dir.join(name);
                                app.status = match thzip_core::backend::sniff_file(&path) {
                                    Ok(kind) if kind != thzip_core::types::ArchiveKind::Unknown => {
                                        app.tr.tf(
                                            TextKey::BrowserDoubleClick,
                                            &[("name", name), ("kind", kind.label())],
                                        )
                                    }
                                    _ => app.tr.tf(TextKey::BrowserSelected, &[("name", name)]),
                                };
                            }
                        }
                        ui.add_space(3.0);
                    }
                    if items.is_empty() && !app.dir_filter.is_empty() {
                        ui.label(
                            egui::RichText::new(no_matches)
                                .size(12.0)
                                .color(palette.text_sub),
                        );
                    }
                });
            if let Some(path) = navigate_to {
                app.navigate(path);
            }
            if let Some(path) = open_to {
                app.open_path(path, None);
            }
        });
}
