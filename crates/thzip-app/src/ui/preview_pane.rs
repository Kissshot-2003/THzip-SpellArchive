use eframe::egui;

use crate::app::ThzipApp;
use crate::i18n::TextKey;

/// 归档表右侧常驻预览窗格：恰好选中一个可预览条目时自动加载，
/// 与双击弹窗共用 `preview` 状态（窗格打开时弹窗不再重复显示）。
pub fn show(app: &mut ThzipApp, root: &mut egui::Ui) {
    if !app.preview_pane {
        return;
    }
    let mut selected = app.selected.iter();
    let single = match (selected.next(), selected.next()) {
        (Some(&index), None) => Some(index),
        _ => None,
    };
    match single {
        Some(index)
            if app
                .entries
                .get(index)
                .is_some_and(|entry| !entry.kind.is_dir()) =>
        {
            // 只为「当前预览不是它」且没尝试过的条目提交任务：
            // 目录、二进制等失败结果不会被每帧重试。
            let id = app.entries[index].id;
            let stale = app.preview.as_ref().map(|preview| preview.id) != Some(id);
            if stale && app.preview_attempt != Some(id) {
                app.preview_attempt = Some(id);
                app.preview_entry(index);
            }
        }
        _ => {
            // 没有单选：清掉旧内容，避免展示与选择无关的条目。
            app.preview = None;
            app.preview_attempt = None;
        }
    }

    let palette = app.themes.palette();
    let labels = crate::ui::dialogs::preview_labels(app);
    let title = app.tr.t(TextKey::PreviewPane);
    let hint = app.tr.t(TextKey::PreviewSelectHint);
    let close_label = app.tr.t(TextKey::Close);
    let name = app
        .preview
        .as_ref()
        .map(|preview| preview.name.clone())
        .unwrap_or_default();
    let multiple = app.selected.len() > 1;
    let mut close = false;

    egui::Panel::right("preview_pane")
        .resizable(true)
        .default_size(320.0)
        .min_size(220.0)
        .frame(
            egui::Frame::default()
                .fill(palette.bg_window)
                .inner_margin(egui::Margin::symmetric(12, 12)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(title).size(16.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("×")
                        .on_hover_text(&close_label)
                        .accessible_name(close_label.clone())
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            if !name.is_empty() {
                ui.label(
                    egui::RichText::new(&name)
                        .size(11.0)
                        .color(palette.text_sub),
                )
                .on_hover_text(&name);
            }
            ui.add_space(6.0);
            ui.separator();
            if multiple {
                ui.label(egui::RichText::new(hint.clone()).color(palette.text_sub));
                return;
            }
            match app.preview.as_mut() {
                Some(preview) => {
                    crate::ui::dialogs::preview_body(ui, preview, &palette, &labels);
                }
                None => {
                    ui.label(egui::RichText::new(hint).color(palette.text_sub));
                }
            }
        });

    if close {
        app.preview_pane = false;
        app.preview = None;
        app.preview_attempt = None;
        app.touch_settings();
    }
}
