use eframe::egui;
use egui_extras::{Column, TableBuilder};
use thzip_core::types::Method;

use crate::app::{
    EntryOpenIntent, RelocateMode, RowClick, SortKey, ThzipApp, looks_like_archive, select_row,
};
use crate::i18n::TextKey;
use crate::theme::ResKey;
use crate::ui::format_bytes;

const ROW_H: f32 = 30.0;
const NAME_W: f32 = 320.0;
const SIZE_W: f32 = 92.0;
const PACKED_W: f32 = 92.0;
const RATIO_W: f32 = 68.0;
const METHOD_W: f32 = 80.0;
const TIME_W: f32 = 126.0;
const CRC_W: f32 = 82.0;

/// 右键菜单里的一次性动作；表格闭包只记录，循环结束后统一执行。
#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Preview,
    Extract,
    ExtractHere,
    OpenNested,
    OpenWith,
    Rename,
    Move,
    BatchRename,
    RegexRename,
    Delete,
    SelectAll,
    ClearSelection,
    Properties,
    CopyFiles,
}

/// 与拖拽矩形相交的行索引，保持表格顺序。
fn rows_in_drag(row_rects: &[(usize, egui::Rect)], drag: egui::Rect) -> Vec<usize> {
    row_rects
        .iter()
        .filter(|(_, rect)| rect.intersects(drag))
        .map(|(index, _)| *index)
        .collect()
}

pub fn show(app: &mut ThzipApp, root: &mut egui::Ui) {
    let palette = app.themes.palette();
    let title = if app.archive_name.is_empty() {
        app.tr.t(TextKey::EmptyArchive)
    } else {
        app.archive_name.clone()
    };
    let kind = app.archive_kind.map(|kind| kind.label()).unwrap_or("—");
    let path_hint = app
        .archive_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let comment = app.comment.clone();
    let comment_label = app.tr.t(TextKey::Comment);
    let search_hint = app.tr.t(TextKey::SearchHint);
    let empty_text = app.tr.t(TextKey::EmptyArchive);
    let empty_hint = app.tr.t(TextKey::EmptyHint);
    let clear_selection = app.tr.t(TextKey::ClearSelection);
    let select_all = app.tr.t(TextKey::SelectAll);
    let delete_selected_text = app.tr.t(TextKey::DeleteSelected);
    let rename_selected_text = app.tr.t(TextKey::RenameSelected);
    let move_selected_text = app.tr.t(TextKey::MoveSelected);
    let batch_rename_text = app.tr.t(TextKey::BatchRenameSelected);
    let regex_rename_text = app.tr.t(TextKey::RegexRenameSelected);
    let preview_label = app.tr.t(TextKey::Preview);
    let extract_label = app.tr.t(TextKey::Extract);
    let extract_here_label = app.tr.t(TextKey::ShellExtractHere);
    let open_nested_label = app.tr.t(TextKey::OpenNested);
    let open_with_label = app.tr.t(TextKey::OpenWithDefault);
    let copy_name_label = app.tr.t(TextKey::CopyName);
    let copy_files_label = app.tr.t(TextKey::CopyFiles);
    let enter_folder_label = app.tr.t(TextKey::EnterFolder);
    let locate_folder_label = app.tr.t(TextKey::LocateInFolder);
    let properties_label = app.tr.t(TextKey::Properties);
    let go_up = app.tr.t(TextKey::GoUp);
    let col_name = app.tr.t(TextKey::ColName);
    let col_size = app.tr.t(TextKey::ColSize);
    let col_packed = app.tr.t(TextKey::ColPacked);
    let col_ratio = app.tr.t(TextKey::ColRatio);
    let col_method = app.tr.t(TextKey::ColMethod);
    let col_time = app.tr.t(TextKey::ColTime);
    let col_crc = app.tr.t(TextKey::ColCrc);
    let col_flags = app.tr.t(TextKey::ColFlags);
    let only_anomalies_label = app.tr.t(TextKey::OnlyAnomalies);
    let flat_label = app.tr.t(TextKey::FlatView);
    let columns_label = app.tr.t(TextKey::ColumnsMenu);
    let no_matches = app.tr.t(TextKey::NoMatches);
    let crc_mismatch_hint = app.tr.t(TextKey::CrcMismatch);
    let sort_hint = app.tr.t(TextKey::SortHint);
    let flag_locked = app.tr.t(TextKey::FlagLocked);
    let flag_spoofed = app.tr.t(TextKey::FlagSpoofed);
    let spoofed_hint = app.tr.t(TextKey::SpoofedHint);
    let unknown_method = app.tr.t(TextKey::Unknown);
    let rows = app.filtered_entries();
    let panel_bg =
        crate::ui::nine_patch::NinePatch::from_theme(app.themes.current(), ResKey::PanelBg);

    let mut delete_selected = false;
    let mut preview_selected = false;
    let mut relocate_rename = false;
    let mut relocate_move = false;
    let mut relocate_batch = false;
    let mut relocate_regex = false;
    egui::CentralPanel::default()
        .frame(
            egui::Frame::default()
                .fill(palette.bg_window)
                .inner_margin(egui::Margin::same(14)),
        )
        .show(root, |ui| {
            if let Some(bg) = panel_bg {
                bg.paint(ui, ui.max_rect(), egui::Color32::WHITE);
            }
            if app.reader.is_some() {
                ui.horizontal_wrapped(|ui| {
                    let hover = match &comment {
                        Some(text) => format!("{path_hint}\n\n{}: {text}", comment_label),
                        None => path_hint.clone(),
                    };
                    ui.label(egui::RichText::new(title.clone()).size(20.0).strong())
                        .on_hover_text(hover);
                    egui::Frame::default()
                        .fill(palette.accent_soft.gamma_multiply(0.72))
                        .corner_radius(egui::CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(kind).size(11.0).color(palette.accent));
                        });
                    if ui
                        .small_button("ⓘ")
                        .on_hover_text(&properties_label)
                        .accessible_name(properties_label.clone())
                        .clicked()
                    {
                        app.show_properties = true;
                    }
                    if let Some(text) = &comment {
                        egui::Frame::default()
                            .fill(palette.warning.gamma_multiply(0.18))
                            .corner_radius(egui::CornerRadius::same(5))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(comment_label.clone())
                                        .size(11.0)
                                        .color(palette.warning),
                                )
                                .on_hover_text(text.clone());
                            });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut search = app.search.clone();
                        let width = ui.available_width().clamp(150.0, 240.0);
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut search)
                                .hint_text(search_hint)
                                .desired_width(width),
                        );
                        if app.focus_search {
                            response.request_focus();
                            app.focus_search = false;
                        }
                        if response.changed() {
                            app.search = search;
                        }
                    });
                });
                // 归档内目录导航：面包屑 + 上级按钮，进入子目录后才能用。
                if !app.archive_dir.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button("↑")
                            .on_hover_text(&go_up)
                            .accessible_name(go_up.clone())
                            .clicked()
                        {
                            app.archive_dir_up();
                        }
                        if ui.link(&app.archive_name).clicked() {
                            app.enter_archive_dir("");
                        }
                        for (label, prefix) in app.archive_dir_segments() {
                            ui.label("›");
                            if ui.link(label).clicked() {
                                app.enter_archive_dir(&prefix);
                            }
                        }
                    });
                }
                if !app.entries.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        // 过滤可能把当前页清空，工具条必须常驻，否则开关本身会消失。
                        if ui
                            .toggle_value(&mut app.only_anomalies, &only_anomalies_label)
                            .changed()
                        {
                            app.touch_settings();
                        }
                        // 扁平视图：整包一次列出，忽略目录层级。
                        if ui.toggle_value(&mut app.flat_view, &flat_label).changed() {
                            app.touch_settings();
                        }
                        // 停靠式预览窗格：单选条目时自动加载。
                        let preview_label = app.tr.t(TextKey::PreviewPane);
                        if ui
                            .toggle_value(&mut app.preview_pane, &preview_label)
                            .changed()
                        {
                            app.touch_settings();
                            if !app.preview_pane {
                                app.preview = None;
                                app.preview_attempt = None;
                            }
                        }
                        // 列显示/隐藏：名称与标记列固定，中间 6 列可关。
                        ui.menu_button(&columns_label, |ui| {
                            let columns = [
                                (1, &col_size),
                                (2, &col_packed),
                                (3, &col_ratio),
                                (4, &col_method),
                                (5, &col_time),
                                (6, &col_crc),
                            ];
                            for (index, label) in columns {
                                let mut visible = app.column_visible(index);
                                if ui.checkbox(&mut visible, label).changed() {
                                    app.set_column_visible(index, visible);
                                }
                            }
                        });
                        ui.separator();
                        if ui.button(&select_all).clicked() {
                            app.select_all_filtered();
                        }
                        if ui.button(&clear_selection).clicked() {
                            app.selected.clear();
                            app.last_selected = None;
                        }
                        if !app.selected.is_empty() {
                            ui.separator();
                            if app.selected.len() == 1 && ui.button(&preview_label).clicked() {
                                preview_selected = true;
                            }
                            if app.selected.len() == 1 && ui.button(&rename_selected_text).clicked() {
                                relocate_rename = true;
                            }
                            if ui.button(&move_selected_text).clicked() {
                                relocate_move = true;
                            }
                            if app.selected.len() >= 2 && ui.button(&batch_rename_text).clicked() {
                                relocate_batch = true;
                            }
                            if app.selected.len() >= 2 && ui.button(&regex_rename_text).clicked() {
                                relocate_regex = true;
                            }
                            if crate::ui::danger_button(ui, &palette, &delete_selected_text).clicked()
                            {
                                delete_selected = true;
                            }
                        }
                    });
                }
                ui.add_space(12.0);
            }

            if rows.is_empty() {
                // 有归档但被搜索/异常过滤清空：给一句明确解释，不要伪装成"未打开归档"。
                if !app.entries.is_empty() {
                    ui.add_space(28.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(no_matches)
                                .size(14.0)
                                .color(palette.text_sub),
                        );
                    });
                    return;
                }
                let top_space = (ui.available_height() - 250.0).max(24.0) * 0.32;
                ui.add_space(top_space);
                ui.vertical_centered(|ui| {
                    let width = ui.available_width().min(560.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 220.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            crate::ui::card_frame(&palette)
                                .inner_margin(egui::Margin::symmetric(24, 22))
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(62.0, 62.0),
                                            egui::Layout::centered_and_justified(
                                                egui::Direction::TopDown,
                                            ),
                                            |ui| {
                                                egui::Frame::default()
                                                    .fill(palette.accent_soft)
                                                    .corner_radius(egui::CornerRadius::same(12))
                                                    .inner_margin(egui::Margin::same(12))
                                                    .show(ui, |ui| {
                                                        ui.set_min_size(egui::vec2(38.0, 38.0));
                                                        if let Some(texture) = app
                                                            .themes
                                                            .texture(ResKey::IconArchiveZip)
                                                        {
                                                            ui.centered_and_justified(|ui| {
                                                                ui.add(
                                                                    egui::Image::new(
                                                                        egui::load::SizedTexture::new(
                                                                            texture.id(),
                                                                            egui::vec2(34.0, 34.0),
                                                                        ),
                                                                    )
                                                                    .fit_to_exact_size(egui::vec2(
                                                                        34.0, 34.0,
                                                                    )),
                                                                );
                                                            });
                                                        } else {
                                                            ui.centered_and_justified(|ui| {
                                                                ui.label(
                                                                    egui::RichText::new("SA")
                                                                        .size(18.0)
                                                                        .strong()
                                                                        .color(palette.accent),
                                                                );
                                                            });
                                                        }
                                                    });
                                            },
                                        );
                                        ui.add_space(12.0);
                                        ui.label(
                                            egui::RichText::new(empty_text).size(19.0).strong(),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(&empty_hint)
                                                .size(13.0)
                                                .color(palette.text_sub),
                                        );
                                        if app.reader.is_none() {
                                            ui.add_space(16.0);
                                            let open = app.tr.t(TextKey::Open);
                                            if crate::ui::primary_action_button(
                                                ui,
                                                app,
                                                ResKey::IconArchive7z,
                                                open,
                                            )
                                            .clicked()
                                            {
                                                app.open_archive_dialog();
                                            }
                                            // 空状态是“最近打开”最容易被看到的地方：最多列 5 条。
                                            if !app.recent_archives.is_empty() {
                                                ui.add_space(12.0);
                                                let label = app.tr.t(TextKey::RecentArchives);
                                                ui.label(
                                                    egui::RichText::new(label)
                                                        .size(11.0)
                                                        .color(palette.text_sub),
                                                );
                                                let mut picked = None;
                                                for path in app.recent_archives.iter().take(5) {
                                                    let name = path
                                                        .file_name()
                                                        .map(|name| {
                                                            name.to_string_lossy().into_owned()
                                                        })
                                                        .unwrap_or_else(|| {
                                                            path.display().to_string()
                                                        });
                                                    if ui
                                                        .link(name)
                                                        .on_hover_text(path.display().to_string())
                                                        .clicked()
                                                    {
                                                        picked = Some(path.clone());
                                                    }
                                                }
                                                if let Some(path) = picked {
                                                    app.open_path(path, None);
                                                }
                                            }
                                        }
                                    });
                                });
                        },
                    );
                });
                return;
            }

            let entries = &app.entries;
            let folder_icon = app.themes.texture(ResKey::IconFolder).map(|tex| tex.id());
            let file_icon = app.themes.texture(ResKey::IconFile).map(|tex| tex.id());
            let lock_icon = app
                .themes
                .texture(ResKey::IconArchiveEncrypted)
                .map(|tex| tex.id());
            let mut row_click: Option<(RowClick, usize)> = None;
            let mut row_right_click: Option<usize> = None;
            let mut menu_action: Option<MenuAction> = None;
            let mut enter_dir: Option<String> = None;
            let mut nested_index: Option<usize> = None;
            let mut preview_index = None;
            let mut header_click = None;

            // TableBuilder 让表头与数据行共用同一套列宽，不会再出现列错位。
            let compact = ui.available_width() < 800.0;
            let default_widths = if compact {
                [
                    190.0, 72.0, 72.0, 52.0, 60.0, 96.0, 68.0,
                ]
            } else {
                [
                    NAME_W, SIZE_W, PACKED_W, RATIO_W, METHOD_W, TIME_W, CRC_W,
                ]
            };
            // 只接受"看着像列宽"的历史值：长度对、有限、不是 0 或负数。
            let widths = if compact {
                default_widths
            } else {
                app.column_widths
                    .as_ref()
                    .filter(|widths| widths.len() >= 7)
                    .map(|widths| {
                        let mut out = default_widths;
                        for (slot, value) in out.iter_mut().zip(widths.iter()) {
                            if value.is_finite() && *value >= 32.0 {
                                *slot = *value;
                            }
                        }
                        out
                    })
                    .unwrap_or(default_widths)
            };
            // 修饰键在同一帧内不变，进表前读一次，避免在行闭包里再借 ui。
            let modifiers = ui.input(|input| input.modifiers);
            let mut builder = TableBuilder::new(ui)
                .id_salt(if compact {
                    "archive_table_compact"
                } else {
                    "archive_table"
                })
                .striped(true)
                .resizable(true)
                .sense(egui::Sense::CLICK)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(
                    Column::initial(widths[0])
                        .at_least(if compact { 150.0 } else { 160.0 })
                        .clip(true),
                );
            // 中间 6 列按可见性添加；名称（上）与标记（remainder，下）固定。
            for (index, width) in widths.iter().enumerate().skip(1) {
                if app.column_visible(index) {
                    builder = builder.column(Column::initial(*width).clip(true));
                }
            }
            // 键盘移动后把目标行滚进视野；只消费一次，鼠标滚动不受影响。
            if let Some(scroll) = app.scroll_to_row.take() {
                builder = builder.scroll_to_row(scroll, Some(egui::Align::Center));
            }
            let table = builder.column(Column::remainder().clip(true)).header(
                32.0,
                |mut header| {
                    header.col(|ui| {
                        sort_header(
                            ui,
                            app,
                            SortKey::Name,
                            &col_name,
                            &sort_hint,
                            &mut header_click,
                        );
                    });
                    for (index, key, text) in [
                        (1, SortKey::Size, &col_size),
                        (2, SortKey::Packed, &col_packed),
                        (3, SortKey::Ratio, &col_ratio),
                        (4, SortKey::Method, &col_method),
                        (5, SortKey::Time, &col_time),
                    ] {
                        if app.column_visible(index) {
                            header.col(|ui| {
                                sort_header(ui, app, key, text, &sort_hint, &mut header_click);
                            });
                        }
                    }
                    if app.column_visible(6) {
                        header.col(|ui| {
                            // CRC 不参与排序：它是校验值，排序没有语义。
                            ui.strong(&col_crc);
                        });
                    }
                    header.col(|ui| {
                        ui.strong(&col_flags);
                    });
                },
            );
            // 用户拖动列宽后回写设置；表头与行共用 widths，这里读到的就是最终值。
            let mut measured: Vec<f32> = Vec::new();
            // 框选：记录每行的屏幕矩形，帧末按拖拽矩形统一选中。
            let mut row_rects: Vec<(usize, egui::Rect)> = Vec::new();
            table.body(|body| {
                measured = body.widths().to_vec();
                    body.rows(ROW_H, rows.len(), |mut row| {
                        let index = rows[row.index()];
                        let entry = &entries[index];
                        let selected = app.selected.contains(&index);
                        let guard = thzip_core::safety::guard_display(&entry.display);
                        row.set_selected(selected);

                        row.col(|ui| {
                            let icon_id = if entry.kind.is_dir() {
                                folder_icon
                            } else if entry.encrypted {
                                lock_icon.or(file_icon)
                            } else {
                                file_icon
                            };
                            match icon_id {
                                Some(id) => {
                                    ui.add(
                                        egui::Image::new(egui::load::SizedTexture::new(
                                            id,
                                            egui::vec2(14.0, 14.0),
                                        ))
                                        .fit_to_exact_size(egui::vec2(14.0, 14.0)),
                                    );
                                }
                                None => {
                                    let (dot, _) = ui.allocate_exact_size(
                                        egui::vec2(8.0, 8.0),
                                        egui::Sense::hover(),
                                    );
                                    let color = if entry.kind.is_dir() {
                                        palette.warning
                                    } else {
                                        palette.accent
                                    };
                                    ui.painter().rect_filled(
                                        dot,
                                        egui::CornerRadius::same(2),
                                        color,
                                    );
                                }
                            }
                            // 预检或显式防护发现的可疑名字：用 ⚠ 把风险前置到名称旁边，
                            // 不依赖用户去"标记"列里找。
                            let plan_reason = app.outcomes.suspicious.get(&entry.id);
                            if guard.suspicious || plan_reason.is_some() {
                                let reason = plan_reason
                                    .cloned()
                                    .unwrap_or_else(|| spoofed_hint.clone());
                                ui.label(egui::RichText::new("⚠").color(palette.warning))
                                    .on_hover_text(reason);
                            }
                            ui.label(guard.text.clone());
                        });

                        if app.column_visible(1) {
                            row.col(|ui| {
                                ui.label(format_bytes(entry.size));
                            });
                        }
                        if app.column_visible(2) {
                            row.col(|ui| {
                                ui.label(
                                    entry
                                        .packed
                                        .map(format_bytes)
                                        .unwrap_or_else(|| "—".to_owned()),
                                );
                            });
                        }
                        if app.column_visible(3) {
                            row.col(|ui| {
                                ui.label(
                                    entry
                                        .ratio()
                                        .map(|ratio| format!("{ratio:.1}x"))
                                        .unwrap_or_else(|| "—".to_owned()),
                                );
                            });
                        }
                        if app.column_visible(4) {
                            row.col(|ui| {
                                let method = match entry.method {
                                    Method::Unknown(code) if code != 99 => unknown_method.clone(),
                                    _ => entry.method.label().to_owned(),
                                };
                                ui.label(method);
                            });
                        }
                        if app.column_visible(5) {
                            row.col(|ui| {
                                ui.label(crate::ui::format_time(entry.mtime));
                            });
                        }
                        if app.column_visible(6) {
                            row.col(|ui| {
                                let text = entry
                                    .crc32
                                    .map(|crc| format!("{crc:08X}"))
                                    .unwrap_or_else(|| "—".to_owned());
                                let mismatch = app.outcomes.crc_mismatch.contains(&entry.id);
                                let color = if mismatch {
                                    palette.error
                                } else {
                                    palette.text_sub
                                };
                                let response =
                                    ui.label(egui::RichText::new(text).color(color));
                                if mismatch {
                                    response.on_hover_text(&crc_mismatch_hint);
                                }
                            });
                        }
                        row.col(|ui| {
                            if entry.encrypted && lock_icon.is_none() {
                                ui.label(egui::RichText::new(&flag_locked).color(palette.warning));
                            }
                            if guard.suspicious {
                                ui.label(egui::RichText::new(&flag_spoofed).color(palette.error))
                                    .on_hover_text(&spoofed_hint);
                            }
                        });

                        // 整行响应：单击选择、双击预览、右键菜单。
                        // 修饰键在点击发生的同一帧读取，和资源管理器的语义一致。
                        let response = row.response();
                        row_rects.push((index, response.rect));
                        if response.clicked() {
                            let click = if modifiers.shift {
                                RowClick::Range
                            } else if modifiers.command || modifiers.ctrl {
                                RowClick::Toggle
                            } else {
                                RowClick::Plain
                            };
                            row_click = Some((click, index));
                        }
                        if response.secondary_clicked() {
                            row_right_click = Some(index);
                        }
                        if response.double_clicked() {
                            if entry.kind.is_dir() {
                                enter_dir =
                                    Some(entry.display.trim_end_matches(['/', '\\']).to_owned());
                            } else if looks_like_archive(&entry.display) {
                                // 归档条目双击直接钻进内层，不再弹无意义的二进制预览。
                                nested_index = Some(index);
                            } else {
                                preview_index = Some(index);
                            }
                        }

                        // 右键还没落选中时，菜单按“将只选中这一行”来启用项目，
                        // 避免第一帧出现一堆禁用项。
                        let effective = if app.selected.contains(&index) {
                            app.selected.len()
                        } else {
                            1
                        };
                        let single = effective == 1;
                        response.context_menu(|ui| {
                            if single && !entry.kind.is_dir() && ui.button(&preview_label).clicked() {
                                menu_action = Some(MenuAction::Preview);
                                ui.close();
                            }
                            if ui.button(&extract_label).clicked() {
                                menu_action = Some(MenuAction::Extract);
                                ui.close();
                            }
                            // 一键解压到归档所在目录，跳过选择文件夹对话框。
                            if ui.button(&extract_here_label).clicked() {
                                menu_action = Some(MenuAction::ExtractHere);
                                ui.close();
                            }
                            if single && !entry.kind.is_dir() {
                                if looks_like_archive(&entry.display)
                                    && ui.button(&open_nested_label).clicked()
                                {
                                    menu_action = Some(MenuAction::OpenNested);
                                    ui.close();
                                }
                                if ui.button(&open_with_label).clicked() {
                                    menu_action = Some(MenuAction::OpenWith);
                                    ui.close();
                                }
                            }
                            if entry.kind.is_dir() {
                                if ui.button(&enter_folder_label).clicked() {
                                    enter_dir = Some(
                                        entry.display.trim_end_matches(['/', '\\']).to_owned(),
                                    );
                                    ui.close();
                                }
                            } else if let Some((parent, _)) =
                                entry.display.rsplit_once(['/', '\\'])
                                && ui.button(&locate_folder_label).clicked()
                            {
                                enter_dir = Some(parent.to_owned());
                                ui.close();
                            }
                            ui.separator();
                            if single && ui.button(&rename_selected_text).clicked() {
                                menu_action = Some(MenuAction::Rename);
                                ui.close();
                            }
                            if ui.button(&move_selected_text).clicked() {
                                menu_action = Some(MenuAction::Move);
                                ui.close();
                            }
                            if effective >= 2 && ui.button(&batch_rename_text).clicked() {
                                menu_action = Some(MenuAction::BatchRename);
                                ui.close();
                            }
                            if effective >= 2 && ui.button(&regex_rename_text).clicked() {
                                menu_action = Some(MenuAction::RegexRename);
                                ui.close();
                            }
                            if ui.button(&delete_selected_text).clicked() {
                                menu_action = Some(MenuAction::Delete);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button(&copy_name_label).clicked() {
                                let mut targets: Vec<usize> = if app.selected.contains(&index) {
                                    app.selected.iter().copied().collect()
                                } else {
                                    vec![index]
                                };
                                targets.sort_unstable();
                                let text = targets
                                    .iter()
                                    .filter_map(|&target| entries.get(target))
                                    .map(|entry| entry.display.to_string())
                                    .collect::<Vec<_>>()
                                    .join("\r\n");
                                ui.ctx().copy_text(text);
                                ui.close();
                            }
                            if ui.button(&copy_files_label).clicked() {
                                menu_action = Some(MenuAction::CopyFiles);
                                ui.close();
                            }
                            if ui.button(&properties_label).clicked() {
                                menu_action = Some(MenuAction::Properties);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button(&select_all).clicked() {
                                menu_action = Some(MenuAction::SelectAll);
                                ui.close();
                            }
                            if ui.button(&clear_selection).clicked() {
                                menu_action = Some(MenuAction::ClearSelection);
                                ui.close();
                            }
                        });
                    });
                });

            // ---- 橡皮筋框选 ----
            // 在表格区域内按住左键拖出矩形，松开后选中所有与矩形相交的行。
            // egui 在拖拽时不会发出行的 clicked()，所以不会和单击选择冲突。
            let (origin, current, primary_down) = ui.input(|input| {
                (
                    input.pointer.press_origin(),
                    input.pointer.latest_pos(),
                    input.pointer.primary_down(),
                )
            });
            // 显式要求左键仍按下：press_origin 只在释放时才清空，
            // 加上 primary_down 让“拖拽中”的语义不依赖 egui 的内部生命周期。
            if primary_down
                && let (Some(origin), Some(current)) = (origin, current)
            {
                // 只在表格行覆盖的区域内起框，避免框住工具栏/表头。
                let rows_area = row_rects
                    .first()
                    .map(|(_, r)| *r)
                    .unwrap_or(egui::Rect::NOTHING)
                    .union(
                        *row_rects
                            .last()
                            .map(|(_, r)| r)
                            .unwrap_or(&egui::Rect::NOTHING),
                    );
                let drag = egui::Rect::from_two_pos(origin, current);
                let dragging = drag.width().abs() > 4.0 || drag.height().abs() > 4.0;
                if dragging && rows_area.contains(origin) {
                    // 画半透明选框。
                    let painter = ui.painter();
                    painter.rect_filled(
                        drag,
                        egui::CornerRadius::same(1),
                        palette.accent.gamma_multiply(0.25),
                    );
                    painter.rect_stroke(
                        drag,
                        egui::CornerRadius::same(1),
                        egui::Stroke::new(1.5, palette.accent),
                        egui::StrokeKind::Outside,
                    );
                    // 实时选中：相交即选中（Ctrl 按下时改为追加，不清除已有选择）。
                    let append = ui.input(|input| input.modifiers.command || input.modifiers.ctrl);
                    if !append {
                        app.selected.clear();
                    }
                    let mut last_hit = None;
                    for index in rows_in_drag(&row_rects, drag) {
                        app.selected.insert(index);
                        last_hit = Some(index);
                    }
                    // 锚点取最后相交的行，后续 Shift 范围选择从框选末端扩展；
                    // Ctrl 追加时保留原锚点。
                    if (!append || app.last_selected.is_none())
                        && let Some(index) = last_hit
                    {
                        app.last_selected = Some(index);
                    }
                    // 框选进行中，抑制本帧的单击选择。
                    row_click = None;
                }
            }

            if let Some((click, index)) = row_click {
                select_row(&mut app.selected, &mut app.last_selected, &rows, index, click);
            }
            if let Some(index) = row_right_click
                && !app.selected.contains(&index)
            {
                // 右键未选中的行：先把它变成唯一选中项，与资源管理器一致。
                app.selected.clear();
                app.selected.insert(index);
                app.last_selected = Some(index);
            }
            match menu_action {
                Some(MenuAction::Preview) => {
                    if let Some(index) = app.selected.iter().next().copied() {
                        app.preview_entry(index);
                    }
                }
                Some(MenuAction::Extract) => app.begin_extract_dialog(),
                Some(MenuAction::ExtractHere) => {
                    // 归档所在文件夹就是"当前目录"；用 startup 的同一套目标计算逻辑。
                    // 嵌套归档的 archive_path 在临时目录里，解到那里既找不到也会被清扫，
                    // 因此回退到文件浏览器当前目录。
                    let target = app
                        .archive_path
                        .as_deref()
                        .filter(|path| !crate::app::is_nested_temp(path))
                        .map(|path| crate::startup::extract_target(path, false))
                        .unwrap_or_else(|| app.dir.clone());
                    app.begin_extract_to(target);
                }
                Some(MenuAction::OpenNested) => {
                    if let Some(index) = app.selected.iter().next().copied() {
                        app.open_entry(index, EntryOpenIntent::OpenArchive);
                    }
                }
                Some(MenuAction::OpenWith) => {
                    if let Some(index) = app.selected.iter().next().copied() {
                        app.open_entry(index, EntryOpenIntent::ShellOpen);
                    }
                }
                Some(MenuAction::Rename) => relocate_rename = true,
                Some(MenuAction::Move) => relocate_move = true,
                Some(MenuAction::BatchRename) => relocate_batch = true,
                Some(MenuAction::RegexRename) => relocate_regex = true,
                Some(MenuAction::Delete) => delete_selected = true,
                Some(MenuAction::SelectAll) => app.select_all_filtered(),
                Some(MenuAction::ClearSelection) => {
                    app.selected.clear();
                    app.last_selected = None;
                }
                Some(MenuAction::Properties) => app.show_properties = true,
                Some(MenuAction::CopyFiles) => app.copy_selected_to_clipboard(),
                None => {}
            }
            if let Some(dir) = enter_dir {
                app.enter_archive_dir(&dir);
            }
            if let Some(index) = nested_index {
                app.open_entry(index, EntryOpenIntent::OpenArchive);
            }

            // 列宽只在非紧凑布局下持久化；紧凑布局是按窗口宽度算出来的临时值。
            if !compact && measured.len() >= 2 {
                // 可见列 → 8 列规范序：隐藏列沿用当前宽度，下次显示时不跳变。
                let mut canonical = vec![0.0f32; 8];
                let mut cursor = 0usize;
                canonical[0] = measured[cursor];
                cursor += 1;
                for index in 1..=6 {
                    canonical[index] = if app.column_visible(index) {
                        let value = measured[cursor];
                        cursor += 1;
                        value
                    } else {
                        widths[index]
                    };
                }
                canonical[7] = measured[cursor];
                let changed = app.column_widths.as_ref().is_none_or(|old| {
                    old.len() != canonical.len()
                        || old
                            .iter()
                            .zip(canonical.iter())
                            .any(|(a, b)| (a - b).abs() >= 0.5)
                });
                if changed {
                    app.column_widths = Some(canonical);
                    app.touch_settings();
                }
            }

            if let Some(index) = preview_index {
                app.preview_entry(index);
            }
            if preview_selected
                && let Some(index) = app.selected.iter().next().copied()
            {
                app.preview_entry(index);
            }

            if delete_selected {
                app.delete_selected_entries();
            } else if relocate_rename {
                app.begin_relocate(RelocateMode::Rename);
            } else if relocate_move {
                app.begin_relocate(RelocateMode::Move);
            } else if relocate_batch {
                app.begin_relocate(RelocateMode::BatchRename);
            } else if relocate_regex {
                app.begin_relocate(RelocateMode::RegexRename);
            }

            if let Some(key) = header_click {
                if app.sort_key == key {
                    app.sort_asc = !app.sort_asc;
                } else {
                    app.sort_key = key;
                    app.sort_asc = true;
                }
                app.touch_settings();
            }
        });
}

fn sort_header(
    ui: &mut egui::Ui,
    app: &ThzipApp,
    key: SortKey,
    text: &str,
    hint: &str,
    clicked: &mut Option<SortKey>,
) {
    let label = if app.sort_key == key {
        format!("{text} {}", if app.sort_asc { "↑" } else { "↓" })
    } else {
        text.to_owned()
    };
    let response = ui.add(egui::Button::new(egui::RichText::new(label).strong()).frame(false));
    if response.clicked() {
        *clicked = Some(key);
    }
    if app.sort_key == key {
        response.on_hover_text(hint);
    }
}

#[cfg(test)]
mod tests {
    use super::rows_in_drag;
    use eframe::egui;

    fn row(index: usize, y: f32) -> (usize, egui::Rect) {
        (
            index,
            egui::Rect::from_min_max(egui::pos2(0.0, y), egui::pos2(100.0, y + 20.0)),
        )
    }

    #[test]
    fn rubber_band_selects_only_intersecting_rows() {
        let rows = [row(10, 0.0), row(20, 20.0), row(30, 40.0)];
        // 覆盖三行的边缘：相交即选中。
        let drag = egui::Rect::from_min_max(egui::pos2(10.0, 15.0), egui::pos2(50.0, 45.0));
        assert_eq!(rows_in_drag(&rows, drag), vec![10, 20, 30]);
        // 只覆盖第二行。
        let drag = egui::Rect::from_min_max(egui::pos2(10.0, 25.0), egui::pos2(50.0, 35.0));
        assert_eq!(rows_in_drag(&rows, drag), vec![20]);
        // 完全在表格外。
        let drag = egui::Rect::from_min_max(egui::pos2(200.0, 200.0), egui::pos2(300.0, 300.0));
        assert!(rows_in_drag(&rows, drag).is_empty());
    }
}
