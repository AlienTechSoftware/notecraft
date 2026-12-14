//! Groups of commands the person makes for the ribbon (issue #568), as Office's Customize the
//! Ribbon adds groups of its own to a tab.
//!
//! A group has a name, the tab it goes on, whether it is shown, and its commands, picked from the
//! commands below: ones the ribbon already has, each doing exactly what its own button does. The
//! groups are kept in the setting `ribbon_custom_groups`. With none (the default) the ribbon is
//! as it always was; Reset takes them all away again.

use crate::icons::Icon;
use crate::ribbon::Act;

/// The setting the groups are kept in.
pub const KEY: &str = "ribbon_custom_groups";
/// The tabs a group can go on, by the names the ribbon gives them.
pub const TABS: [&str; 6] = ["Home", "Insert", "Draw", "History", "Review", "View"];
/// At most this many groups, and this many commands in one.
pub const MOST_GROUPS: usize = 12;
pub const MOST_COMMANDS: usize = 16;

/// A command a group can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Paste,
    PasteTextOnly,
    ClearFormatting,
    FindTags,
    MeetingDetails,
    InsertTable,
    AddFile,
    AddPicture,
    AddPrintout,
    Symbols,
    InsertSpace,
    Spelling,
    Thesaurus,
    CheckAccessibility,
    PageVersions,
    RecentEdits,
    NextUnread,
    FindByAuthor,
    RecycleBin,
    QuickNote,
    NewWindow,
    DockToDesktop,
    AlwaysOnTop,
    FullPage,
    ImmersiveReader,
    PageTemplates,
    SendPage,
    /// The Draw tab's tools (for the pencil case, and a group of the person's own).
    Lasso,
    PanningHand,
    UndoStroke,
    RedoStroke,
    Ruler,
    InkToText,
    InkToMath,
}

impl Command {
    pub const ALL: [Command; 34] = [
        Command::Paste,
        Command::PasteTextOnly,
        Command::ClearFormatting,
        Command::FindTags,
        Command::MeetingDetails,
        Command::InsertTable,
        Command::AddFile,
        Command::AddPicture,
        Command::AddPrintout,
        Command::Symbols,
        Command::InsertSpace,
        Command::Spelling,
        Command::Thesaurus,
        Command::CheckAccessibility,
        Command::PageVersions,
        Command::RecentEdits,
        Command::NextUnread,
        Command::FindByAuthor,
        Command::RecycleBin,
        Command::QuickNote,
        Command::NewWindow,
        Command::DockToDesktop,
        Command::AlwaysOnTop,
        Command::FullPage,
        Command::ImmersiveReader,
        Command::PageTemplates,
        Command::SendPage,
        Command::Lasso,
        Command::PanningHand,
        Command::UndoStroke,
        Command::RedoStroke,
        Command::Ruler,
        Command::InkToText,
        Command::InkToMath,
    ];

    /// The name the setting keeps it by.
    pub fn id(self) -> &'static str {
        match self {
            Command::Paste => "paste",
            Command::PasteTextOnly => "paste_text_only",
            Command::ClearFormatting => "clear_formatting",
            Command::FindTags => "find_tags",
            Command::MeetingDetails => "meeting_details",
            Command::InsertTable => "insert_table",
            Command::AddFile => "add_file",
            Command::AddPicture => "add_picture",
            Command::AddPrintout => "add_printout",
            Command::Symbols => "symbols",
            Command::InsertSpace => "insert_space",
            Command::Spelling => "spelling",
            Command::Thesaurus => "thesaurus",
            Command::CheckAccessibility => "check_accessibility",
            Command::PageVersions => "page_versions",
            Command::RecentEdits => "recent_edits",
            Command::NextUnread => "next_unread",
            Command::FindByAuthor => "find_by_author",
            Command::RecycleBin => "recycle_bin",
            Command::QuickNote => "quick_note",
            Command::NewWindow => "new_window",
            Command::DockToDesktop => "dock_to_desktop",
            Command::AlwaysOnTop => "always_on_top",
            Command::FullPage => "full_page",
            Command::ImmersiveReader => "immersive_reader",
            Command::PageTemplates => "page_templates",
            Command::SendPage => "send_page",
            Command::Lasso => "lasso",
            Command::PanningHand => "panning_hand",
            Command::UndoStroke => "undo_stroke",
            Command::RedoStroke => "redo_stroke",
            Command::Ruler => "ruler",
            Command::InkToText => "ink_to_text",
            Command::InkToMath => "ink_to_math",
        }
    }

    pub fn parse(id: &str) -> Option<Command> {
        Command::ALL.into_iter().find(|c| c.id() == id.trim())
    }

    /// Its name on the button and in Customize the Ribbon.
    pub fn label(self) -> &'static str {
        match self {
            Command::Paste => crate::tl_id!("ribbon_custom.paste"),
            Command::PasteTextOnly => crate::tl_id!("ribbon_custom.paste_text_only"),
            Command::ClearFormatting => crate::tl_id!("ribbon_custom.clear_formatting"),
            Command::FindTags => crate::tl_id!("ribbon_custom.find_tags"),
            Command::MeetingDetails => crate::tl_id!("ribbon_custom.meeting_details"),
            Command::InsertTable => crate::tl_id!("ribbon_custom.insert_table"),
            Command::AddFile => crate::tl_id!("ribbon_custom.add_file"),
            Command::AddPicture => crate::tl_id!("ribbon_custom.add_picture"),
            Command::AddPrintout => crate::tl_id!("ribbon_custom.add_printout"),
            Command::Symbols => crate::tl_id!("ribbon_custom.symbols"),
            Command::InsertSpace => crate::tl_id!("ribbon_custom.insert_space"),
            Command::Spelling => crate::tl_id!("ribbon_custom.spelling"),
            Command::Thesaurus => crate::tl_id!("ribbon_custom.thesaurus"),
            Command::CheckAccessibility => crate::tl_id!("ribbon_custom.check_accessibility"),
            Command::PageVersions => crate::tl_id!("ribbon_custom.page_versions"),
            Command::RecentEdits => crate::tl_id!("ribbon_custom.recent_edits"),
            Command::NextUnread => crate::tl_id!("ribbon_custom.next_unread"),
            Command::FindByAuthor => crate::tl_id!("ribbon_custom.find_by_author"),
            Command::RecycleBin => crate::tl_id!("ribbon_custom.recycle_bin"),
            Command::QuickNote => crate::tl_id!("ribbon_custom.quick_note"),
            Command::NewWindow => crate::tl_id!("ribbon_custom.new_window"),
            Command::DockToDesktop => crate::tl_id!("ribbon_custom.dock_to_desktop"),
            Command::AlwaysOnTop => crate::tl_id!("ribbon_custom.always_on_top"),
            Command::FullPage => crate::tl_id!("ribbon_custom.full_page"),
            Command::ImmersiveReader => crate::tl_id!("ribbon_custom.immersive_reader"),
            Command::PageTemplates => crate::tl_id!("ribbon_custom.page_templates"),
            Command::SendPage => crate::tl_id!("ribbon_custom.send_page"),
            Command::Lasso => crate::tl_id!("ribbon_custom.lasso"),
            Command::PanningHand => crate::tl_id!("ribbon_custom.panning_hand"),
            Command::UndoStroke => crate::tl_id!("ribbon_custom.undo_stroke"),
            Command::RedoStroke => crate::tl_id!("ribbon_custom.redo_stroke"),
            Command::Ruler => crate::tl_id!("ui.ruler_2"),
            Command::InkToText => crate::tl_id!("ui.ink_to_text"),
            Command::InkToMath => crate::tl_id!("ui.ink_to_math"),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Command::Paste | Command::PasteTextOnly => Icon::Clip,
            Command::ClearFormatting => Icon::Eraser,
            Command::FindTags => Icon::Todo,
            Command::MeetingDetails => Icon::Calendar,
            Command::InsertTable => Icon::Table,
            Command::AddFile => Icon::Attach,
            Command::AddPicture => Icon::Picture,
            Command::AddPrintout => Icon::Print,
            Command::Symbols => Icon::Symbol,
            Command::InsertSpace => Icon::InsertSpace,
            Command::Spelling => Icon::Spelling,
            Command::Thesaurus => Icon::Thesaurus,
            Command::CheckAccessibility => Icon::Help,
            Command::PageVersions => Icon::PageStack,
            Command::RecentEdits => Icon::Clock,
            Command::NextUnread => Icon::Page,
            Command::FindByAuthor => Icon::Search,
            Command::RecycleBin => Icon::Eraser,
            Command::QuickNote => Icon::Page,
            Command::NewWindow => Icon::Plus,
            Command::DockToDesktop => Icon::PageWidth,
            Command::AlwaysOnTop => Icon::MoveUp,
            Command::FullPage => Icon::FullPage,
            Command::ImmersiveReader => Icon::Bars,
            Command::PageTemplates => Icon::PageStack,
            Command::SendPage => Icon::Link,
            Command::Lasso => Icon::Lasso,
            Command::PanningHand => Icon::Hand,
            Command::UndoStroke => Icon::Undo,
            Command::RedoStroke => Icon::Redo,
            Command::Ruler => Icon::Ruler,
            Command::InkToText => Icon::InkToText,
            Command::InkToMath => Icon::Equation,
        }
    }

    /// What the button does: the same act as the ribbon's own button for it.
    pub fn act(self) -> Act {
        match self {
            Command::Paste => Act::Paste,
            Command::PasteTextOnly => Act::PastePlain,
            Command::ClearFormatting => Act::ClearFormatting,
            Command::FindTags => Act::FindTags,
            Command::MeetingDetails => Act::MeetingDetails,
            Command::InsertTable => Act::InsertTableDialog,
            Command::AddFile => Act::AddFile,
            Command::AddPicture => Act::AddPicture,
            Command::AddPrintout => Act::AddPrintout,
            Command::Symbols => Act::Symbols,
            Command::InsertSpace => Act::InsertSpaceTool,
            Command::Spelling => Act::Spelling,
            Command::Thesaurus => Act::Thesaurus,
            Command::CheckAccessibility => Act::CheckAccessibility,
            Command::PageVersions => Act::PageVersions,
            Command::RecentEdits => Act::RecentEdits,
            Command::NextUnread => Act::NextUnread,
            Command::FindByAuthor => Act::FindByAuthor,
            Command::RecycleBin => Act::RecycleBin,
            Command::QuickNote => Act::QuickNote,
            Command::NewWindow => Act::NewWindow,
            Command::DockToDesktop => Act::ToggleDock,
            Command::AlwaysOnTop => Act::ToggleAlwaysOnTop,
            Command::FullPage => Act::ToggleFullPage,
            Command::ImmersiveReader => Act::ImmersiveReader,
            Command::PageTemplates => Act::PageTemplates,
            Command::SendPage => Act::SendPage,
            Command::Lasso => Act::InkPointer(crate::ribbon::Pointer::Lasso),
            Command::PanningHand => Act::InkPointer(crate::ribbon::Pointer::Pan),
            Command::UndoStroke => Act::InkUndo,
            Command::RedoStroke => Act::InkRedo,
            Command::Ruler => Act::ToggleRuler,
            Command::InkToText => Act::InkToText,
            Command::InkToMath => Act::InkToMath,
        }
    }
}

/// One group the person made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// One of `TABS`.
    pub tab: &'static str,
    pub shown: bool,
    pub commands: Vec<Command>,
}

impl Group {
    pub fn new(name: &str) -> Group {
        Group { name: name.to_string(), tab: TABS[0], shown: true, commands: Vec::new() }
    }
}

/// A group's name in the setting: the characters that part the groups and their fields, and
/// `#` (which the settings reader takes for a comment), written as `%XX`.
fn encode(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if matches!(c, '%' | '|' | ';' | ',' | '#' | '"' | '\n' | '\r') {
            for b in c.to_string().bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The groups the setting holds: `name|tab|shown|command,command` for each, parted by `;`.
/// A group whose tab or commands are not known keeps what is; a name left empty is dropped.
pub fn load(text: &str) -> Vec<Group> {
    text.split(';')
        .filter_map(|part| {
            let mut fields = part.split('|');
            let name = decode(fields.next()?.trim());
            if name.trim().is_empty() {
                return None;
            }
            let tab = fields.next().and_then(|t| TABS.into_iter().find(|tab| *tab == t.trim())).unwrap_or(TABS[0]);
            let shown = fields.next().is_none_or(|s| s.trim() != "hidden");
            let mut commands: Vec<Command> = Vec::new();
            for command in fields.next().unwrap_or_default().split(',').filter_map(Command::parse) {
                if !commands.contains(&command) && commands.len() < MOST_COMMANDS {
                    commands.push(command);
                }
            }
            Some(Group { name: name.trim().to_string(), tab, shown, commands })
        })
        .take(MOST_GROUPS)
        .collect()
}

/// The setting's text for `groups`.
pub fn save(groups: &[Group]) -> String {
    groups
        .iter()
        .filter(|g| !g.name.trim().is_empty())
        .map(|g| {
            format!(
                "{}|{}|{}|{}",
                encode(g.name.trim()),
                g.tab,
                if g.shown { "shown" } else { "hidden" },
                g.commands.iter().map(|c| c.id()).collect::<Vec<_>>().join(",")
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Moves the item at `from` one place up (`-1`) or down (`1`), if there is room.
pub fn shift<T>(list: &mut [T], from: usize, by: isize) {
    if let Some(to) = from.checked_add_signed(by).filter(|to| *to < list.len())
        && from < list.len()
    {
        list.swap(from, to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_keep_their_names_tabs_order_and_commands() {
        let groups = vec![
            Group { name: "My tools; #1 | best, 100%".into(), tab: "Review", shown: true, commands: vec![Command::Spelling, Command::FullPage] },
            Group { name: "Hidden one".into(), tab: "Home", shown: false, commands: vec![Command::Paste] },
        ];
        let text = save(&groups);
        assert!(!text.contains('#'), "the settings reader takes # for a comment: {text}");
        assert_eq!(load(&text), groups);
        assert_eq!(load(""), Vec::<Group>::new());
        // What is not known is left out, not guessed at.
        let odd = load("Mine|Nowhere|shown|spelling,unknown,spelling;|Home|shown|paste");
        assert_eq!(odd, vec![Group { name: "Mine".into(), tab: "Home", shown: true, commands: vec![Command::Spelling] }]);
    }

    #[test]
    fn every_command_has_its_own_id() {
        for c in Command::ALL {
            assert_eq!(Command::parse(c.id()), Some(c));
        }
        let mut list = vec![1, 2, 3];
        shift(&mut list, 0, -1);
        shift(&mut list, 2, 1);
        assert_eq!(list, [1, 2, 3], "nothing moves past an end");
        shift(&mut list, 0, 1);
        assert_eq!(list, [2, 1, 3]);
    }
}
