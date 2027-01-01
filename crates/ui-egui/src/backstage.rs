//! The File screen: what Office calls the backstage. It takes over the window and shows the
//! notebooks with where they live, and the things done to a whole notebook rather than to a
//! page. Anything that needs a service NoteCraft does not have is listed and marked as not
//! built, rather than hidden, so nobody goes looking for it.

use crate::icons::{self, Icon};
use crate::settings_ui;
use crate::theme::Tokens;
use egui::{Align, Align2, Layout, Sense, Ui, vec2};
use notecraft_store::tree::Node;

/// How a page is laid out, as the person likes it (File > Options). Each default is the window's own
/// way, so nothing changes for anyone who leaves these alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagePrefs {
    /// The page column is centred in a wide window. Off, it starts near the window's left edge.
    pub centre_page: bool,
    /// A new page's date box fits its date. Off, it holds twenty empty lines to write on.
    pub fit_date_box: bool,
    /// A box started by a click on the paper shows its edges and handle at once. Off, only the
    /// caret shows until something is written in it.
    pub outline_new_boxes: bool,
    /// A box shows its edges and strip while the pointer or the caret is in it (#832, OneNote's
    /// "Show note containers on pages"). Off, the words sit on the page with nothing drawn round them,
    /// and a new box is not outlined either.
    pub show_containers: bool,
    /// The body font of new text on a new page (#542).
    pub body_font: BodyFont,
    /// The body size of new text on a new page, in points (#542).
    pub body_size: u8,
}

/// The body fonts a new page can use (#542): the bundled Noto Sans, or the interface's own font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyFont {
    NotoSans,
    Interface,
}

impl BodyFont {
    /// The name a setting keeps this font under.
    pub fn key(self) -> &'static str {
        match self {
            BodyFont::NotoSans => "noto-sans",
            BodyFont::Interface => "interface",
        }
    }

    /// The font named by its setting; anything unknown is the default, Noto Sans.
    pub fn from_key(key: &str) -> BodyFont {
        if key.trim() == "interface" { BodyFont::Interface } else { BodyFont::NotoSans }
    }
}

/// The body size range offered on the Options page, in points.
pub const BODY_SIZE_RANGE: std::ops::RangeInclusive<u8> = 10..=24;

impl Default for PagePrefs {
    fn default() -> Self {
        PagePrefs {
            centre_page: false,
            fit_date_box: false,
            outline_new_boxes: true,
            show_containers: true,
            body_font: BodyFont::NotoSans,
            body_size: 14,
        }
    }
}

/// What the File screen asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Leave the File screen.
    Close,
    /// File > Print (issue #168): leave the File screen and open the Print dialog.
    Print,
    NewNotebook,
    /// Show this notebook's folder in the file manager.
    OpenFolder(std::path::PathBuf),
    /// Show the notebooks folder in the file manager.
    OpenNotebooksFolder,
    /// Ask the system for a folder, and work from the notebooks in it.
    ChooseFolder,
    /// Choose a OneNote notebook folder for the native importer.
    ImportNotebookFolder,
    /// Choose one file for the native OneNote importer.
    ImportFile,
    /// Choose an Obsidian vault folder for the Obsidian importer.
    ImportObsidianVault,
    /// Cloud import is intentionally visible but unavailable.
    ImportCloud,
    /// Issue #730: ask the system for a notebook, starting in this cloud folder.
    OpenFromCloud(std::path::PathBuf),
    /// Issue #730: make a new notebook in this cloud folder.
    NewNotebookIn(std::path::PathBuf),
    /// Open a page of this notebook (the first one).
    Open(std::path::PathBuf),
    /// Open a notebook from the recent list.
    OpenRecent(std::path::PathBuf),
    /// Forget a notebook in the known notebooks list without touching its files.
    RemoveRecent(std::path::PathBuf),
    /// Ask for confirmation before deleting a notebook from disk.
    DeleteRecent(std::path::PathBuf, String),
    SetTelemetryLevel(String),
    SetUiLanguage(String),
    /// Draw the whole window at this size, in percent of the system's own scale.
    SetUiScale(u16),
    /// Options > switch tools with the device in hand, on or off (issue #9).
    SetAutoSwitch(bool),
    /// Erase ink with a scratch-out gesture, on or off (issue #569).
    SetScratchOut(bool),
    /// File > Options > Low-latency drawing (issue #949): vertical sync off from the next start.
    SetLowLatency(bool),
    /// Open Customize the Ribbon: the person's own groups of commands (issue #568).
    CustomizeRibbon,
    /// The page layout preferences, as they are now.
    SetPagePrefs(PagePrefs),
    SetDateFormats(notecraft_model::time::StampFormats),
    /// Options > Quick Notes (issue #567): new Quick Notes go into this section, or with `None`
    /// into the Quick Notes notebook NoteCraft keeps for them.
    SetQuickNotesSection(Option<std::path::PathBuf>),
    /// Options > Send to NoteCraft (issue #818): where printouts go. A section is given by its
    /// folder.
    SetPrintTo(crate::send_to::Destination),
    /// Add the Send to NoteCraft printer, or with `false` take it away.
    SetPrinter(bool),
    /// Don't check for updates at start up: the setting is saved, and on by default is off.
    /// Options shows it the positive way round, as Check for updates when NoteCraft starts.
    SetUpdateCheckOff(bool),
    /// Options > General > Theme: light, dark, or the system's, keeping the accent.
    SetThemeMode(crate::theme::ModePref),
    /// Options > General > Accent colour, keeping light, dark or the system's.
    SetAccent(crate::theme::Accent),
    /// Pick the folder NoteCraft keeps new notebooks in, from the next start.
    ChooseNotebooksFolder,
    /// Go back to the default notebooks folder, from the next start.
    UseDefaultNotebooksFolder,
    OpenTelemetryFolder(std::path::PathBuf),
    ClearTelemetry(std::path::PathBuf),
    ExportTelemetry(std::path::PathBuf),
    /// Look for a newer release and install it, through the shared update prompt (issue #253).
    CheckForUpdates,
    /// Open the releases page in the browser, when an update cannot be installed from here.
    OpenReleases,
    ResetPreferences,
    /// Open the dictation setup screen.
    #[cfg(feature = "voice")]
    DictationSetup,
    /// Another page of the File screen: Info, New or Open.
    Page(&'static str),
    /// A side entry that is listed but not built yet.
    NotBuilt(&'static str),
    /// File > Account: keep this name for the pages changed from now on, or with `None` keep
    /// no name (issue #304).
    SetAuthor(Option<String>),
    /// File > Info > Back Up Now (issue #552): back up every notebook into the backup folder.
    BackUpNow,
    /// Save a Copy: ask the system for the folder the copy goes into (issue #301).
    ChooseCopyFolder,
    /// Save a Copy: copy this page, section or notebook into this folder.
    SaveCopy {
        node: std::path::PathBuf,
        folder: std::path::PathBuf,
    },
}

/// File > Account as it is being filled in (issue #304): the name being typed, and the one
/// kept, which every save notes in the page it changed.
#[derive(Clone, Debug, Default)]
pub struct AccountChoice {
    pub typed: String,
    pub kept: Option<String>,
}

/// What File > Save a Copy copies (issue #301).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyScope {
    #[default]
    Page,
    Section,
    Notebook,
}

/// File > Save a Copy as it is being filled in, kept by the window between frames.
#[derive(Clone, Debug, Default)]
pub struct CopyChoice {
    /// The open page, which the scopes are counted from.
    pub here: Option<std::path::PathBuf>,
    pub scope: CopyScope,
    /// The folder the copy goes into, as typed or picked.
    pub folder: String,
    /// Where the last copy went, or why it failed.
    pub result: Option<Result<std::path::PathBuf, String>>,
}

impl CopyChoice {
    /// The page, section and notebook the open page is in, nearest first, that a scope names.
    pub fn node(&self, scope: CopyScope) -> Option<std::path::PathBuf> {
        let here = self.here.as_deref()?;
        let want = match scope {
            CopyScope::Page => return Some(here.to_path_buf()),
            CopyScope::Section => notecraft_model::NodeKind::Section,
            CopyScope::Notebook => notecraft_model::NodeKind::Notebook,
        };
        here.ancestors().find(|p| notecraft_store::tree::read_node(p).is_some_and(|n| n.kind == want)).map(std::path::Path::to_path_buf)
    }
}

/// The entries down the left side, in the order the Office apps use. The flag says whether
/// it works.
pub const SIDE: [(&str, bool); 9] = [
    ("Info", true),
    ("New", true),
    ("Open", true),
    ("Save a Copy", true),
    ("Print", true),
    // Share and Export were one page under two names; they are one entry (the File tab redesign).
    ("Export", true),
    ("Account", true),
    ("Options", true),
    ("About", true),
];

/// Where NoteCraft comes from. Named once, here, so there is one place to change it.
pub const REPOSITORY: &str = "https://github.com/AlienTechSoftware/notecraft";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The newest published release. Every nightly build has a version number of its own, so the
/// version on this page tells whether a build is behind.
pub const LATEST_RELEASE: &str = "https://github.com/AlienTechSoftware/notecraft/releases/latest";

/// The running version, and the button that updates NoteCraft (issue #253), as a card. Nothing
/// is sent until it is pressed; pressing it opens the shared update prompt (`crate::update_prompt`).
fn version_and_updates(ui: &mut Ui, update: &crate::update::Status, t: &Tokens, acts: &mut Vec<Act>) {
    use crate::update::Status;
    settings_ui::card(ui, crate::tl_id!("ui.version_and_updates"), t, |rows| {
        let running = crate::i18n::format_message_id("ui.you_are_running_version", &[("version", VERSION)]);
        rows.row(None, Some(&running), |ui| {
            if ui.add_enabled(!update.busy(), settings_ui::secondary(crate::tl_id!("ui.check_for_updates"), t)).clicked() {
                acts.push(Act::CheckForUpdates);
            }
        });
        rows.full(|ui| {
            let (line, error) = update_line(update);
            ui.add(egui::Label::new(egui::RichText::new(line).size(12.0).color(if error { t.warn } else { t.muted })).wrap());
            if matches!(update, Status::Manual { .. } | Status::Failed(_)) && ui.link(crate::tl_id!("ui.open_the_releases_page")).clicked() {
                acts.push(Act::OpenReleases);
            }
        });
    });
}

/// Options > Quick Notes (issue #567): where new Quick Notes go, and where they can go.
#[derive(Clone, Debug, Default)]
pub struct QuickNotes {
    /// The section chosen, or `None` for the Quick Notes notebook kept for them.
    pub chosen: Option<std::path::PathBuf>,
    /// Where the chosen section is, as "Notebook > Section"; empty for the default.
    pub chosen_place: String,
    /// The setting names a place that is not a section any more.
    pub broken: bool,
    /// Every section that can take them: its folder, and where it is.
    pub sections: Vec<(std::path::PathBuf, String)>,
}

/// Options > Send to NoteCraft (issue #818): where printouts go, where they can go, and the folder
/// a document is printed into.
#[derive(Clone, Debug)]
pub struct SendTo {
    pub destination: crate::send_to::Destination,
    /// The resolved path, distinct even when two sections have the same label.
    pub chosen_section: Option<std::path::PathBuf>,
    /// Where the chosen default section is, as "Notebook > Section".
    pub chosen_place: String,
    /// The setting names a section that is not there any more.
    pub broken: bool,
    /// Every section that can be the default location: its folder, and where it is.
    pub sections: Vec<(std::path::PathBuf, String)>,
    /// The print folder.
    pub folder: std::path::PathBuf,
    /// Whether this build can print to NoteCraft at all.
    pub available: bool,
    /// The Send to NoteCraft printer, and what it is on this system.
    pub printer: crate::send_to::PrinterState,
    pub printer_kind: crate::send_to::PrinterKind,
}

impl Default for SendTo {
    fn default() -> Self {
        SendTo {
            destination: crate::send_to::Destination::Ask,
            chosen_section: None,
            chosen_place: String::new(),
            broken: false,
            sections: Vec::new(),
            folder: std::path::PathBuf::new(),
            available: false,
            printer: crate::send_to::PrinterState::Unknown,
            printer_kind: crate::send_to::PrinterKind::None,
        }
    }
}

fn scroll_regions_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("file-scroll-regions", ctx.viewport_id()))
}

/// Whether File drew a scroll area at this point on the previous frame.
pub(crate) fn scrolls_at(ctx: &egui::Context, at: egui::Pos2) -> bool {
    let id = scroll_regions_id(ctx);
    ctx.data(|data| data.get_temp::<[egui::Rect; 2]>(id)).is_some_and(|areas| areas.iter().any(|area| area.contains(at)))
}

/// Draws the File screen over the whole window. Returns what the user asked for.
pub fn show(
    ui: &mut Ui,
    notebooks: &[Node],
    recent: &[Node],
    notebooks_folder: &str,
    cloud: &[notecraft_store::cloud::CloudFolder],
    page: &str,
    show_path: &dyn Fn(&std::path::Path) -> String,
    telemetry_root: &std::path::Path,
    telemetry_level: &str,
    session_id: Option<&str>,
    ui_language: &str,
    languages: &[crate::i18n::LanguageChoice],
    ui_scale: u16,
    auto_switch: bool,
    scratch_out: bool,
    low_latency: bool,
    page_prefs: PagePrefs,
    quick_notes: &QuickNotes,
    send_to: &SendTo,
    update_check_off: bool,
    update: &crate::update::Status,
    theme: (crate::theme::ModePref, crate::theme::Accent),
    copy: &mut CopyChoice,
    account: &mut AccountChoice,
    export: &mut crate::portable::Choice,
    review: Option<&notecraft_store::export::Prepared>,
    export_acts: &mut Vec<crate::portable::Act>,
    backups: &mut crate::backups::Choice,
    backup_acts: &mut Vec<crate::backups::Act>,
    t: &Tokens,
) -> Vec<Act> {
    let mut acts = Vec::new();
    let mut scroll_regions = [egui::Rect::NOTHING; 2];
    egui::Frame::NONE.fill(t.panel).show(ui, |ui| {
        let narrow = ui.available_width() < 540.0;
        if narrow {
            ui.horizontal_wrapped(|ui| {
                if ui.button(crate::tl_id!("ui.back_to_the_notebook")).clicked() {
                    acts.push(Act::Close);
                }
                if page != "Options" && ui.button(crate::tl_id!("ui.options")).clicked() {
                    acts.push(Act::Page("Options"));
                }
                let pages = egui::ComboBox::from_id_salt("file-sections-narrow").selected_text(side_name(page)).show_ui(ui, |ui| {
                    for (name, built) in SIDE {
                        if ui.selectable_label(name == page, side_name(name)).clicked() {
                            acts.push(if name == "Print" {
                                Act::Print
                            } else if built {
                                Act::Page(name)
                            } else {
                                Act::NotBuilt(name)
                            });
                        }
                    }
                });
                settings_ui::name(&pages.response, crate::tl_id!("ui.file"));
            });
        }
        ui.horizontal_top(|ui| {
            if !narrow {
                scroll_regions[0] = egui::ScrollArea::vertical()
                    .id_salt("file-sections")
                    .auto_shrink([true, false])
                    .show(ui, |ui| {
                        side_bar(ui, page, t, &mut acts);
                    })
                    .inner_rect;
                ui.add_space(14.0);
            }
            let render_page = |ui: &mut Ui| {
                // Options has its list of categories beside its 720 point column.
                let widest = if page == "Options" { 720.0 + OPTIONS_LIST_ROOM } else { 760.0 };
                ui.set_max_width(ui.available_width().min(widest));
                ui.add_space(10.0);
                match page {
                    "New" => new_page(ui, notebooks_folder, cloud, show_path, t, &mut acts),
                    "Open" => open_page(ui, recent, notebooks_folder, cloud, show_path, t, &mut acts),
                    "Save a Copy" => save_copy_page(ui, copy, show_path, t, &mut acts),
                    "Account" => account_page(ui, account, t, &mut acts),
                    "Share" | "Export" => {
                        *export_acts = crate::portable::show(ui, export, review, t);
                    }
                    "Backups" => {
                        *backup_acts = crate::backups::show(ui, backups, show_path, t);
                    }
                    "About" => about_page(ui, telemetry_root, session_id, update, t, &mut acts),
                    "Options" => options_page(
                        ui,
                        telemetry_root,
                        show_path,
                        notebooks_folder,
                        telemetry_level,
                        session_id,
                        ui_language,
                        languages,
                        ui_scale,
                        auto_switch,
                        scratch_out,
                        low_latency,
                        page_prefs,
                        quick_notes,
                        send_to,
                        update_check_off,
                        update,
                        theme,
                        t,
                        &mut acts,
                    ),
                    _ => info_page(ui, notebooks, notebooks_folder, cloud, show_path, t, &mut acts),
                }
            };
            if !matches!(page, "Share" | "Export") {
                scroll_regions[1] = egui::ScrollArea::vertical()
                    .id_salt(("file-content", page))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical(render_page);
                    })
                    .inner_rect;
            } else {
                // Share and Export manage their own scroll area inside this column.
                scroll_regions[1] = ui.available_rect_before_wrap().intersect(ui.clip_rect());
                ui.vertical(render_page);
            }
        });
    });
    let id = scroll_regions_id(ui.ctx());
    ui.data_mut(|data| data.insert_temp(id, scroll_regions));
    acts
}

/// A side bar entry's name in the interface's language. The entries are kept by their English
/// names, which is what the rest of the app asks for.
fn side_name(name: &str) -> &str {
    match name {
        "Info" => crate::tl_id!("ui.file_info"),
        "Share" | "Export" => crate::tl_id!("ui.file_share_and_export"),
        "About" => crate::tl_id!("ui.file_about"),
        _ => crate::tl!(name),
    }
}

/// Keep the complete explanation outside the non-wrapping folder and button row.
pub(crate) fn destination_notice(ui: &mut Ui) {
    if !crate::filepicker::available() {
        ui.add(egui::Label::new(crate::tl_id!("ui.android_no_file_picker")).wrap());
    }
}

pub(crate) fn destination_button(ui: &mut Ui, label: &str, t: &Tokens) -> egui::Response {
    if crate::filepicker::available() { settings_ui::secondary_button(ui, label, t) } else { ui.add_enabled(false, settings_ui::secondary(label, t)) }
}

fn side_bar(ui: &mut Ui, page: &str, t: &Tokens, acts: &mut Vec<Act>) {
    let width = (ui.available_width() * 0.22).clamp(94.0, 170.0);
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.add_space(8.0);
        if ui.add(egui::Button::new(crate::tl_id!("ui.back_to_the_notebook")).wrap()).clicked() {
            acts.push(Act::Close);
        }
        ui.add_space(8.0);
        for (name, built) in SIDE {
            // Three groups: notebooks, what is open, and the app.
            if matches!(name, "Save a Copy" | "Account") {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
            }
            // File > Info > Open Backups is a page of Info, as it is in OneNote.
            let selected = name == page || (name == "Info" && page == "Backups") || (name == "Export" && page == "Share");
            let note = (!built).then(|| crate::tl_id!("ui.not_built_2"));
            let resp = settings_ui::nav_item(ui, side_name(name), selected, !built, note, t);
            if resp.clicked() {
                acts.push(if name == "Print" {
                    Act::Print
                } else if built {
                    Act::Page(name)
                } else {
                    Act::NotBuilt(name)
                });
            }
        }
    });
}

/// File > Save a Copy (issue #301): a page, its section or its notebook copied, with its files
/// and ink, into a folder of the user's choosing, as content of its own. The original stays open.
/// In the File tab redesign it is two cards, What to copy and Copy into this folder, then the
/// page's one main action, Save the copy, which waits for a folder.
fn save_copy_page(ui: &mut Ui, copy: &mut CopyChoice, show_path: &dyn Fn(&std::path::Path) -> String, t: &Tokens, acts: &mut Vec<Act>) {
    heading(ui, crate::tl_id!("ui.save_a_copy"), t);
    if copy.here.is_none() {
        ui.label(egui::RichText::new(crate::tl_id!("ui.open_a_page_first_save_a_copy_copies_it_its_section_or_its_notebook")).color(t.muted));
        return;
    }
    settings_ui::card(ui, crate::tl_id!("ui.what_to_copy"), t, |rows| {
        rows.full(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (scope, label) in [
                (CopyScope::Page, crate::tl_id!("ui.this_page")),
                (CopyScope::Section, crate::tl_id!("ui.this_section")),
                (CopyScope::Notebook, crate::tl_id!("ui.this_notebook")),
            ] {
                let Some(node) = copy.node(scope) else { continue };
                let title = notecraft_store::tree::read_node(&node).map(|n| n.title).unwrap_or_default();
                let text = crate::i18n::format_message_id("ui.scope_title", &[("scope", label), ("title", &title)]);
                if ui.radio(copy.scope == scope, egui::RichText::new(text).size(13.5).color(t.text)).clicked() {
                    copy.scope = scope;
                }
            }
        });
    });
    settings_ui::card(ui, crate::tl_id!("ui.copy_into_this_folder"), t, |rows| {
        rows.full(|ui| {
            let name = ui.label(egui::RichText::new(crate::tl_id!("ui.folder")).size(13.5).color(t.text));
            // The box as tall as Choose beside it, the two centred on one line.
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let width = (ui.available_width() - 110.0).clamp(40.0, 420.0);
                let field =
                    egui::TextEdit::singleline(&mut copy.folder).desired_width(width).min_size(vec2(width, 30.0)).vertical_align(Align::Center);
                ui.add(field).labelled_by(name.id);
                if destination_button(ui, crate::tl_id!("ui.choose"), t).clicked() {
                    acts.push(Act::ChooseCopyFolder);
                }
            });
            destination_notice(ui);
            ui.label(
                egui::RichText::new(crate::tl_id!(
                    "ui.the_copy_is_a_folder_of_its_own_with_the_files_and_ink_but_not_the_saved_versions_the_original_stays_open"
                ))
                .size(12.0)
                .color(t.muted),
            );
        });
    });
    let folder = copy.folder.trim();
    let node = copy.node(copy.scope);
    let ready = !folder.is_empty() && node.is_some();
    // The page's one main action; it waits for a folder to copy into.
    let save = ui.add_enabled_ui(ready, |ui| settings_ui::primary_button(ui, crate::tl_id!("ui.save_the_copy"), t)).inner;
    if save.clicked()
        && let Some(node) = node
    {
        acts.push(Act::SaveCopy { node, folder: std::path::PathBuf::from(folder) });
    }
    ui.add_space(8.0);
    match &copy.result {
        Some(Ok(at)) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(crate::i18n::format_message_id("ui.saved_a_copy_in_path", &[("path", &show_path(at))])).color(t.text));
                if ui.link(crate::tl_id!("ui.open_folder")).clicked() {
                    acts.push(Act::OpenFolder(at.clone()));
                }
            });
        }
        Some(Err(why)) => {
            ui.colored_label(t.warn, crate::i18n::format_message_id("ui.could_not_save_the_copy_why", &[("why", why)]));
        }
        None => {}
    }
}

// i18n-ui-text: text
fn heading(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.label(egui::RichText::new(crate::tl!(text)).size(22.0).color(t.strong));
    ui.add_space(8.0);
}

/// The name a cloud folder goes by on a button: the provider's, and the account folder's when
/// it says more, such as `OneDrive (OneDrive - Contoso)`.
pub fn cloud_name(folder: &notecraft_store::cloud::CloudFolder) -> String {
    let name = folder.provider.name();
    if folder.label == name { name.to_string() } else { format!("{name} ({})", folder.label) }
}

/// Issue #730: the cloud folders found on this computer, as a Cloud storage card (the File tab
/// redesign): one row for each folder, its name and path on the leading side and a button that
/// does `act` on the trailing side.
fn cloud_card(
    ui: &mut Ui,
    cloud: &[notecraft_store::cloud::CloudFolder],
    button_id: &str,
    act: fn(std::path::PathBuf) -> Act,
    show_path: &dyn Fn(&std::path::Path) -> String,
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    settings_ui::card(ui, crate::tl_id!("ui.cloud_storage"), t, |rows| {
        rows.full(|ui| ui.label(egui::RichText::new(crate::tl_id!("ui.cloud_storage_explainer")).size(12.0).color(t.muted)));
        if cloud.is_empty() {
            rows.full(|ui| ui.label(egui::RichText::new(crate::tl_id!("ui.no_cloud_folder_found")).size(12.0).color(t.text)));
            return;
        }
        for folder in cloud {
            let (name, path) = (cloud_name(folder), show_path(&folder.path));
            // The button's words hold the folder's name, which can be long: under the name and
            // path, wrapped, when it does not fit beside them.
            let label = crate::i18n::format_message_id(button_id, &[("name", &name)]);
            let need = settings_ui::button_width(rows.ui, &label);
            rows.row_fitting(Some(&name), Some(&path), need, |ui| {
                let button = ui.add(settings_ui::secondary(&label, t).wrap()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if button.on_hover_text(&path).clicked() {
                    acts.push(act(folder.path.clone()));
                }
            });
        }
    });
}

fn info_page(
    ui: &mut Ui,
    notebooks: &[Node],
    folder: &str,
    cloud: &[notecraft_store::cloud::CloudFolder],
    show_path: &dyn Fn(&std::path::Path) -> String,
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    heading(ui, crate::tl_id!("ui.notebook_information"), t);
    if notebooks.is_empty() {
        ui.label(egui::RichText::new(crate::tl_id!("ui.there_are_no_notebooks_yet_new_starts_one")).color(t.muted));
    }
    for n in notebooks {
        // The File tab redesign: each notebook is a card, with its cover, its name and where it
        // is kept. Open is the card's action: filled when it is the page's only one, outlined
        // when each of several notebooks has its own. Open folder is a link beside it.
        ui.push_id(&n.path, |ui| {
            settings_ui::plain_card(ui, t, |ui| {
                ui.horizontal_top(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 34.0), Sense::hover());
                    let painter = ui.painter_at(rect);
                    let color = n
                        .info
                        .color
                        .map(|c| {
                            let (r, g, b) = c.rgb(t.panel.r() < 128);
                            egui::Color32::from_rgb(r, g, b)
                        })
                        .unwrap_or(t.notebook);
                    icons::paint(&painter, rect, Icon::Notebook, color);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        let path = show_path(&n.path);
                        ui.add(egui::Label::new(egui::RichText::new(&n.info.title).size(16.0).color(t.strong)).wrap());
                        let kept = match notecraft_store::cloud::containing(cloud, &n.path) {
                            Some(c) => crate::i18n::format_message_id("ui.stored_in_name", &[("name", &cloud_name(c))]),
                            None => crate::tl_id!("ui.local_notebook").to_string(),
                        };
                        notebook_location(ui, &path, &kept, t);
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            let action = crate::i18n::format_message_id("ui.open_name", &[("name", &n.info.title)]);
                            let button = if notebooks.len() == 1 { settings_ui::primary(&action, t) } else { settings_ui::secondary(&action, t) };
                            let open = ui.add(button.wrap()).on_hover_text(&path);
                            if notebooks.iter().any(|other| other.path != n.path && other.info.title == n.info.title) {
                                open.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{action}, {path}")));
                            }
                            if open.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                acts.push(Act::Open(n.path.clone()));
                            }
                            ui.add_space(12.0);
                            if !cfg!(target_arch = "wasm32") && ui.link(crate::tl_id!("ui.open_folder")).on_hover_text(&path).clicked() {
                                acts.push(Act::OpenFolder(n.path.clone()));
                            }
                        });
                    });
                });
            });
        });
    }
    if !cfg!(target_arch = "wasm32") {
        backups_block(ui, !notebooks.is_empty(), t, acts);
    }
    let location = crate::i18n::format_message_id("ui.notebooks_folder_current", &[("folder", folder)]);
    ui.label(egui::RichText::new(location).size(12.0).color(t.muted));
    ui.label(egui::RichText::new(crate::tl_id!("ui.cloud_notebooks_info")).size(12.0).color(t.muted));
}

/// Keep the path and storage label side by side where they fit. On narrow views the path
/// still has a tooltip, and a long cloud-account label can wrap below it.
fn notebook_location(ui: &mut Ui, path: &str, kept: &str, t: &Tokens) {
    let path_label = || egui::Label::new(egui::RichText::new(path).size(12.0).color(t.muted)).truncate();
    let location_label = || egui::Label::new(egui::RichText::new(kept).size(12.0).color(t.muted));
    let kept_width = ui.painter().layout_no_wrap(kept.to_owned(), egui::FontId::proportional(12.0), t.muted).size().x;
    let room = ui.available_width() - kept_width - ui.spacing().item_spacing.x - 4.0;
    if room >= 40.0 {
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(room, 18.0), |ui| {
                ui.add(path_label()).on_hover_text(path);
            });
            ui.add(location_label());
        });
    } else {
        ui.add(path_label()).on_hover_text(path);
        ui.add(location_label().wrap());
    }
}

/// File > Info's Backups (issue #552): Back Up Now, and Open Backups to see and restore them.
/// Open Backups is there with no notebook open too: a backup can bring a lost one back.
fn backups_block(ui: &mut Ui, has_notebooks: bool, t: &Tokens, acts: &mut Vec<Act>) {
    settings_ui::card(ui, crate::tl_id!("ui.backups"), t, |rows| {
        rows.row(None, Some(crate::tl_id!("ui.backups_info_explainer")), |ui| {
            // Laid out from the trailing edge, so the last one added is the first read.
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.open_backups"), t).clicked() {
                acts.push(Act::Page("Backups"));
            }
            let now = settings_ui::secondary(crate::tl_id!("ui.back_up_now"), t);
            if ui.add_enabled(has_notebooks && !crate::backups::running(), now).clicked() {
                acts.push(Act::BackUpNow);
            }
        });
    });
}

fn new_page(
    ui: &mut Ui,
    folder: &str,
    cloud: &[notecraft_store::cloud::CloudFolder],
    show_path: &dyn Fn(&std::path::Path) -> String,
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    heading(ui, crate::tl_id!("ui.new_notebook"), t);
    // The page's one main action, beside what it makes (the File tab redesign).
    settings_ui::plain_card(ui, t, |ui| {
        let explanation = crate::i18n::format_message_id("ui.a_new_notebook_is_a_folder_in_folder_with_one_sectio_7208ff46e4", &[("folder", folder)]);
        settings_ui::beside(
            ui,
            |ui| {
                ui.add(egui::Label::new(egui::RichText::new(explanation).size(13.5).color(t.text)).wrap());
            },
            |ui| {
                if settings_ui::primary_button(ui, crate::tl_id!("ui.new_notebook"), t).clicked() {
                    acts.push(Act::NewNotebook);
                }
            },
        );
    });
    // Android and the browser have no cloud folders to find (see File > Open).
    if !cfg!(any(target_arch = "wasm32", target_os = "android")) {
        cloud_card(ui, cloud, "ui.new_notebook_in_name", Act::NewNotebookIn, show_path, t, acts);
    }
}

fn open_page(
    ui: &mut Ui,
    recent: &[Node],
    folder: &str,
    cloud: &[notecraft_store::cloud::CloudFolder],
    show_path: &dyn Fn(&std::path::Path) -> String,
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    heading(ui, crate::tl_id!("ui.open_a_notebook"), t);
    ui.horizontal_wrapped(|ui| {
        // The page's one main action (the File tab redesign); the other is outlined.
        if settings_ui::primary_button(ui, crate::tl_id!("ui.browse_for_a_notebook"), t).clicked() {
            acts.push(Act::ChooseFolder);
        }
        if settings_ui::secondary_button(ui, crate::tl_id!("ui.show_notebooks_folder"), t).clicked() {
            acts.push(Act::OpenNotebooksFolder);
        }
    });
    ui.add_space(16.0);
    ui.label(egui::RichText::new(crate::tl_id!("ui.recently_opened")).size(16.0).color(t.strong));
    ui.add_space(8.0);
    if recent.is_empty() {
        ui.label(egui::RichText::new(crate::tl_id!("ui.notebooks_you_open_will_appear_here")).size(13.0).color(t.muted));
        ui.add_space(12.0);
    }
    for notebook in recent {
        recent_card(ui, notebook, show_path, t, acts);
    }
    if !recent.is_empty() {
        let hint = crate::i18n::format_message_id("ui.browse_notebooks_in_folder_or_choose_another_folder", &[("folder", folder)]);
        ui.label(egui::RichText::new(hint).size(12.0).color(t.muted));
        ui.add_space(16.0);
    }
    if !cfg!(any(target_arch = "wasm32", target_os = "android")) {
        cloud_card(ui, cloud, "ui.open_from_name", Act::OpenFromCloud, show_path, t, acts);
    }
    settings_ui::card(ui, crate::tl_id!("ui.import_title"), t, |rows| {
        rows.full(|ui| {
            ui.label(crate::i18n::format_message_id("ui.new_notebook_goes_in_folder", &[("folder", folder)]));
        });
        rows.row(Some(crate::tl_id!("ui.import_notebook_folder")), Some(crate::tl_id!("ui.choose_a_onenote_notebook_folder")), |ui| {
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.import_notebook_folder_ellipsis"), t).clicked() {
                acts.push(Act::ImportNotebookFolder);
            }
        });
        rows.row(Some(crate::tl_id!("ui.import_file")), Some("OneNote (.one, .onetoc2, .onepkg)"), |ui| {
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.import_file_ellipsis"), t).clicked() {
                acts.push(Act::ImportFile);
            }
        });
        rows.row(Some(crate::tl_id!("ui.import_obsidian_vault")), None, |ui| {
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.import_obsidian_vault_ellipsis"), t).clicked() {
                acts.push(Act::ImportObsidianVault);
            }
        });
        // Not built: shown, disabled, with the reason in words (the File tab redesign).
        rows.row(Some(crate::tl_id!("ui.import_from_the_cloud")), Some(crate::tl_id!("ui.cloud_import_is_not_implemented_yet")), |ui| {
            ui.add_enabled(false, settings_ui::secondary(crate::tl_id!("ui.not_built_yet"), t));
        });
    });
}

/// One recently opened notebook on File > Open: a card that opens it on a click, with its
/// cover, name and path, a chevron, and its row menu (Remove from list, Delete notebook).
fn recent_card(ui: &mut Ui, notebook: &Node, show_path: &dyn Fn(&std::path::Path) -> String, t: &Tokens, acts: &mut Vec<Act>) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 64.0), Sense::click());
    let background = if response.hovered() { t.row_hover } else { t.editor };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, background);
    painter.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, t.container_border), egui::StrokeKind::Inside);
    let cover = egui::Rect::from_center_size(egui::pos2(rect.left() + 30.0, rect.center().y), vec2(28.0, 34.0));
    let color = notebook
        .info
        .color
        .map(|c| {
            let (r, g, b) = c.rgb(t.panel.r() < 128);
            egui::Color32::from_rgb(r, g, b)
        })
        .unwrap_or(t.notebook);
    icons::paint(&painter, cover, Icon::Notebook, color);
    let text_left = cover.right() + 14.0;
    let text_w = (rect.right() - 44.0 - text_left).max(20.0);
    let name = painter.layout(notebook.info.title.clone(), egui::FontId::proportional(16.0), t.strong, f32::INFINITY);
    let path = painter.layout(show_path(&notebook.path), egui::FontId::proportional(12.0), t.muted, f32::INFINITY);
    let text = painter.with_clip_rect(egui::Rect::from_min_max(egui::pos2(text_left, rect.top()), egui::pos2(text_left + text_w, rect.bottom())));
    text.galley(egui::pos2(text_left, rect.center().y - name.size().y), name, t.strong);
    text.galley(egui::pos2(text_left, rect.center().y + 2.0), path, t.muted);
    painter.text(egui::pos2(rect.right() - 22.0, rect.center().y), Align2::CENTER_CENTER, "\u{203a}", egui::FontId::proportional(24.0), t.link);
    if response.has_focus() {
        painter.rect_stroke(rect, 8.0, egui::Stroke::new(2.0, t.strong), egui::StrokeKind::Inside);
    }
    let name = notebook.info.title.clone();
    let accessible_name = crate::i18n::format_message_id("ui.open_name", &[("name", &name)]);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, accessible_name.clone()));
    let path = notebook.path.clone();
    crate::floating::row_menu(&response, |ui| {
        if crate::floating::menu_row(ui, None, crate::tl_id!("ui.remove_from_list"), t).clicked() {
            acts.push(Act::RemoveRecent(path.clone()));
            ui.close();
        }
        crate::floating::menu_separator(ui, t);
        if crate::floating::menu_row_danger(ui, None, crate::tl_id!("ui.delete_notebook_2"), t).clicked() {
            acts.push(Act::DeleteRecent(path.clone(), name.clone()));
            ui.close();
        }
    });
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        acts.push(Act::OpenRecent(notebook.path.clone()));
    }
    ui.add_space(8.0);
}

/// About: what this is, which version, and where the code lives.
/// File > Account (issue #304). NoteCraft has no online accounts: there is nothing to sign in
/// to, and nothing a local notebook needs one for. The page says so plainly, and keeps the one
/// thing about the person that is useful here: the name their changes are marked with, for
/// History > Find by Author (issue #292).
fn account_page(ui: &mut Ui, account: &mut AccountChoice, t: &Tokens, acts: &mut Vec<Act>) {
    heading(ui, crate::tl_id!("ui.account"), t);

    ui.label(egui::RichText::new(crate::tl_id!("ui.account_no_account_needed")).size(12.5).color(t.text));
    ui.add_space(4.0);

    ui.add_space(16.0);
    settings_ui::card(ui, crate::tl_id!("ui.your_name_on_your_changes"), t, |rows| {
        rows.full(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.your_name_on_your_changes_hint")).size(12.0).color(t.muted));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let name = ui.label(crate::tl_id!("ui.your_name"));
                ui.add(
                    egui::TextEdit::singleline(&mut account.typed)
                        .desired_width(ui.available_width().clamp(40.0, 260.0))
                        .char_limit(notecraft_store::authors::MAX_NAME),
                )
                .labelled_by(name.id);
                let tidy = notecraft_store::authors::clean(&account.typed);
                let changed = tidy != account.kept;
                if ui.add_enabled(tidy.is_some() && changed, settings_ui::secondary(crate::tl_id!("ui.keep_this_name"), t)).clicked() {
                    acts.push(Act::SetAuthor(tidy));
                }
                if ui.add_enabled(account.kept.is_some(), egui::Button::new(crate::tl_id!("ui.keep_no_name")).frame(false)).clicked() {
                    acts.push(Act::SetAuthor(None));
                }
            });
            ui.add_space(4.0);
            let now = match &account.kept {
                Some(name) => crate::i18n::format_message_id("ui.your_changes_are_marked_name", &[("name", name)]),
                None => crate::tl_id!("ui.your_changes_are_marked_with_no_name").to_string(),
            };
            ui.label(egui::RichText::new(now).size(12.0).color(t.text));
        });
    });
}

fn about_page(
    ui: &mut Ui,
    telemetry_root: &std::path::Path,
    session_id: Option<&str>,
    update: &crate::update::Status,
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    heading(ui, crate::tl_id!("ui.about_notecraft"), t);
    ui.horizontal_top(|ui| {
        ui.add(egui::Image::from_bytes("bytes://notecraft-logo", crate::LOGO_PNG).fit_to_exact_size(vec2(64.0, 64.0)));
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.notecraft")).size(18.0).color(t.accent));
            let version = crate::i18n::format_message_id("ui.version_version_alpha", &[("version", VERSION)]);
            ui.label(egui::RichText::new(version).size(12.0).color(t.muted));
            ui.label(
                egui::RichText::new(crate::tl_id!("ui.note_taking_and_organization_in_pure_rust_your_notes_49e8095e25")).size(13.5).color(t.text),
            );
        });
    });
    ui.add_space(16.0);
    version_and_updates(ui, update, t, acts);
    settings_ui::card(ui, crate::tl_id!("ui.code_and_licence"), t, |rows| {
        rows.row(
            Some(crate::tl_id!("ui.the_code")),
            Some(crate::tl_id!("ui.issues_the_roadmap_and_the_documentation_are_all_the_2beb6e100f")),
            |ui| {
                ui.hyperlink_to(REPOSITORY, REPOSITORY);
            },
        );
        // The licence takes the card's width: the font licence it holds opens under it.
        rows.full(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.licence")).size(13.5).color(t.text));
            ui.add_space(2.0);
            let terms = crate::tl_id!("ui.mit_or_apache_2_0_at_your_option_the_koala_artwork_i_2ad8f523c0");
            ui.add(egui::Label::new(egui::RichText::new(terms).size(12.0).color(t.muted)).wrap());
            // Keep the embedded font licence readable in Web and Android builds, which do not ship the desktop NOTICE file.
            let ubuntu_licence = format!("Ubuntu ({})", crate::tl_id!("ui.licence"));
            egui::CollapsingHeader::new(ubuntu_licence).id_salt("ubuntu-font-licence").show(ui, |ui| {
                // i18n-exempt: the font's copyright notice, quoted as its licence gives it.
                ui.label("Copyright © 2010, 2011 Canonical Ltd.");
                let licence = include_str!("../../../assets/fonts/UFL-Ubuntu.txt");
                ui.add(egui::Label::new(egui::RichText::new(licence).size(11.5).color(t.text)).wrap());
            });
        });
        rows.row(
            Some(crate::tl_id!("ui.built_with")),
            Some(crate::tl_id!("ui.the_window_drawn_on_the_gpu_the_icons_are_drawn_in_c_27f197a70f")),
            |ui| {
                ui.hyperlink_to(crate::tl_id!("ui.egui_and_eframe"), "https://github.com/emilk/egui");
            },
        );
    });
    settings_ui::card(ui, crate::tl_id!("ui.local_diagnostics"), t, |rows| {
        rows.full(|ui| {
            ui.label(
                egui::RichText::new(crate::tl_id!("ui.logs_and_telemetry_stay_on_this_device_notecraft_doe_87b8387dee")).size(12.0).color(t.muted),
            );
            ui.add_space(4.0);
            if let Some(id) = session_id {
                let label = crate::i18n::format_message_id("ui.session_id_id", &[("id", id)]);
                ui.label(egui::RichText::new(label).monospace().size(12.0).color(t.text));
            }
            let folder = telemetry_root.display().to_string();
            let label = crate::i18n::format_message_id("ui.logging_folder_folder", &[("folder", &folder)]);
            ui.add(egui::Label::new(egui::RichText::new(label).size(12.0).color(t.text)).wrap());
        });
    });
}

/// The sizes the whole window can be drawn at, in percent of the system's own scale. 100 leaves
/// the system's scale as it is; the larger ones are for a high-resolution screen where the
/// ribbon and the menus come out too small to read (issue #63).
pub const UI_SCALES: [u16; 5] = [100, 125, 150, 175, 200];

/// The interface size as it is shown in the Options list.
fn scale_label(percent: u16) -> String {
    crate::i18n::format_message_id("ui.interface_size_percent", &[("percent", &percent.to_string())])
}

/// What the update check is doing, as one line, and whether it is an error.
fn update_line(update: &crate::update::Status) -> (String, bool) {
    use crate::update::Status;
    let mib = |bytes: u64| format!("{:.1}", bytes as f64 / (1024.0 * 1024.0));
    match update {
        Status::Idle => (crate::tl_id!("ui.check_for_updates_hint").to_string(), false),
        Status::Checking => (crate::tl_id!("ui.update_checking").to_string(), false),
        Status::UpToDate { latest } => (crate::i18n::format_message_id("ui.update_up_to_date", &[("version", latest)]), false),
        Status::Downloading { version, done, total: Some(total) } => (
            crate::i18n::format_message_id("ui.update_downloading_of", &[("version", version), ("done", &mib(*done)), ("total", &mib(*total))]),
            false,
        ),
        Status::Downloading { version, done, total: None } => {
            (crate::i18n::format_message_id("ui.update_downloading", &[("version", version), ("done", &mib(*done))]), false)
        }
        Status::Verifying { version } => (crate::i18n::format_message_id("ui.update_verifying", &[("version", version)]), false),
        Status::Restart { version } => (crate::i18n::format_message_id("ui.update_restarting", &[("version", version)]), false),
        Status::Handed { version, .. } => (crate::i18n::format_message_id("ui.update_handed", &[("version", version)]), false),
        Status::Manual { version } if version.is_empty() => (crate::tl_id!("ui.update_manual_this_build").to_string(), false),
        Status::Manual { version } => (crate::i18n::format_message_id("ui.update_manual", &[("version", version)]), false),
        Status::Failed(reason) => (crate::i18n::format_message_id("ui.update_failed", &[("reason", reason)]), true),
    }
}

/// The parts of File > Options, one shown at a time (the File tab redesign): what someone is
/// changing, not how it is built. Reset is kept last and apart, so it is never beside a setting
/// someone is adjusting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OptionsCategory {
    #[default]
    General,
    Pages,
    PenAndInput,
    Notebooks,
    SendToNoteCraft,
    Updates,
    Privacy,
}

impl OptionsCategory {
    pub const ALL: [Self; 7] = [Self::General, Self::Pages, Self::PenAndInput, Self::Notebooks, Self::SendToNoteCraft, Self::Updates, Self::Privacy];

    /// The category's name, in the interface's language.
    pub fn name(self) -> &'static str {
        match self {
            Self::General => crate::tl_id!("ui.options_general"),
            Self::Pages => crate::tl_id!("ui.options_pages"),
            Self::PenAndInput => crate::tl_id!("ui.options_pen_and_input"),
            Self::Notebooks => crate::tl_id!("ui.options_notebooks"),
            Self::SendToNoteCraft => crate::tl_id!("ui.send_to_notecraft"),
            Self::Updates => crate::tl_id!("ui.options_updates"),
            Self::Privacy => crate::tl_id!("ui.options_privacy"),
        }
    }
}

fn options_category_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("options-category", ctx.viewport_id()))
}

/// The Options category shown. It stays as it was left while the app runs.
pub fn options_category(ctx: &egui::Context) -> OptionsCategory {
    let id = options_category_id(ctx);
    ctx.data(|data| data.get_temp(id)).unwrap_or_default()
}

/// Shows another Options category, as a click on its name does.
pub fn set_options_category(ctx: &egui::Context, category: OptionsCategory) {
    let id = options_category_id(ctx);
    ctx.data_mut(|data| data.insert_temp(id, category));
}

/// Options gets the room of its category list as well as the content column.
const OPTIONS_LIST: f32 = 190.0;
/// The least room the settings take beside the list; with less, the categories go in a row
/// above the settings instead.
const OPTIONS_CONTENT_MIN: f32 = 440.0;
/// The room the list takes from the settings: the list, and the line and gaps after it.
const OPTIONS_LIST_ROOM: f32 = OPTIONS_LIST + 44.0;

/// The width of a select in a setting row.
fn select_width(ui: &Ui) -> f32 {
    (ui.available_width() - 4.0).clamp(120.0, 260.0)
}

/// Options > Quick Notes (issue #567): the section new Quick Notes go into, chosen from the
/// sections there are, or the Quick Notes notebook kept for them. What is chosen is said before
/// any Quick Note is made; notes already made stay where they were saved.
fn quick_notes_options(ui: &mut Ui, choice: &QuickNotes, t: &Tokens, acts: &mut Vec<Act>) {
    settings_ui::card(ui, crate::tl_id!("ui.quick_notes"), t, |rows| {
        let label = crate::tl_id!("ui.quick_notes_section");
        rows.named_row(label, Some(crate::tl_id!("ui.quick_notes_section_hint")), |ui| {
            let shown = if choice.chosen.is_some() && !choice.broken {
                choice.chosen_place.clone()
            } else {
                crate::tl_id!("ui.quick_notes_notebook").to_string()
            };
            let combo = egui::ComboBox::from_id_salt("quick-notes-section")
                .width(select_width(ui))
                .truncate()
                .selected_text(shown)
                .popup_style(crate::theme::picker_popup_style(*t))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(choice.chosen.is_none(), crate::tl_id!("ui.quick_notes_notebook")).clicked() {
                        acts.push(Act::SetQuickNotesSection(None));
                        ui.close();
                    }
                    for (path, place) in &choice.sections {
                        if ui.selectable_label(choice.chosen.as_ref() == Some(path), place).clicked() {
                            acts.push(Act::SetQuickNotesSection(Some(path.clone())));
                            ui.close();
                        }
                    }
                });
            settings_ui::name(&combo.response, label);
        });
        let now = if choice.broken {
            crate::tl_id!("ui.quick_notes_section_missing").to_string()
        } else if choice.chosen.is_some() {
            crate::i18n::format_message_id("ui.quick_notes_go_to", &[("place", &choice.chosen_place)])
        } else {
            crate::tl_id!("ui.quick_notes_go_to_the_default").to_string()
        };
        rows.full(|ui| ui.label(egui::RichText::new(now).size(12.0).color(if choice.broken { t.warn } else { t.text })));
    });
}

/// How a page is laid out and what a new page is written in. A switch applies at once.
fn page_prefs_options(ui: &mut Ui, prefs: PagePrefs, t: &Tokens, acts: &mut Vec<Act>) {
    let mut now = prefs;
    settings_ui::card(ui, crate::tl_id!("ui.page_layout"), t, |rows| {
        rows.switch(&mut now.centre_page, crate::tl_id!("ui.centre_the_page"), Some(crate::tl_id!("ui.centre_the_page_desc")), false)
            .on_hover_text(crate::tl_id!("ui.centre_the_page_tip"));
        rows.switch(&mut now.show_containers, crate::tl_id!("ui.show_note_containers"), Some(crate::tl_id!("ui.show_note_containers_desc")), false)
            .on_hover_text(crate::tl_id!("ui.show_note_containers_tip"));
        // Set under Show note containers, which it goes with.
        rows.switch(&mut now.outline_new_boxes, crate::tl_id!("ui.outline_new_boxes"), Some(crate::tl_id!("ui.outline_new_boxes_desc")), true)
            .on_hover_text(crate::tl_id!("ui.outline_new_boxes_tip"));
        rows.switch(&mut now.fit_date_box, crate::tl_id!("ui.fit_the_date_box"), Some(crate::tl_id!("ui.fit_the_date_box_desc")), false)
            .on_hover_text(crate::tl_id!("ui.fit_the_date_box_tip"));
    });
    // The font and size of the text typed on a new page (#542).
    settings_ui::card(ui, crate::tl_id!("ui.options_new_pages"), t, |rows| {
        rows.row(Some(crate::tl_id!("ui.new_page_font")), None, |ui| {
            // Laid out from the trailing edge, so the last one added is the first read.
            ui.radio_value(&mut now.body_font, BodyFont::Interface, crate::tl_id!("ui.new_page_font_interface"));
            ui.radio_value(&mut now.body_font, BodyFont::NotoSans, crate::tl_id!("ui.new_page_font_noto"));
        });
        rows.row(Some(crate::tl_id!("ui.new_page_size")), Some(crate::tl_id!("ui.new_page_size_desc")), |ui| {
            let size = ui.add(egui::DragValue::new(&mut now.body_size).range(BODY_SIZE_RANGE).suffix(" pt"));
            settings_ui::name_number(&size, crate::tl_id!("ui.new_page_size"), f64::from(now.body_size));
            size.on_hover_text(crate::tl_id!("ui.new_page_size_tip"));
        });
    });
    if now != prefs {
        acts.push(Act::SetPagePrefs(now));
    }
}

/// Options > Updates: the running version, the button that looks for a newer one (issue #253),
/// and whether NoteCraft looks when it starts.
fn updates_options(ui: &mut Ui, update: &crate::update::Status, update_check_off: bool, t: &Tokens, acts: &mut Vec<Act>) {
    settings_ui::card(ui, crate::tl_id!("ui.version_and_updates"), t, |rows| {
        rows.full(|ui| {
            let running = crate::i18n::format_message_id("ui.you_are_running_version", &[("version", VERSION)]);
            ui.label(egui::RichText::new(running).size(13.5).color(t.text));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!update.busy(), settings_ui::secondary(crate::tl_id!("ui.check_for_updates"), t)).clicked() {
                    acts.push(Act::CheckForUpdates);
                }
                if matches!(update, crate::update::Status::Manual { .. } | crate::update::Status::Failed(_))
                    && ui.link(crate::tl_id!("ui.open_the_releases_page")).clicked()
                {
                    acts.push(Act::OpenReleases);
                }
            });
            let (line, error) = update_line(update);
            ui.label(egui::RichText::new(line).size(12.0).color(if error { t.warn } else { t.muted }));
        });
        // On by default: a start checks GitHub. Turning this off stops that; Check for updates
        // still works. The saved setting is the negative one it always was.
        let mut on = !update_check_off;
        if rows.switch(&mut on, crate::tl_id!("ui.check_for_updates_when_notecraft_starts"), None, false).changed() {
            acts.push(Act::SetUpdateCheckOff(!on));
        }
    });
}

/// Print destinations and printer setup in the Options category list.
fn send_to_options(ui: &mut Ui, choice: &SendTo, show_path: &dyn Fn(&std::path::Path) -> String, t: &Tokens, acts: &mut Vec<Act>) {
    use crate::send_to::Destination;
    settings_ui::card(ui, crate::tl_id!("ui.send_to_notecraft"), t, |rows| {
        if !choice.available {
            rows.full(|ui| ui.colored_label(t.muted, crate::tl_id!("ui.print_to_notecraft_unavailable")));
            return;
        }
        if choice.broken {
            rows.full(|ui| ui.colored_label(t.warn, crate::tl_id!("ui.print_to_notecraft_section_missing")));
        }
        let ask = crate::tl_id!("ui.always_ask_where_to_send");
        let page = crate::tl_id!("ui.to_current_page");
        let section = crate::tl_id!("ui.to_new_page_in_current_section");
        let shown = match &choice.destination {
            Destination::Ask => ask.to_string(),
            Destination::CurrentPage => page.to_string(),
            Destination::CurrentSection => section.to_string(),
            Destination::Section(_) if choice.broken => ask.to_string(),
            Destination::Section(_) => choice.chosen_place.clone(),
        };
        let label = crate::tl_id!("ui.print_to_notecraft");
        rows.named_row(label, None, |ui| {
            let combo = egui::ComboBox::from_id_salt("print-to-notecraft-destination")
                .width(select_width(ui))
                .truncate()
                .selected_text(shown)
                .popup_style(crate::theme::picker_popup_style(*t))
                .show_ui(ui, |ui| {
                    for (destination, label) in [(Destination::Ask, ask), (Destination::CurrentPage, page), (Destination::CurrentSection, section)] {
                        let on = choice.destination == destination || (destination == Destination::Ask && choice.broken);
                        if ui.selectable_label(on, label).clicked() {
                            acts.push(Act::SetPrintTo(destination));
                            ui.close();
                        }
                    }
                    for (path, place) in &choice.sections {
                        if ui.selectable_label(choice.chosen_section.as_ref() == Some(path), place).clicked() {
                            acts.push(Act::SetPrintTo(Destination::Section(path.to_string_lossy().into_owned())));
                            ui.close();
                        }
                    }
                });
            settings_ui::name(&combo.response, label);
        });
        rows.full(|ui| {
            send_to_printer(ui, choice, t, acts);
            ui.add_space(6.0);
            let folder = crate::i18n::format_message_id("ui.print_to_notecraft_folder", &[("folder", &show_path(&choice.folder))]);
            ui.add(egui::Label::new(egui::RichText::new(&folder).size(12.0).color(t.text)).truncate()).on_hover_text(folder);
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.open_the_print_folder"), t).clicked() {
                acts.push(Act::OpenFolder(choice.folder.clone()));
            }
            ui.label(egui::RichText::new(crate::tl_id!("ui.print_to_notecraft_hint")).size(11.5).color(t.muted));
        });
    });
}

/// The Send to NoteCraft printer (issue #818): whether it is there, and a button to add or remove
/// it. On a Mac it is an entry in the Print dialog's PDF menu rather than a printer.
fn send_to_printer(ui: &mut Ui, choice: &SendTo, t: &Tokens, acts: &mut Vec<Act>) {
    use crate::send_to::{PrinterKind, PrinterState};
    let menu = choice.printer_kind == PrinterKind::PdfMenu;
    if choice.printer_kind == PrinterKind::None {
        return;
    }
    let (line, warn) = match &choice.printer {
        PrinterState::Unknown | PrinterState::Looking => (crate::tl_id!("ui.printer_looking").to_string(), false),
        PrinterState::Installed if menu => (crate::tl_id!("ui.printer_installed_mac").to_string(), false),
        PrinterState::Installed => (crate::tl_id!("ui.printer_installed").to_string(), false),
        PrinterState::Missing if menu => (crate::tl_id!("ui.printer_missing_mac").to_string(), false),
        PrinterState::Missing => (crate::tl_id!("ui.printer_missing").to_string(), false),
        PrinterState::Working => (crate::tl_id!("ui.printer_working").to_string(), false),
        PrinterState::Failed(why) => (crate::i18n::format_message_id("ui.printer_failed", &[("error", why)]), true),
    };
    ui.label(egui::RichText::new(line).size(12.0).color(if warn { t.warn } else { t.text }));
    let busy = matches!(choice.printer, PrinterState::Unknown | PrinterState::Looking | PrinterState::Working);
    let installed = choice.printer == PrinterState::Installed;
    let label = match (installed, menu) {
        (true, true) => crate::tl_id!("ui.remove_from_the_pdf_menu"),
        (true, false) => crate::tl_id!("ui.remove_the_printer"),
        (false, true) => crate::tl_id!("ui.add_to_the_pdf_menu"),
        (false, false) => crate::tl_id!("ui.add_the_printer"),
    };
    if !busy && settings_ui::secondary_button(ui, label, t).clicked() {
        acts.push(Act::SetPrinter(!installed));
    }
    let hint = if menu {
        crate::tl_id!("ui.printer_hint_mac")
    } else if cfg!(target_os = "windows") {
        crate::tl_id!("ui.printer_hint_windows")
    } else {
        crate::tl_id!("ui.printer_hint_linux")
    };
    ui.label(egui::RichText::new(hint).size(11.5).color(t.muted));
}

fn options_page(
    ui: &mut Ui,
    root: &std::path::Path,
    show_path: &dyn Fn(&std::path::Path) -> String,
    notebooks_folder: &str,
    level: &str,
    session_id: Option<&str>,
    ui_language: &str,
    languages: &[crate::i18n::LanguageChoice],
    ui_scale: u16,
    auto_switch: bool,
    scratch_out: bool,
    low_latency: bool,
    page_prefs: PagePrefs,
    quick_notes: &QuickNotes,
    send_to: &SendTo,
    update_check_off: bool,
    update: &crate::update::Status,
    theme: (crate::theme::ModePref, crate::theme::Accent),
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    heading(ui, crate::tl_id!("ui.options"), t);
    let mut category = options_category(ui.ctx());
    let mut settings = |ui: &mut Ui, category: OptionsCategory| {
        ui.label(egui::RichText::new(category.name()).size(18.0).color(t.strong));
        ui.add_space(12.0);
        match category {
            OptionsCategory::General => {
                general_options(ui, ui_language, languages, ui_scale, theme, t, acts);
            }
            OptionsCategory::Pages => page_prefs_options(ui, page_prefs, t, acts),
            OptionsCategory::PenAndInput => pen_options(ui, auto_switch, scratch_out, low_latency, t, acts),
            OptionsCategory::Notebooks => {
                settings_ui::card(ui, crate::tl_id!("ui.notebook_storage"), t, |rows| {
                    rows.full(|ui| {
                        let current = crate::i18n::format_message_id("ui.notebooks_folder_current", &[("folder", notebooks_folder)]);
                        ui.add(egui::Label::new(egui::RichText::new(&current).size(13.5).color(t.text)).truncate()).on_hover_text(current);
                        ui.label(egui::RichText::new(crate::tl_id!("ui.notebooks_folder_hint")).size(12.0).color(t.muted));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            // The web build has no folder dialog, so the change button is shown only where one exists.
                            if !cfg!(target_arch = "wasm32")
                                && settings_ui::secondary_button(ui, crate::tl_id!("ui.change_notebooks_folder"), t).clicked()
                            {
                                acts.push(Act::ChooseNotebooksFolder);
                            }
                            if ui.link(crate::tl_id!("ui.use_the_default_notebooks_folder")).clicked() {
                                acts.push(Act::UseDefaultNotebooksFolder);
                            }
                        });
                    });
                });
                quick_notes_options(ui, quick_notes, t, acts);
            }
            // Shown here too: Options is where someone asked for a log looks, and an older build may
            // not have the option they were told about.
            OptionsCategory::SendToNoteCraft => send_to_options(ui, send_to, show_path, t, acts),
            OptionsCategory::Updates => updates_options(ui, update, update_check_off, t, acts),
            OptionsCategory::Privacy => privacy_options(ui, root, show_path, level, session_id, t, acts),
        }
    };
    // Less the scroll bar's room, so the cards' right edge is not drawn under it.
    let content = (ui.available_width() - OPTIONS_LIST_ROOM - 12.0).min(720.0);
    if content < OPTIONS_CONTENT_MIN {
        // A narrow window: the categories in a row above the settings.
        ui.horizontal_wrapped(|ui| {
            for c in OptionsCategory::ALL {
                if ui.selectable_label(c == category, c.name()).clicked() {
                    category = c;
                }
            }
        });
        ui.add_space(12.0);
        settings(ui, category);
    } else {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(OPTIONS_LIST);
                for c in OptionsCategory::ALL {
                    if settings_ui::nav_item(ui, c.name(), c == category, false, None, t).clicked() {
                        category = c;
                    }
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.set_width(content);
                settings(ui, category);
            });
        });
    }
    set_options_category(ui.ctx(), category);
}

/// Options > General: the interface's language, its date formats, its size, and the ribbon.
fn general_options(
    ui: &mut Ui,
    ui_language: &str,
    languages: &[crate::i18n::LanguageChoice],
    ui_scale: u16,
    theme: (crate::theme::ModePref, crate::theme::Accent),
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    settings_ui::card(ui, crate::tl_id!("ui.language_and_region"), t, |rows| {
        let label = crate::tl_id!("ui.interface_language");
        rows.named_row(label, None, |ui| {
            let automatic = crate::language_flag::automatic_language_row(ui);
            let selected = if ui_language == crate::i18n::AUTO {
                automatic.clone()
            } else {
                languages.iter().find(|language| language.code == ui_language).map_or_else(
                    || crate::tl_id!("ui.english").to_string(),
                    |language| crate::language_flag::readable_name(ui, &language.code, &language.name).to_owned(),
                )
            };
            let combo = egui::ComboBox::from_id_salt("interface-language")
                .width(select_width(ui))
                .truncate()
                .selected_text(selected)
                .popup_style(crate::theme::picker_popup_style(*t))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(ui_language == crate::i18n::AUTO, automatic.as_str()).clicked() {
                        acts.push(Act::SetUiLanguage(crate::i18n::AUTO.into()));
                        ui.close();
                    }
                    for language in languages {
                        let mut clicked = false;
                        ui.horizontal(|ui| {
                            crate::language_flag::paint(ui, &language.code);
                            clicked = ui
                                .selectable_label(
                                    ui_language == language.code,
                                    crate::language_flag::readable_name(ui, &language.code, &language.name),
                                )
                                .clicked();
                        });
                        if clicked {
                            acts.push(Act::SetUiLanguage(language.code.clone()));
                            ui.close();
                        }
                    }
                });
            settings_ui::name(&combo.response, label);
        });
        rows.full(|ui| {
            egui::CollapsingHeader::new(crate::tl_id!("ui.date_time_formats")).id_salt("date-time-formats").show(ui, |ui| {
                let saved_formats = crate::date_formats::current(ui.ctx());
                if let Some(formats) = crate::date_formats::options(ui, &saved_formats, t) {
                    acts.push(Act::SetDateFormats(formats));
                }
            });
        });
    });
    settings_ui::card(ui, crate::tl_id!("ui.display"), t, |rows| {
        let label = crate::tl_id!("ui.interface_size");
        rows.named_row(label, Some(crate::tl_id!("ui.interface_size_hint")), |ui| {
            let combo = egui::ComboBox::from_id_salt("interface-size")
                .width(select_width(ui))
                .selected_text(scale_label(ui_scale))
                .popup_style(crate::theme::picker_popup_style(*t))
                .show_ui(ui, |ui| {
                    for percent in UI_SCALES {
                        if ui.selectable_label(ui_scale == percent, scale_label(percent)).clicked() {
                            acts.push(Act::SetUiScale(percent));
                            ui.close();
                        }
                    }
                });
            settings_ui::name(&combo.response, label);
        });
    });
    // The File tab redesign: the theme in Options too, the same choice as the title bar's.
    settings_ui::card(ui, crate::tl_id!("ui.appearance"), t, |rows| {
        let (mode, accent) = theme;
        let label = crate::tl_id!("ui.theme");
        let mode_name = |m: crate::theme::ModePref| match m {
            crate::theme::ModePref::Light => crate::tl_id!("ui.light"),
            crate::theme::ModePref::Dark => crate::tl_id!("ui.dark"),
            crate::theme::ModePref::System => crate::tl_id!("ui.theme_same_as_the_system"),
        };
        rows.named_row(label, None, |ui| {
            let combo = egui::ComboBox::from_id_salt("theme-mode")
                .width(select_width(ui))
                .selected_text(mode_name(mode))
                .popup_style(crate::theme::picker_popup_style(*t))
                .show_ui(ui, |ui| {
                    for choice in [crate::theme::ModePref::Light, crate::theme::ModePref::Dark, crate::theme::ModePref::System] {
                        if ui.selectable_label(mode == choice, mode_name(choice)).clicked() {
                            acts.push(Act::SetThemeMode(choice));
                            ui.close();
                        }
                    }
                });
            settings_ui::name(&combo.response, label);
        });
        let label = crate::tl_id!("ui.accent_colour");
        rows.named_row(label, None, |ui| {
            let combo = egui::ComboBox::from_id_salt("theme-accent")
                .width(select_width(ui))
                .selected_text(crate::tl!(accent.label()))
                .popup_style(crate::theme::picker_popup_style(*t))
                .show_ui(ui, |ui| {
                    for choice in crate::theme::Accent::ALL {
                        if ui.selectable_label(accent == choice, crate::tl!(choice.label())).clicked() {
                            acts.push(Act::SetAccent(choice));
                            ui.close();
                        }
                    }
                });
            settings_ui::name(&combo.response, label);
        });
    });
    // The ArtCraft Android shell's display and touch settings, such as immersive fullscreen and
    // the finger hold that opens a context menu.
    #[cfg(target_os = "android")]
    crate::android_fullscreen::settings(ui, t);
    // Issue #568: groups of the commands the person uses most, on the tabs they choose.
    settings_ui::card(ui, crate::tl_id!("ui.ribbon"), t, |rows| {
        rows.row(None, Some(crate::tl_id!("ui.customize_the_ribbon_hint")), |ui| {
            if settings_ui::secondary_button(ui, crate::tl_id!("ui.customize_the_ribbon_ellipsis"), t).clicked() {
                acts.push(Act::CustomizeRibbon);
            }
        });
    });
    // Reset is the last thing in General (the File tab redesign), not a category of its own.
    settings_ui::card(ui, crate::tl_id!("ui.reset_app_preferences"), t, |rows| {
        rows.row(None, Some(crate::tl_id!("ui.reset_themes_layout_ribbon_choices_and_other_saved_n_61cc3d1cfb")), |ui| {
            if settings_ui::danger_button(ui, crate::tl_id!("ui.reset_app_preferences_2"), t).clicked() {
                acts.push(Act::ResetPreferences);
            }
        });
        rows.full(|ui| ui.colored_label(t.warn, crate::tl_id!("ui.this_does_not_delete_notebooks_or_pages_it_cannot_be_undone")));
    });
}

fn low_latency_save_error_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("low-latency-save-error", ctx.viewport_id()))
}

pub(crate) fn set_low_latency_save_error(ctx: &egui::Context, error: Option<String>) {
    let id = low_latency_save_error_id(ctx);
    ctx.data_mut(|data| {
        if let Some(error) = error {
            data.insert_temp(id, error);
        } else {
            data.remove::<String>(id);
        }
    });
}

/// Options > Pen and input: how the pen, the trackpad and a finger are read.
fn pen_options(ui: &mut Ui, auto_switch: bool, scratch_out: bool, low_latency: bool, t: &Tokens, acts: &mut Vec<Act>) {
    settings_ui::card(ui, crate::tl_id!("ui.pen_and_touch"), t, |rows| {
        // Issue #9: the window follows what the hand holds, pen or trackpad, unless this is off.
        let mut switching = auto_switch;
        if rows
            .switch(&mut switching, crate::tl_id!("ui.auto_switch"), Some(crate::tl_id!("ui.auto_switch_desc")), false)
            .on_hover_text(crate::tl_id!("ui.auto_switch_tip"))
            .changed()
        {
            acts.push(Act::SetAutoSwitch(switching));
        }
        // Issue #569: a quick zigzag over ink rubs it out, when this is on.
        let mut scratching = scratch_out;
        if rows
            .switch(&mut scratching, crate::tl_id!("ui.scratch_out"), Some(crate::tl_id!("ui.scratch_out_desc")), false)
            .on_hover_text(crate::tl_id!("ui.scratch_out_tip"))
            .changed()
        {
            acts.push(Act::SetScratchOut(scratching));
        }
        // Issue #949: vertical sync off, for ink that follows the pen more closely and a pointer
        // that stays smooth outside the window on some displays. Desktop only.
        if cfg!(not(any(target_os = "android", target_arch = "wasm32"))) {
            let mut fast = low_latency;
            if rows.switch(&mut fast, crate::tl_id!("ui.low_latency_drawing"), Some(crate::tl_id!("ui.low_latency_drawing_desc")), false).changed() {
                acts.push(Act::SetLowLatency(fast));
            }
        }
    });
    if let Some(error) = ui.data(|data| data.get_temp::<String>(low_latency_save_error_id(ui.ctx()))) {
        ui.label(egui::RichText::new(error.to_string()).color(t.warn));
    }
    #[cfg(feature = "voice")]
    settings_ui::card(ui, crate::tl_id!("voice.dictation_2a7fe421"), t, |rows| {
        rows.row(None, Some(crate::tl_id!("voice.the_speech_recognizer_model_language_microphone_an_3fece2c0")), |ui| {
            if settings_ui::secondary_button(ui, crate::tl_id!("voice.dictation_setup_6be1e51d"), t).clicked() {
                acts.push(Act::DictationSetup);
            }
        });
    });
}

/// The diagnostics levels in the order they are offered, as the words saved in settings.
pub(crate) const DIAGNOSTICS_LEVELS: [&str; 5] = ["none", "usage", "warning", "error", "debug"];

/// A diagnostics level's name in the interface's language (the File tab redesign). The saved
/// value stays the lower-case word; one this build does not know is shown as it is.
pub(crate) fn diagnostics_level_name(level: &str) -> &str {
    match level {
        "none" => crate::tl_id!("ui.diagnostics_level_none"),
        "usage" => crate::tl_id!("ui.diagnostics_level_usage"),
        "warning" => crate::tl_id!("ui.diagnostics_level_warning"),
        "error" => crate::tl_id!("ui.diagnostics_level_error"),
        "debug" => crate::tl_id!("ui.diagnostics_level_debug"),
        other => other,
    }
}

/// Options > Privacy and diagnostics: what is recorded on this computer, where, and the ways
/// to take it away or clear it.
fn privacy_options(
    ui: &mut Ui,
    root: &std::path::Path,
    show_path: &dyn Fn(&std::path::Path) -> String,
    level: &str,
    session_id: Option<&str>,
    t: &Tokens,
    acts: &mut Vec<Act>,
) {
    ui.label(egui::RichText::new(crate::tl_id!("ui.privacy_is_our_top_priority_logs_and_telemetry_stay_17a34813d0")).size(13.5).color(t.text));
    ui.add_space(12.0);
    settings_ui::card(ui, crate::tl_id!("ui.local_diagnostics_and_usage"), t, |rows| {
        let active = session_id.and_then(|_| crate::usage::active_session()).map_or("none", |(level, _)| level);
        rows.full(|ui| {
            ui.label(format!("{}: {}", crate::tl_id!("ui.active_session"), diagnostics_level_name(active)));
        });
        let label = crate::tl_id!("ui.next_launch");
        rows.named_row(label, Some(crate::tl_id!("ui.choose_what_notecraft_records_locally_nothing_is_upl_fc372d68e8")), |ui| {
            let combo = egui::ComboBox::from_id_salt("telemetry-level").width(select_width(ui)).selected_text(diagnostics_level_name(level)).show_ui(
                ui,
                |ui| {
                    for choice in DIAGNOSTICS_LEVELS {
                        if ui.selectable_label(level == choice, diagnostics_level_name(choice)).clicked() {
                            acts.push(Act::SetTelemetryLevel(choice.into()));
                            ui.close();
                        }
                    }
                },
            );
            settings_ui::name(&combo.response, label);
        });
        rows.full(|ui| {
            if let Some(id) = session_id {
                let label = crate::i18n::format_message_id("ui.current_session_id", &[("id", id)]);
                ui.label(egui::RichText::new(label).monospace().size(12.0).color(t.text));
            }
            let folder = show_path(root);
            let label = crate::i18n::format_message_id("ui.folder_folder", &[("folder", &folder)]);
            ui.add(egui::Label::new(egui::RichText::new(&label).size(12.0).color(t.text)).truncate()).on_hover_text(label);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if settings_ui::secondary_button(ui, crate::tl_id!("ui.open_telemetry_folder"), t).clicked() {
                    acts.push(Act::OpenTelemetryFolder(root.to_path_buf()));
                }
                let export =
                    ui.add_enabled_ui(session_id.is_some(), |ui| destination_button(ui, crate::tl_id!("ui.export_current_session_zip"), t)).inner;
                if export.clicked()
                    && let Some(id) = session_id
                {
                    acts.push(Act::ExportTelemetry(root.join(id)));
                }
                if settings_ui::danger_button(ui, crate::tl_id!("ui.clear_telemetry"), t).clicked() {
                    acts.push(Act::ClearTelemetry(root.to_path_buf()));
                }
            });
            destination_notice(ui);
            ui.label(egui::RichText::new(crate::tl_id!("ui.export_saves_a_zip_and_keeps_the_session_folder")).size(12.0).color(t.muted));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_diagnostics_level_has_its_own_name_and_an_unknown_one_shows_as_saved() {
        let names: Vec<&str> = DIAGNOSTICS_LEVELS.iter().map(|level| diagnostics_level_name(level)).collect();
        for (level, name) in DIAGNOSTICS_LEVELS.iter().zip(&names) {
            assert_ne!(name, level, "{level} has a name, not its saved word");
        }
        let mut distinct = names.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), names.len(), "no two levels share a name: {names:?}");
        assert_eq!(diagnostics_level_name("verbose"), "verbose", "a level this build does not know");
    }

    #[test]
    fn long_cloud_locations_wrap_inside_a_narrow_notebook_card() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(145.0, 200.0));
            let mut card = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
            let account = "Stored in OneDrive Commercial: Library archive and notebook backups";
            notebook_location(&mut card, "/a/long/notebook/path", account, &crate::theme::Theme::DEFAULT.tokens());
            assert!(card.min_rect().right() <= rect.right() + 1.0, "the cloud location must stay within the card");
            assert!(card.min_rect().height() > 25.0, "the long location wraps under the path");
        });
        out.textures_delta.clear();
    }

    #[test]
    fn the_side_entries_say_what_works() {
        let built: Vec<&str> = SIDE.iter().filter(|(_, b)| *b).map(|(n, _)| *n).collect();
        assert_eq!(built, vec!["Info", "New", "Open", "Save a Copy", "Print", "Export", "Account", "Options", "About"]);
        assert_eq!(SIDE.len(), 9, "every entry is listed");
    }

    #[test]
    fn about_says_where_the_code_lives_and_asks_for_nothing() {
        let t = crate::theme::Theme::DEFAULT.tokens();
        let ctx = egui::Context::default();
        let mut acts = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            acts = show(
                ui,
                &[],
                &[],
                "C:/notebooks",
                &[],
                "About",
                &|p| p.to_string_lossy().into_owned(),
                std::path::Path::new("C:/telemetry"),
                "none",
                None,
                crate::i18n::AUTO,
                &crate::i18n::available_languages(),
                100,
                true,
                false,
                false,
                PagePrefs::default(),
                &QuickNotes::default(),
                &SendTo::default(),
                false,
                &crate::update::Status::Idle,
                (crate::theme::ModePref::Light, crate::theme::Accent::Default),
                &mut CopyChoice::default(),
                &mut AccountChoice::default(),
                &mut crate::portable::Choice::default(),
                None,
                &mut Vec::new(),
                &mut crate::backups::Choice::default(),
                &mut Vec::new(),
                &t,
            );
        });
        out.textures_delta.clear();
        assert_eq!(acts, Vec::new(), "the About page asked for something nobody clicked");
        assert!(REPOSITORY.starts_with("https://github.com/"), "{REPOSITORY}");
        assert!(!VERSION.is_empty());
    }
}
