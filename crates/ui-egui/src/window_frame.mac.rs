//! AppKit window buttons above a full-size egui content view.

pub(super) fn integrate_title_bar(viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
    viewport
        .with_decorations(true)
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false)
        .with_titlebar_buttons_shown(true)
}

pub(super) fn set_integrated_title_bar(ctx: &egui::Context, integrated: bool) {
    eframe::set_macos_title_bar(ctx, integrated);
}
