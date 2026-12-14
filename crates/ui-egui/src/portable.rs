//! Shared review surface for Export, Share and Home > Send Page.

use crate::{
    backstage::{CopyChoice, CopyScope},
    settings_ui,
    theme::Tokens,
};
use notecraft_store::export::Prepared;
use std::io::{Cursor, Write};
use std::path::PathBuf;

#[derive(Default)]
pub struct Choice {
    pub selection: CopyChoice,
    pub download: bool,
    pub downloaded: bool,
}

pub enum Act {
    Review(PathBuf),
    Cancel,
    ChooseFolder,
    Write,
    Reveal(PathBuf),
}

pub fn show(ui: &mut egui::Ui, choice: &mut Choice, review: Option<&Prepared>, t: &Tokens) -> Vec<Act> {
    egui::ScrollArea::vertical().id_salt("portable-review").auto_shrink([false, false]).show(ui, |ui| contents(ui, choice, review, t)).inner
}

fn contents(ui: &mut egui::Ui, choice: &mut Choice, mut review: Option<&Prepared>, t: &Tokens) -> Vec<Act> {
    let mut acts = Vec::new();
    ui.label(egui::RichText::new(crate::tl_id!("ui.file_share_and_export")).size(22.0).color(t.strong));
    ui.add_space(8.0);
    ui.add(egui::Label::new(egui::RichText::new(crate::tl_id!("ui.portable_export_explanation")).size(13.5).color(t.text)).wrap());
    ui.add_space(12.0);
    if choice.selection.here.is_none() {
        ui.label(egui::RichText::new(crate::tl_id!("ui.portable_open_page")).color(t.muted));
        ui.label(egui::RichText::new(crate::tl_id!("ui.portable_share_fallback")).size(12.0).color(t.muted));
        return acts;
    }
    // The File tab redesign: three numbered steps, done in order.
    settings_ui::step_card(ui, 1, crate::tl_id!("ui.export_step_what"), t, |rows| {
        rows.full(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (scope, label) in [
                (CopyScope::Page, crate::tl_id!("ui.this_page")),
                (CopyScope::Section, crate::tl_id!("ui.this_section")),
                (CopyScope::Notebook, crate::tl_id!("ui.this_notebook")),
            ] {
                if let Some(node) = choice.selection.node(scope) {
                    let title = notecraft_store::tree::read_node(&node).map(|n| n.title).unwrap_or_default();
                    let text = crate::i18n::format_message_id("ui.scope_title", &[("scope", label), ("title", &title)]);
                    if ui.radio(choice.selection.scope == scope, egui::RichText::new(text).size(13.5).color(t.text)).clicked()
                        && choice.selection.scope != scope
                    {
                        choice.selection.scope = scope;
                        choice.selection.result = None;
                        choice.downloaded = false;
                        review = None;
                        acts.push(Act::Cancel);
                    }
                }
            }
            ui.add_space(4.0);
            ui.label(egui::RichText::new(crate::tl_id!("ui.portable_original_formats")).size(12.0).color(t.muted));
        });
    });
    settings_ui::step_card(ui, 2, crate::tl_id!("ui.export_step_where"), t, |rows| {
        rows.full(|ui| {
            if choice.download {
                ui.label(egui::RichText::new(crate::tl_id!("ui.portable_download_destination")).size(13.5).color(t.text));
                return;
            }
            let label = ui.label(egui::RichText::new(crate::tl_id!("ui.portable_destination")).size(13.5).color(t.text));
            // The box as tall as Choose beside it, the two centred on one line.
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let width = (ui.available_width() - 110.0).clamp(40.0, 420.0);
                let field = egui::TextEdit::singleline(&mut choice.selection.folder)
                    .desired_width(width)
                    .min_size(egui::vec2(width, 30.0))
                    .vertical_align(egui::Align::Center);
                ui.add(field).labelled_by(label.id);
                if crate::backstage::destination_button(ui, crate::tl_id!("ui.choose"), t).clicked() {
                    acts.push(Act::ChooseFolder);
                }
            });
            crate::backstage::destination_notice(ui);
            ui.label(egui::RichText::new(crate::tl_id!("ui.portable_no_overwrite")).size(12.0).color(t.muted));
        });
    });
    settings_ui::step_card(ui, 3, crate::tl_id!("ui.export_step_review"), t, |rows| {
        rows.row(Some(crate::tl_id!("ui.export_check_before_writing")), Some(crate::tl_id!("ui.portable_share_fallback")), |ui| {
            // Laid out from the trailing edge, so the last one added is the first read.
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.portable_review"), t).clicked()
                && let Some(node) = choice.selection.node(choice.selection.scope)
            {
                acts.push(Act::Review(node));
            }
            if ui.link(crate::tl_id!("ui.portable_cancel")).clicked() {
                choice.selection.result = None;
                choice.downloaded = false;
                acts.push(Act::Cancel);
            }
        });
        if let Some(review) = review {
            rows.full(|ui| reviewed(ui, choice, review, t, &mut acts));
        }
        if choice.downloaded || choice.selection.result.is_some() {
            rows.full(|ui| {
                if choice.downloaded {
                    ui.label(egui::RichText::new(crate::tl_id!("ui.portable_download_ready")).color(t.text));
                }
                match &choice.selection.result {
                    Some(Ok(path)) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(crate::i18n::format_message_id("ui.portable_saved", &[("path", &path.to_string_lossy())]))
                                    .color(t.text),
                            );
                            if ui.link(crate::tl_id!("ui.open_folder")).clicked() {
                                acts.push(Act::Reveal(path.clone()));
                            }
                        });
                    }
                    Some(Err(error)) => {
                        ui.colored_label(t.warn, error);
                    }
                    None => {}
                }
            });
        }
    });
    acts
}

/// What the reviewed export holds, and the page's one main action: write it.
fn reviewed(ui: &mut egui::Ui, choice: &Choice, review: &Prepared, t: &Tokens, acts: &mut Vec<Act>) {
    ui.label(crate::i18n::format_message_id(
        "ui.portable_review_summary",
        &[
            ("title", &review.title),
            ("pages", &review.pages.to_string()),
            ("files", &review.files.len().to_string()),
            ("bytes", &review.bytes.to_string()),
        ],
    ));
    if !review.dependencies.is_empty() {
        ui.colored_label(t.warn, crate::tl_id!("ui.portable_dependencies"));
        for path in &review.dependencies {
            ui.label(path);
        }
    }
    if !review.warnings.is_empty() {
        ui.colored_label(t.warn, crate::tl_id!("ui.portable_external_links"));
        for link in &review.warnings {
            ui.label(link);
        }
    }
    ui.collapsing(crate::tl_id!("ui.portable_included_files"), |ui| {
        egui::ScrollArea::vertical().id_salt("portable-files").max_height(160.0).show(ui, |ui| {
            for file in &review.files {
                ui.label(file);
            }
        });
    });
    ui.collapsing(crate::tl_id!("ui.portable_page_contents"), |ui| {
        egui::ScrollArea::vertical().id_salt("portable-text").max_height(240.0).show(ui, |ui| {
            for (path, bytes) in review.entries() {
                let format = match path.file_name().and_then(|s| s.to_str()) {
                    Some("index.html") => notecraft_model::PageFormat::Html,
                    Some("index.md") => notecraft_model::PageFormat::Cmgfm,
                    _ => continue,
                };
                if let Ok(text) = std::str::from_utf8(bytes) {
                    ui.strong(path.to_string_lossy());
                    let body = match format {
                        notecraft_model::PageFormat::Html => notecraft_formats::html::inner(text),
                        notecraft_model::PageFormat::Cmgfm => notecraft_formats::frontmatter::split_front(text).1,
                    };
                    let (blocks, _) = notecraft_formats::boxes::read(format, &body);
                    ui.label(notecraft_formats::render::blocks_to_text(&blocks));
                }
            }
        });
    });
    ui.label(egui::RichText::new(crate::tl_id!("ui.portable_review_snapshot")).size(12.0).color(t.muted));
    ui.add_space(6.0);
    let ready = choice.download || !choice.selection.folder.trim().is_empty();
    if ui.add_enabled_ui(ready, |ui| settings_ui::primary_button(ui, crate::tl_id!("ui.portable_write"), t)).inner.clicked() {
        acts.push(Act::Write);
    }
}

/// Download hosts receive the same reviewed files, wrapped in an ordinary ZIP archive.
pub fn archive(prepared: &Prepared) -> std::io::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (path, bytes) in prepared.entries() {
        let name = format!("{}/{}", prepared.notebook_name(), path.to_string_lossy().replace('\\', "/"));
        zip.start_file(name, options).map_err(std::io::Error::other)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish().map_err(std::io::Error::other)?.into_inner())
}
