use std::path::PathBuf;

use eframe::egui;
use thzip_core::backend::name_codec::NameOverride;
use thzip_core::plan::{OverwritePolicy, PlanWarning};
use thzip_core::secret::SecretString;
use thzip_core::types::ArchiveKind;

use crate::app::{PackState, RelocateMode, ThzipApp, ZipPackMethod};
use crate::i18n::TextKey;
use crate::ui::format_bytes;

pub fn show(app: &mut ThzipApp, ctx: &egui::Context) {
    password_prompt(app, ctx);
    precheck(app, ctx);
    pack_dialog(app, ctx);
    relocate_dialog(app, ctx);
    properties(app, ctx);
    preview_window(app, ctx);
}

/// 归档属性：格式、条目、大小、加密、固实、注释。
///
/// 全部来自已经打开的内存快照，不再读盘；打开大包时也不会卡。
fn properties(app: &mut ThzipApp, ctx: &egui::Context) {
    if !app.show_properties {
        return;
    }
    let palette = app.themes.palette();
    let title = app.tr.t(TextKey::Properties);
    let path_label = app.tr.t(TextKey::PropPath);
    let format_label = app.tr.t(TextKey::PropFormat);
    let entries_label = app.tr.t(TextKey::ArchiveEntries);
    let total_label = app.tr.t(TextKey::TotalSize);
    let packed_label = app.tr.t(TextKey::PropPackedSize);
    let ratio_label = app.tr.t(TextKey::PropRatio);
    let encrypted_label = app.tr.t(TextKey::PropEncrypted);
    let solid_label = app.tr.t(TextKey::PropSolid);
    let comment_label = app.tr.t(TextKey::Comment);
    let yes = app.tr.t(TextKey::PropYes);
    let no = app.tr.t(TextKey::PropNo);
    let copy = app.tr.t(TextKey::CopyInfo);
    let reveal = app.tr.t(TextKey::OpenInExplorer);
    let archive_path = app.archive_path.clone();

    let path = app
        .archive_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "—".to_owned());
    let format = app
        .archive_kind
        .map(|kind| kind.label().to_owned())
        .unwrap_or_else(|| "—".to_owned());
    let entries = app.entries.len().to_string();
    let total: u64 = app.entries.iter().map(|entry| entry.size).sum();
    let packed: Option<u64> = app.entries.iter().map(|entry| entry.packed).sum();
    let ratio = packed
        .filter(|packed| *packed > 0)
        .map(|packed| format!("{:.1}x", total as f64 / packed as f64))
        .unwrap_or_else(|| "—".to_owned());
    let encrypted = if app.entries.iter().any(|entry| entry.encrypted) {
        yes.clone()
    } else {
        no.clone()
    };
    // 固实标记只在 reader 里，锁一下取完即放。
    let solid = app
        .reader
        .as_ref()
        .and_then(|reader| reader.lock().ok())
        .map(|reader| reader.is_solid())
        .unwrap_or(false);
    let solid = if solid { yes.clone() } else { no.clone() };
    let comment = app.comment.clone();

    let total_text = format_bytes(total);
    let packed_text = packed.map(format_bytes).unwrap_or_else(|| "—".to_owned());

    let mut rows: Vec<(&str, String)> = vec![
        (&path_label, path),
        (&format_label, format),
        (&entries_label, entries),
        (&total_label, total_text),
        (&packed_label, packed_text),
        (&ratio_label, ratio),
        (&encrypted_label, encrypted),
        (&solid_label, solid),
    ];
    if let Some(comment) = &comment {
        rows.push((&comment_label, comment.clone()));
    }
    let info = rows
        .iter()
        .map(|(label, value)| format!("{label}: {value}"))
        .collect::<Vec<_>>()
        .join("\r\n");

    let mut open = true;
    egui::Window::new(title)
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("archive_properties_grid")
                .num_columns(2)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for (label, value) in &rows {
                        ui.label(egui::RichText::new(*label).color(palette.text_sub));
                        ui.add(egui::Label::new(value).wrap());
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(copy).clicked() {
                    ui.ctx().copy_text(info.clone());
                }
                ui.add_enabled_ui(archive_path.is_some(), |ui| {
                    if ui.button(reveal).clicked()
                        && let Some(path) = &archive_path
                    {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg("/select,")
                            .arg(path)
                            .spawn();
                    }
                });
            });
        });
    if !open {
        app.show_properties = false;
    }
}

/// 预览内容的静态标签（弹窗与停靠窗格共用）。
pub struct PreviewLabels {
    loading: String,
    binary: String,
    hex: String,
    truncated: String,
}

pub fn preview_labels(app: &ThzipApp) -> PreviewLabels {
    PreviewLabels {
        loading: app.tr.t(TextKey::PreviewLoading),
        binary: app.tr.t(TextKey::PreviewBinary),
        hex: app.tr.t(TextKey::HexPreview),
        truncated: app.tr.t(TextKey::PreviewTruncated),
    }
}

/// 渲染预览内容：图片 > 文本 > 十六进制转储。
pub fn preview_body(
    ui: &mut egui::Ui,
    preview: &mut crate::app::PreviewView,
    palette: &crate::theme::Palette,
    labels: &PreviewLabels,
) {
    if preview.loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(labels.loading.clone());
        });
        return;
    }
    if let Some(reason) = &preview.failed {
        ui.label(egui::RichText::new(reason.to_string()).color(palette.error));
    }
    if preview.texture.is_none()
        && let Some((size, rgba)) = &preview.image
    {
        let image = egui::ColorImage::from_rgba_unmultiplied(*size, rgba);
        preview.texture = Some(ui.ctx().load_texture(
            "preview-image",
            image,
            egui::TextureOptions::LINEAR,
        ));
    }
    if let Some(texture) = &preview.texture {
        let texture_size = texture.size_vec2();
        let available = ui.available_size();
        let scale = (available.x / texture_size.x)
            .min(available.y / texture_size.y)
            .min(1.0);
        ui.image((texture.id(), texture_size * scale));
    } else if let Some(text) = &preview.text {
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).monospace()).selectable(true));
            });
    } else {
        // 二进制条目：给十六进制转储，比一句「无法预览」有用。
        ui.horizontal(|ui| {
            ui.label(labels.binary.clone());
            ui.label(format_bytes(preview.data.len() as u64));
            ui.label(egui::RichText::new(labels.hex.clone()).strong());
        });
        // 512 KiB 全量转储会把 UI 拖死；16 KiB 足够看清文件头。
        const HEX_LIMIT: usize = 16 * 1024;
        let data = &preview.data[..preview.data.len().min(HEX_LIMIT)];
        // 每帧重新格式化 16 KiB 纯属浪费：按条目 id + 长度缓存，换条目才失效。
        let cache_id = ui.scope_id().with(("hex_dump", preview.id, data.len()));
        let dump = ui.data_mut(|cache| {
            cache
                .get_temp_mut_or_insert_with(cache_id, || std::sync::Arc::new(hex_dump(data)))
                .clone()
        });
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(dump.as_str()).monospace())
                        .selectable(true),
                );
            });
    }
    if preview.truncated {
        ui.label(egui::RichText::new(labels.truncated.clone()).color(palette.warning));
    }
}

fn preview_window(app: &mut ThzipApp, ctx: &egui::Context) {
    // 停靠窗格打开时弹窗不再重复显示同一内容。
    if app.preview.is_none() || app.preview_pane {
        return;
    }
    let palette = app.themes.palette();
    let title_prefix = app.tr.t(TextKey::Preview);
    let labels = preview_labels(app);
    let prev_label = app.tr.t(TextKey::PreviousEntry);
    let next_label = app.tr.t(TextKey::NextEntry);
    let name = app
        .preview
        .as_ref()
        .map(|preview| preview.name.clone())
        .unwrap_or_default();
    // 导航只在当前可见行里走：筛选后不会跳到看不见的条目。
    let rows = app.filtered_entries();
    let current = app.preview.as_ref().and_then(|preview| {
        rows.iter().position(|&index| {
            app.entries
                .get(index)
                .is_some_and(|entry| entry.id == preview.id)
        })
    });
    let prev_index = current
        .and_then(|pos| pos.checked_sub(1))
        .map(|pos| rows[pos]);
    let next_index = current.and_then(|pos| rows.get(pos + 1).copied());
    let meta = current
        .and_then(|pos| app.entries.get(rows[pos]))
        .map(|entry| {
            format!(
                "{} · {} · {}",
                format_bytes(entry.size),
                entry.method.label(),
                crate::ui::format_time(entry.mtime)
            )
        });
    let mut navigate = None;

    let mut open = true;
    egui::Window::new(format!("{title_prefix} - {name}"))
        .open(&mut open)
        .resizable(true)
        .default_size([640.0, 480.0])
        .show(ctx, |ui| {
            let Some(preview) = app.preview.as_mut() else {
                return;
            };
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(prev_index.is_some(), egui::Button::new(&prev_label))
                    .clicked()
                {
                    navigate = prev_index;
                }
                if ui
                    .add_enabled(next_index.is_some(), egui::Button::new(&next_label))
                    .clicked()
                {
                    navigate = next_index;
                }
                if let Some(meta) = &meta {
                    ui.label(egui::RichText::new(meta).size(11.0).color(palette.text_sub));
                }
            });
            ui.separator();
            preview_body(ui, preview, &palette, &labels);
        });
    if let Some(index) = navigate {
        app.preview_entry(index);
    }
    if !open {
        app.preview = None;
    }
}

fn pack_dialog(app: &mut ThzipApp, ctx: &egui::Context) {
    if !app.show_pack {
        return;
    }

    let palette = app.themes.palette();
    let title = app.tr.t(TextKey::PackTitle);
    let add_files = app.tr.t(TextKey::AddFiles);
    let add_folder = app.tr.t(TextKey::AddFolder);
    let pack_empty = app.tr.t(TextKey::PackEmpty);
    let output_label = app.tr.t(TextKey::Output);
    let browse_label = app.tr.t(TextKey::Browse);
    let store_only = app.tr.t(TextKey::StoreOnly);
    let zip_method_label = app.tr.t(TextKey::ZipMethod);
    let sevenz_options_label = app.tr.t(TextKey::SevenZOptionsLabel);
    let sevenz_level_label = app.tr.t(TextKey::SevenZLevel);
    let sevenz_dict_label = app.tr.t(TextKey::SevenZDict);
    let sevenz_auto = app.tr.t(TextKey::SevenZAuto);
    let append_mode = app.tr.t(TextKey::AppendMode);
    let aes_encrypt = app.tr.t(TextKey::AesEncrypt);
    let password_hint = app.tr.t(TextKey::Password);
    let comment_label = app.tr.t(TextKey::Comment);
    let comment_hint = app.tr.t(TextKey::CommentHint);
    let template_label = app.tr.t(TextKey::Template);
    let template_none = app.tr.t(TextKey::TemplateNone);
    let template_name_hint = app.tr.t(TextKey::TemplateName);
    let save_template = app.tr.t(TextKey::SaveTemplate);
    let delete_template = app.tr.t(TextKey::DeleteTemplate);
    let volume_label = app.tr.t(TextKey::VolumeSize);
    let volume_none = app.tr.t(TextKey::VolumeNone);
    let formats_hint = app.tr.t(TextKey::PackFormatsHint);
    let append_hint = app.tr.t(TextKey::PackAppendHint);
    let overwrite_hint = app.tr.t(TextKey::PackOverwriteHint);
    let append_missing = app.tr.t(TextKey::PackAppendMissing);
    let start_append = app.tr.t(TextKey::StartAppend);
    let overwrite_and_pack = app.tr.t(TextKey::OverwriteAndPack);
    let start_pack = app.tr.t(TextKey::StartPack);
    let copy_cli = app.tr.t(TextKey::CopyCliCommand);
    let cli_copied = app.tr.t(TextKey::CliCommandCopied);
    let cancel_label = app.tr.t(TextKey::Cancel);
    let mut open = true;
    let mut pick_files = false;
    let mut copied = false;
    let mut pick_folder = false;
    let mut browse = false;
    let mut start = false;
    let mut cancel = false;
    let mut apply_template = None;
    let mut save_template_flag = false;
    let mut delete_template_flag = false;

    egui::Window::new(title)
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size([580.0, 620.0])
        .scroll([false, true])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(add_files).clicked() {
                    pick_files = true;
                }
                if ui.button(add_folder).clicked() {
                    pick_folder = true;
                }
            });

            ui.horizontal(|ui| {
                ui.label(&template_label);
                let selected_text = app
                    .pack_state
                    .template_index
                    .and_then(|index| app.pack_templates.get(index))
                    .map(|template| template.name.clone())
                    .unwrap_or_else(|| template_none.clone());
                egui::ComboBox::from_id_salt("pack_template")
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                app.pack_state.template_index.is_none(),
                                &template_none,
                            )
                            .clicked()
                        {
                            app.pack_state.template_index = None;
                        }
                        for (index, template) in app.pack_templates.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    app.pack_state.template_index == Some(index),
                                    &template.name,
                                )
                                .clicked()
                            {
                                app.pack_state.template_index = Some(index);
                                apply_template = Some(index);
                            }
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut app.pack_state.template_name)
                        .hint_text(&template_name_hint)
                        .desired_width(120.0),
                );
                if ui.button(&save_template).clicked() {
                    save_template_flag = true;
                }
                if app.pack_state.template_index.is_some() && ui.button(&delete_template).clicked()
                {
                    delete_template_flag = true;
                }
            });

            ui.add_space(4.0);
            let mut remove_index = None;
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if app.pack_state.sources.is_empty() {
                        ui.label(
                            egui::RichText::new(&pack_empty)
                                .size(12.0)
                                .color(palette.text_sub),
                        );
                    }
                    for (index, path) in app.pack_state.sources.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button("×").clicked() {
                                remove_index = Some(index);
                            }
                            let text = path.display().to_string();
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&text)
                                        .size(12.0)
                                        .color(palette.text_normal),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&text);
                        });
                    }
                });
            if let Some(index) = remove_index {
                app.pack_state.sources.remove(index);
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(output_label);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut app.pack_state.output)
                        .desired_width((ui.available_width() - 90.0).max(180.0)),
                );
                if response.changed() {
                    app.pack_state.confirm_overwrite = false;
                }
                response.on_hover_text(app.pack_state.output.clone());
                if ui.button(browse_label).clicked() {
                    browse = true;
                }
            });
            let output_path = PathBuf::from(app.pack_state.output.trim());
            let output_kind = crate::app::kind_for_output(&output_path);
            let is_zip = matches!(output_kind, Some(ArchiveKind::Zip));
            let is_7z = matches!(output_kind, Some(ArchiveKind::SevenZ));
            let supports_append = output_kind.is_some_and(thzip_core::backend::supports_append);
            let supports_encrypt =
                matches!(output_kind, Some(ArchiveKind::Zip | ArchiveKind::SevenZ));
            if !supports_append && app.pack_state.append {
                app.pack_state.append = false;
                app.pack_state.encrypt = false;
                app.pack_state.password.clear();
            }
            if !supports_encrypt {
                app.pack_state.encrypt = false;
                app.pack_state.password.clear();
            }

            ui.add_enabled_ui(supports_encrypt, |ui| {
                ui.checkbox(&mut app.pack_state.store, store_only);
            });
            if is_zip && !app.pack_state.store {
                ui.horizontal(|ui| {
                    ui.label(&zip_method_label);
                    egui::ComboBox::from_id_salt("pack_zip_method")
                        .selected_text(app.pack_state.zip_method.label())
                        .show_ui(ui, |ui| {
                            for method in [
                                ZipPackMethod::Deflate,
                                ZipPackMethod::Bzip2,
                                ZipPackMethod::Zstd,
                            ] {
                                ui.selectable_value(
                                    &mut app.pack_state.zip_method,
                                    method,
                                    method.label(),
                                );
                            }
                        });
                });
            }
            if is_7z && !app.pack_state.store {
                ui.horizontal(|ui| {
                    ui.label(&sevenz_options_label);
                    ui.label(&sevenz_level_label);
                    egui::ComboBox::from_id_salt("pack_7z_level")
                        .selected_text(app.pack_state.sevenz_level.min(9).to_string())
                        .show_ui(ui, |ui| {
                            for level in 0..=9 {
                                ui.selectable_value(
                                    &mut app.pack_state.sevenz_level,
                                    level,
                                    level.to_string(),
                                );
                            }
                        });
                    ui.label(&sevenz_dict_label);
                    let dict_text = if app.pack_state.sevenz_dict_mib == 0 {
                        sevenz_auto.clone()
                    } else {
                        format!("{} MiB", app.pack_state.sevenz_dict_mib)
                    };
                    egui::ComboBox::from_id_salt("pack_7z_dict")
                        .selected_text(dict_text)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut app.pack_state.sevenz_dict_mib,
                                0,
                                &sevenz_auto,
                            );
                            for mib in [1u32, 4, 16, 64, 256] {
                                ui.selectable_value(
                                    &mut app.pack_state.sevenz_dict_mib,
                                    mib,
                                    format!("{mib} MiB"),
                                );
                            }
                        });
                });
            }
            if is_7z && !app.pack_state.append {
                ui.horizontal(|ui| {
                    ui.label(&volume_label);
                    let volume_text = if app.pack_state.volume_mib == 0 {
                        volume_none.clone()
                    } else {
                        format!("{} MiB", app.pack_state.volume_mib)
                    };
                    egui::ComboBox::from_id_salt("pack_7z_volume")
                        .selected_text(volume_text)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.pack_state.volume_mib, 0, &volume_none);
                            for mib in [100u32, 700, 1024, 4096] {
                                ui.selectable_value(
                                    &mut app.pack_state.volume_mib,
                                    mib,
                                    format!("{mib} MiB"),
                                );
                            }
                        });
                });
            }
            ui.add_enabled_ui(supports_append, |ui| {
                if ui
                    .checkbox(&mut app.pack_state.append, append_mode)
                    .changed()
                {
                    app.pack_state.confirm_overwrite = false;
                    app.pack_state.error = None;
                    if app.pack_state.append {
                        app.pack_state.encrypt = false;
                        app.pack_state.password.clear();
                    }
                }
            });

            ui.add_enabled_ui(supports_encrypt && !app.pack_state.append, |ui| {
                ui.checkbox(&mut app.pack_state.encrypt, aes_encrypt);
            });
            if supports_encrypt && app.pack_state.encrypt && !app.pack_state.append {
                ui.add(
                    egui::TextEdit::singleline(&mut app.pack_state.password)
                        .password(true)
                        .hint_text(password_hint)
                        .desired_width(240.0),
                );
            }
            if is_zip && !app.pack_state.append {
                ui.horizontal(|ui| {
                    ui.label(&comment_label);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.pack_state.comment)
                            .hint_text(&comment_hint)
                            .desired_width((ui.available_width() - 8.0).max(180.0)),
                    );
                });
            }

            ui.label(
                egui::RichText::new(&formats_hint)
                    .size(11.0)
                    .color(palette.text_sub),
            );

            if output_path.is_file() {
                let text = if app.pack_state.append {
                    &append_hint
                } else {
                    &overwrite_hint
                };
                ui.label(egui::RichText::new(text).size(12.0).color(palette.warning));
            } else if app.pack_state.append {
                ui.label(
                    egui::RichText::new(&append_missing)
                        .size(12.0)
                        .color(palette.error),
                );
            }
            if let Some(error) = &app.pack_state.error {
                ui.label(egui::RichText::new(error).size(12.0).color(palette.error));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let label = if app.pack_state.append {
                    start_append
                } else if !app.pack_state.sources.is_empty()
                    && output_path.is_file()
                    && app.pack_state.confirm_overwrite
                {
                    overwrite_and_pack
                } else {
                    start_pack
                };
                if crate::ui::primary_button(ui, &palette, label).clicked() {
                    start = true;
                }
                // 把当前对话框里的选择导出成等价 CLI 命令：可学习、可脚本化。
                if ui.button(&copy_cli).clicked()
                    && let Some(command) = pack_cli_command(&app.pack_state)
                {
                    ui.ctx().copy_text(command);
                    copied = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(cancel_label).clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if copied {
        app.status = cli_copied;
    }

    if let Some(index) = apply_template {
        app.apply_pack_template(index);
    }
    if save_template_flag {
        app.save_pack_template();
    }
    if delete_template_flag && let Some(index) = app.pack_state.template_index {
        app.delete_pack_template(index);
        app.pack_state.template_index = None;
    }

    if pick_files {
        app.pack_add_files();
    } else if pick_folder {
        app.pack_add_folder();
    } else if browse {
        app.pack_browse_output();
    } else if start {
        app.pack_start();
    } else if cancel || !open {
        app.show_pack = false;
        app.pack_state.password.clear();
    }
}

fn relocate_dialog(app: &mut ThzipApp, ctx: &egui::Context) {
    let palette = app.themes.palette();
    let Some(dialog) = app.relocate.as_mut() else {
        return;
    };

    let (title, label) = match dialog.mode {
        RelocateMode::Rename => (
            app.tr.t(TextKey::RelocateRenameTitle),
            app.tr.t(TextKey::RelocatePathLabel),
        ),
        RelocateMode::Move => (
            app.tr.t(TextKey::RelocateMoveTitle),
            app.tr.t(TextKey::RelocateFolderLabel),
        ),
        RelocateMode::BatchRename => (
            app.tr.t(TextKey::RelocateBatchTitle),
            app.tr.t(TextKey::RelocateBatchLabel),
        ),
        RelocateMode::RegexRename => (
            app.tr.t(TextKey::RelocateRegexTitle),
            app.tr.t(TextKey::RelocateRegexPatternLabel),
        ),
    };
    let regex_mode = dialog.mode == RelocateMode::RegexRename;
    let replace_label = app.tr.t(TextKey::RelocateRegexReplaceLabel);
    let regex_hint = app.tr.t(TextKey::RelocateRegexHint);
    let case_label = app.tr.t(TextKey::RelocateCaseInsensitive);
    let apply_label = app.tr.t(TextKey::RelocateApply);
    let cancel_label = app.tr.t(TextKey::Cancel);
    let mut confirmed = false;
    let mut cancelled = false;
    let mut open = true;

    egui::Window::new(title)
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size([440.0, 260.0])
        .show(ctx, |ui| {
            ui.label(label);
            if regex_mode {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut dialog.regex_pattern)
                        .hint_text("ep(\\d+)")
                        .desired_width(ui.available_width()),
                );
                response.request_focus();
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    confirmed = true;
                }
                ui.add_space(6.0);
                ui.label(&replace_label);
                let replacement = ui.add(
                    egui::TextEdit::singleline(&mut dialog.regex_replacement)
                        .hint_text("episode$1")
                        .desired_width(ui.available_width()),
                );
                if replacement.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
                {
                    confirmed = true;
                }
                ui.checkbox(&mut dialog.regex_case_insensitive, case_label);
                ui.label(
                    egui::RichText::new(regex_hint)
                        .size(12.0)
                        .color(palette.text_sub),
                );
            } else {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut dialog.input)
                        .desired_width(ui.available_width()),
                );
                response.request_focus();
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    confirmed = true;
                }
            }
            if let Some(error) = &dialog.error {
                ui.label(egui::RichText::new(error).color(palette.error));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if crate::ui::primary_button(ui, &palette, apply_label).clicked() {
                    confirmed = true;
                }
                if ui.button(cancel_label).clicked() {
                    cancelled = true;
                }
            });
        });

    if confirmed {
        app.apply_relocate();
    } else if cancelled || !open {
        app.relocate = None;
    }
}

fn password_prompt(app: &mut ThzipApp, ctx: &egui::Context) {
    let remember_available = app.remember_password;
    let Some(prompt) = app.pending_password.as_mut() else {
        return;
    };

    // 只在首次展示时解密：之后用户清空输入不应被旧密码再次填回去。
    if !prompt.prefilled {
        prompt.prefilled = true;
        if remember_available {
            prompt.saved = crate::secret_store::load_all();
        }
        if prompt.input.is_empty()
            && let Some(first) = prompt.saved.first()
        {
            prompt.input = first.expose().to_owned();
        }
    }

    let title = app.tr.t(TextKey::PasswordPrompt);
    let cancel_label = app.tr.t(TextKey::Cancel);
    let open_label = app.tr.t(TextKey::Open);
    let password_hint = app.tr.t(TextKey::Password);
    let remember_label = app.tr.t(TextKey::RememberPassword);
    let remember_note = app.tr.t(TextKey::RememberPasswordNote);
    let saved_label = app.tr.t(TextKey::SavedPasswords);
    let path = prompt.path.display().to_string();
    let mut remember = remember_available;
    let mut confirmed = false;
    let mut cancelled = false;
    let mut open = true;

    let palette = app.themes.palette();
    egui::Window::new(title)
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size([440.0, 250.0])
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(path).size(12.0).color(palette.text_sub));
            ui.add_space(4.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut prompt.input)
                    .password(true)
                    .hint_text(&password_hint)
                    .desired_width(240.0),
            );
            response.request_focus();
            if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                confirmed = true;
            }
            // 记住的密码可能不止一个：下拉选择，避免不同包的密码互相覆盖。
            if !prompt.saved.is_empty() {
                egui::ComboBox::from_id_salt("saved_passwords")
                    .selected_text(saved_label)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for (index, secret) in prompt.saved.iter().enumerate() {
                            let masked = "•".repeat(secret.expose().chars().count().min(12));
                            if ui
                                .selectable_label(false, format!("{}  {}", index + 1, masked))
                                .clicked()
                            {
                                prompt.input = secret.expose().to_owned();
                            }
                        }
                    });
            }
            if let Some(error) = &prompt.error {
                ui.label(egui::RichText::new(error).color(palette.error));
            }
            ui.add_space(6.0);
            ui.checkbox(&mut remember, remember_label);
            if remember {
                ui.label(
                    egui::RichText::new(remember_note)
                        .size(11.0)
                        .color(palette.text_sub),
                );
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if crate::ui::primary_button(ui, &palette, open_label).clicked() {
                    confirmed = true;
                }
                if ui.button(cancel_label).clicked() {
                    cancelled = true;
                }
            });
        });

    if confirmed {
        if let Some(prompt) = app.pending_password.take() {
            if remember && !prompt.input.is_empty() {
                if let Err(err) =
                    crate::secret_store::remember(&SecretString::new(prompt.input.clone()))
                {
                    crate::logging::warn_fields(
                        "secret",
                        "remember failed",
                        &[("error", &err.to_string())],
                    );
                }
            } else if !remember {
                crate::secret_store::clear();
            }
            if remember != app.remember_password {
                app.remember_password = remember;
                app.touch_settings();
            }
            app.open_path(prompt.path, Some(SecretString::new(prompt.input)));
        }
    } else if cancelled || !open {
        app.pending_password = None;
    }
}

fn precheck(app: &mut ThzipApp, ctx: &egui::Context) {
    let current_encoding = app.name_override;
    // 先取出归档路径：随后 pending 会借走 app，闭包里就拿不到了。
    let archive_path = app.archive_path.clone();
    let mut selected_encoding = current_encoding;
    let encoding_label = app.tr.t(TextKey::NameEncoding);
    let volumes_label = app.tr.t(TextKey::Volumes);
    let volume_info = app
        .pending_extract
        .as_ref()
        .and_then(|pending| pending.reader.lock().ok())
        .and_then(|reader| reader.volume_info());
    let Some(pending) = app.pending_extract.as_mut() else {
        return;
    };

    let palette = app.themes.palette();
    let title = app.tr.t(TextKey::Precheck);
    let start_label = app.tr.t(TextKey::StartExtract);
    let copy_cli = app.tr.t(TextKey::CopyCliCommand);
    let cli_copied = app.tr.t(TextKey::CliCommandCopied);
    let cancel_label = app.tr.t(TextKey::Cancel);
    let target_label = app.tr.t(TextKey::ExtractTo);
    let total_label = app.tr.t(TextKey::TotalSize);
    let largest_label = app.tr.t(TextKey::LargestFile);
    let free_label = app.tr.t(TextKey::FreeSpace);
    let conflicts_label = app.tr.t(TextKey::Conflicts);
    let warnings_label = app.tr.t(TextKey::Warnings);
    let skip_label = app.tr.t(TextKey::SkipExisting);
    let overwrite_label = app.tr.t(TextKey::OverwriteExisting);
    let rename_label = app.tr.t(TextKey::RenameExisting);
    let autono_label = app.tr.t(TextKey::AutoNumberExisting);

    let plan = &pending.plan;
    let entries = plan.items.len();
    let total = plan.total_bytes;
    let largest = plan.largest_entry;
    let free = plan.free_space;
    let conflicts = plan.conflicts.len();
    let warnings = plan.warnings.len();
    let needs_password = plan.needs_password;
    let conflict_lines: Vec<String> = plan
        .conflicts
        .iter()
        .map(|item| crate::i18n::warnings::conflict(app.locale, item))
        .collect();
    let warning_lines: Vec<String> = plan
        .warnings
        .iter()
        .map(|item| crate::i18n::warnings::warning(app.locale, item))
        .collect();
    let target = pending.target.display().to_string();
    let entry_count = app
        .tr
        .tf(TextKey::EntryCount, &[("count", &entries.to_string())]);
    let unknown_label = app.tr.t(TextKey::Unknown);
    let encrypted_notice = app.tr.t(TextKey::PrecheckEncrypted);
    let low_space_notice = app.tr.t(TextKey::PrecheckLowSpace);
    let conflict_policy = app.tr.t(TextKey::ConflictPolicy);
    let risk_title = app.tr.t(TextKey::RiskTitle);
    let risk_ack = app.tr.t(TextKey::RiskAck);
    // 三类高风险条件在 app 侧归一化：core 只提供 BombSuspected 与 free_space，
    // 空间与 FAT32 单文件上限由预检结果直接判断。
    let mut risk_lines: Vec<String> = plan
        .warnings
        .iter()
        .filter(|warning| matches!(warning, PlanWarning::BombSuspected { .. }))
        .map(|warning| crate::i18n::warnings::warning(app.locale, warning))
        .collect();
    if let Some(free) = plan.free_space
        && plan.total_bytes > free
    {
        risk_lines.push(app.tr.t(TextKey::PrecheckLowSpace));
    }
    if plan.largest_entry > FAT32_MAX_FILE && crate::volume::is_fat32(&pending.target) {
        risk_lines.push(app.tr.t(TextKey::RiskFat32));
    }
    let risky = !risk_lines.is_empty();

    let mut start = false;
    let mut cancel = false;
    let mut copied = false;
    let mut open = true;

    egui::Window::new(title)
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size([500.0, 560.0])
        .scroll([false, true])
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(&entry_count).size(17.0).strong());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&encoding_label).color(palette.text_sub));
                egui::ComboBox::from_id_salt("precheck_name_encoding")
                    .selected_text(selected_encoding.label())
                    .show_ui(ui, |ui| {
                        for option in [
                            NameOverride::Auto,
                            NameOverride::Utf8,
                            NameOverride::Gbk,
                            NameOverride::ShiftJis,
                            NameOverride::Raw,
                        ] {
                            ui.selectable_value(&mut selected_encoding, option, option.label());
                        }
                    });
            });
            ui.add_space(6.0);
            egui::Grid::new("precheck_grid")
                .num_columns(2)
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(target_label).color(palette.text_sub));
                    ui.label(&target);
                    ui.end_row();

                    if let Some((count, bytes)) = volume_info {
                        ui.label(egui::RichText::new(&volumes_label).color(palette.text_sub));
                        ui.label(format!("{count} / {}", format_bytes(bytes)));
                        ui.end_row();
                    }

                    ui.label(egui::RichText::new(total_label).color(palette.text_sub));
                    ui.label(format_bytes(total));
                    ui.end_row();

                    ui.label(egui::RichText::new(largest_label).color(palette.text_sub));
                    ui.label(format_bytes(largest));
                    ui.end_row();

                    ui.label(egui::RichText::new(free_label).color(palette.text_sub));
                    ui.label(
                        free.map(format_bytes)
                            .unwrap_or_else(|| unknown_label.clone()),
                    );
                    ui.end_row();

                    ui.label(egui::RichText::new(&conflicts_label).color(palette.text_sub));
                    let color = if conflicts > 0 {
                        palette.warning
                    } else {
                        palette.success
                    };
                    ui.label(egui::RichText::new(conflicts.to_string()).color(color));
                    ui.end_row();

                    ui.label(egui::RichText::new(&warnings_label).color(palette.text_sub));
                    ui.label(warnings.to_string());
                    ui.end_row();
                });

            if !conflict_lines.is_empty() {
                ui.add_space(4.0);
                egui::CollapsingHeader::new(format!("{conflicts_label}: {conflicts}"))
                    .default_open(false)
                    .show(ui, |ui| {
                        for line in conflict_lines.iter().take(crate::i18n::warnings::MAX_LINES) {
                            ui.label(egui::RichText::new(line).size(12.0));
                        }
                        if conflict_lines.len() > crate::i18n::warnings::MAX_LINES {
                            ui.label("…");
                        }
                    });
            }
            if !warning_lines.is_empty() {
                egui::CollapsingHeader::new(format!("{warnings_label}: {warnings}"))
                    .default_open(false)
                    .show(ui, |ui| {
                        for line in warning_lines.iter().take(crate::i18n::warnings::MAX_LINES) {
                            ui.label(egui::RichText::new(line).size(12.0));
                        }
                        if warning_lines.len() > crate::i18n::warnings::MAX_LINES {
                            ui.label("…");
                        }
                    });
            }

            if needs_password {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&encrypted_notice).color(palette.warning));
            }
            if let Some(free) = free
                && total > free
            {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&low_space_notice).color(palette.error));
            }

            if risky {
                ui.add_space(6.0);
                egui::Frame::default()
                    .fill(palette.error.gamma_multiply(0.16))
                    .stroke(egui::Stroke::new(1.0, palette.error))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&risk_title)
                                .strong()
                                .color(palette.error),
                        );
                        for line in risk_lines.iter().take(crate::i18n::warnings::MAX_LINES) {
                            ui.label(egui::RichText::new(line).size(12.0).color(palette.error));
                        }
                        if risk_lines.len() > crate::i18n::warnings::MAX_LINES {
                            ui.label("…");
                        }
                        ui.add_space(4.0);
                        ui.checkbox(&mut pending.risk_acknowledged, &risk_ack);
                    });
            }

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(&conflict_policy)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            ui.radio_value(&mut pending.policy, OverwritePolicy::Skip, skip_label);
            ui.radio_value(
                &mut pending.policy,
                OverwritePolicy::Overwrite,
                overwrite_label,
            );
            ui.radio_value(&mut pending.policy, OverwritePolicy::Rename, rename_label);
            ui.radio_value(
                &mut pending.policy,
                OverwritePolicy::AutoNumber,
                autono_label,
            );

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                // 高风险时按钮禁用而不是直接隐藏：用户能看到"为什么不能点"。
                let ready = !risky || pending.risk_acknowledged;
                ui.add_enabled_ui(ready, |ui| {
                    if crate::ui::primary_button(ui, &palette, start_label).clicked() {
                        start = true;
                    }
                });
                // 把当前预检参数导出成等价 CLI 命令。
                if ui.button(&copy_cli).clicked()
                    && let Some(command) = extract_cli_command(
                        archive_path.as_deref(),
                        &target,
                        pending.policy,
                        needs_password,
                    )
                {
                    ui.ctx().copy_text(command);
                    copied = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(cancel_label).clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if copied {
        app.status = cli_copied;
    }

    if selected_encoding != current_encoding {
        app.apply_name_override(selected_encoding);
    }

    if start {
        app.start_extract();
    } else if cancel || !open {
        app.pending_extract = None;
    }
}

/// FAT32 单文件上限：4 GiB - 1。
const FAT32_MAX_FILE: u64 = 4 * 1024 * 1024 * 1024 - 1;

/// 命令行参数的通用引号：含空白或引号时整体加双引号，内部引号成对。
fn quote_arg(text: &str) -> String {
    if text.is_empty() || text.contains([' ', '\t', '"']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// 打包对话框 → 等价 `thzip pack` 命令。密码不进命令（只留占位符）。
fn pack_cli_command(state: &PackState) -> Option<String> {
    let output = state.output.trim();
    if output.is_empty() || state.sources.is_empty() {
        return None;
    }
    let kind = crate::app::kind_for_output(std::path::Path::new(output));
    let mut parts = vec!["thzip".to_owned(), "pack".to_owned(), quote_arg(output)];
    for source in &state.sources {
        parts.push(quote_arg(&source.display().to_string()));
    }
    if state.store {
        parts.push("--store".to_owned());
    } else if matches!(kind, Some(thzip_core::types::ArchiveKind::Zip)) {
        parts.push("--method".to_owned());
        parts.push(state.zip_method.key().to_owned());
    }
    if matches!(kind, Some(thzip_core::types::ArchiveKind::SevenZ)) {
        parts.push("--7z-level".to_owned());
        parts.push(state.sevenz_level.to_string());
        if state.sevenz_dict_mib > 0 {
            parts.push("--7z-dict".to_owned());
            parts.push(state.sevenz_dict_mib.to_string());
        }
    }
    if state.volume_mib > 0 {
        parts.push("--volume-size".to_owned());
        parts.push(state.volume_mib.to_string());
    }
    if state.append {
        parts.push("--append".to_owned());
    }
    if !state.comment.trim().is_empty() {
        parts.push("--comment".to_owned());
        parts.push(quote_arg(state.comment.trim()));
    }
    if state.encrypt {
        parts.push("--password".to_owned());
        // PowerShell 把未加引号的 < > 当重定向，占位符必须带引号才能直接粘贴。
        parts.push("\"<密码>\"".to_owned());
    }
    Some(parts.join(" "))
}

/// 预检对话框 → 等价 `thzip extract` 命令。
fn extract_cli_command(
    archive: Option<&std::path::Path>,
    target: &str,
    policy: OverwritePolicy,
    needs_password: bool,
) -> Option<String> {
    let archive = archive?;
    let mut parts = vec![
        "thzip".to_owned(),
        "extract".to_owned(),
        quote_arg(&archive.display().to_string()),
        quote_arg(target),
    ];
    match policy {
        // Ask 在 CLI 里等价于默认的跳过；对话框不会选它（预检已给出冲突列表）。
        OverwritePolicy::Ask | OverwritePolicy::Skip => {}
        OverwritePolicy::Overwrite => parts.push("--force".to_owned()),
        OverwritePolicy::Rename => parts.push("--rename".to_owned()),
        OverwritePolicy::AutoNumber => parts.push("--number".to_owned()),
    }
    if needs_password {
        parts.push("--password".to_owned());
        // PowerShell 把未加引号的 < > 当重定向，占位符必须带引号才能直接粘贴。
        parts.push("\"<密码>\"".to_owned());
    }
    Some(parts.join(" "))
}

/// 经典十六进制转储：偏移 + 16 字节十六进制 + ASCII 栏。
fn hex_dump(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(16) * 80);
    for (line, chunk) in data.chunks(16).enumerate() {
        out.push_str(&format!("{:08X}  ", line * 16));
        for byte in chunk {
            out.push_str(&format!("{byte:02X} "));
        }
        for _ in chunk.len()..16 {
            out.push_str("   ");
        }
        out.push_str(" |");
        for byte in chunk {
            let ch = *byte as char;
            out.push(if ch.is_ascii_graphic() || ch == ' ' {
                ch
            } else {
                '.'
            });
        }
        out.push_str("|\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{extract_cli_command, hex_dump, pack_cli_command, quote_arg};
    use crate::app::{PackState, ZipPackMethod};
    use std::path::{Path, PathBuf};
    use thzip_core::plan::OverwritePolicy;

    #[test]
    fn hex_dump_lays_out_offsets_hex_and_ascii() {
        let dump = hex_dump(b"AB\x00\xffCD");
        let first = dump.lines().next().unwrap();
        assert!(first.starts_with("00000000  41 42 00 FF 43 44"));
        assert!(first.ends_with("|AB..CD|"));
        // 恰好 16 字节时只有一行；17 字节时第二行偏移正确。
        let dump = hex_dump(&[0u8; 17]);
        let lines: Vec<_> = dump.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].starts_with("00000010"));
    }

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg("with space"), "\"with space\"");
        assert_eq!(quote_arg("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(quote_arg(""), "\"\"");
    }

    #[test]
    fn pack_command_maps_dialog_state_to_cli() {
        let mut state = PackState {
            output: "C:/out/a b.zip".to_owned(),
            sources: vec![PathBuf::from("C:/in/x.txt")],
            zip_method: ZipPackMethod::Zstd,
            ..PackState::default()
        };
        let command = pack_cli_command(&state).unwrap();
        assert_eq!(
            command,
            "thzip pack \"C:/out/a b.zip\" C:/in/x.txt --method zstd"
        );

        // 7z 输出：只带 7z 参数，zip 方法不出现。
        state.output = "C:/out/a.7z".to_owned();
        state.sevenz_level = 5;
        state.sevenz_dict_mib = 16;
        state.append = true;
        let command = pack_cli_command(&state).unwrap();
        assert_eq!(
            command,
            "thzip pack C:/out/a.7z C:/in/x.txt --7z-level 5 --7z-dict 16 --append"
        );
        // 没有输入或输出时不给命令。
        state.sources.clear();
        assert!(pack_cli_command(&state).is_none());
    }

    #[test]
    fn extract_command_maps_policy_and_password() {
        let command = extract_cli_command(
            Some(Path::new("C:/a.zip")),
            "C:/out dir",
            OverwritePolicy::Rename,
            true,
        )
        .unwrap();
        assert_eq!(
            command,
            "thzip extract C:/a.zip \"C:/out dir\" --rename --password \"<密码>\""
        );
        // 跳过是默认策略，不写标志。
        let command = extract_cli_command(
            Some(Path::new("C:/a.zip")),
            "C:/out",
            OverwritePolicy::Skip,
            false,
        )
        .unwrap();
        assert_eq!(command, "thzip extract C:/a.zip C:/out");
        assert!(extract_cli_command(None, "C:/out", OverwritePolicy::Skip, false).is_none());
    }
}
