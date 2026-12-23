//! Snapshot what the user is reviewing. Never infer the outcome from the first pick.
use super::*;
use notecraft_store::recycle::{self, Disposition};

#[derive(PartialEq)]
pub(super) struct Target {
    path: PathBuf,
    title: String,
    id: String,
    kind: NodeKind,
    disposition: Disposition,
}

impl Target {
    fn read(path: &Path) -> Option<Self> {
        let node = notecraft_store::tree::read_node(path)?;
        let disposition = recycle::disposition(path).ok()?;
        Some(Self { path: path.to_owned(), title: node.title, kind: node.kind, id: node.id, disposition })
    }

    fn permanent(&self) -> bool {
        self.disposition == Disposition::Permanent
    }
}

impl NoteCraftApp {
    /// A Recent path may be stale or now point to a different kind of node.
    pub(super) fn review_recent(&mut self, path: &Path, title: &str) {
        if let Some(target) = Target::read(path).filter(|target| target.kind == NodeKind::Notebook) {
            self.dialog = Some(Dialog::Delete { targets: vec![target], count: 0 });
        } else {
            self.alert(
                "delete-failed",
                crate::tl_id!("ui.delete_notebook"),
                &crate::i18n::format_message_id("ui.could_not_complete_the_action_error", &[("error", title)]),
            );
        }
    }

    pub(super) fn review_delete(&mut self, path: PathBuf, title: String, count: usize) {
        let paths = if self.picked_pages.contains(&path) { self.picked_in_order() } else { vec![path.clone()] };
        let targets = paths.iter().map(|p| Target::read(p)).collect::<Option<Vec<_>>>();
        if let Some(targets) = targets
            && targets.iter().any(|t| t.path == path)
            && (targets.len() == 1 || targets.iter().all(|t| t.kind == NodeKind::Page))
        {
            self.dialog = Some(Dialog::Delete { targets, count });
        } else {
            self.alert(
                "delete-failed",
                crate::tl_id!("ui.delete"),
                &crate::i18n::format_message_id("ui.could_not_complete_the_action_error", &[("error", &title)]),
            );
        }
    }

    /// Returns whether the dialog stays open.
    pub(super) fn confirm_delete(&mut self, ctx: &Context, targets: &[Target], count: usize) -> bool {
        let Some(first) = targets.first() else { return false };
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            return false;
        }
        let notebook = first.kind == NodeKind::Notebook;
        let permanent = targets.iter().filter(|t| t.permanent()).count();
        let recycled = targets.len() - permanent;
        let destructive = notebook || permanent != 0;
        let heading = if notebook {
            crate::tl_id!("ui.delete_notebook")
        } else if permanent > 0 {
            crate::tl_id!("ui.permanently_delete")
        } else {
            crate::tl_id!("ui.move_to_recycle_bin")
        };
        let mut cancel = false;
        let mut go = false;
        let t = &self.tokens;
        let backdrop = modal_backdrop(ctx, "delete-node-backdrop");
        let screen = ctx.content_rect();
        egui::Window::new(crate::tl_id!("ui.delete"))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(modal_frame(t))
            .show(ctx, |ui| {
                stay_above(ui, backdrop);
                ui.set_width((screen.width() - 40.0).clamp(80.0, 460.0));
                modal_title(ui, t, heading);
                egui::ScrollArea::vertical().max_height((screen.height() - 200.0).max(50.0)).auto_shrink([false, true]).show(ui, |ui| {
                    if notebook {
                        ui.label(crate::i18n::format_message_id("ui.delete_notebook_title_and_everything_inside_it", &[("title", &first.title)]));
                        ui.colored_label(t.warn, crate::tl_id!("ui.this_removes_the_notebook_folder_from_disk_and_cannot_be_undone"));
                        return;
                    }
                    if permanent > 0 {
                        ui.colored_label(t.warn, crate::tl_id!("ui.deleted_for_good_in_a_protected_section"));
                        for item in targets.iter().filter(|item| item.permanent()) {
                            ui.label(crate::i18n::format_message_id(
                                "ui.permanently_delete_title_and_everything_inside_it",
                                &[("title", &item.title)],
                            ));
                        }
                    }
                    if recycled > 0 {
                        if targets.len() == 1 {
                            ui.label(crate::i18n::format_count_message_id(
                                "ui.move_title_and_everything_inside_it_n_item_to_this_n_20c3146ea1",
                                count as u64,
                                &[("title", &first.title)],
                            ));
                            ui.colored_label(t.muted, crate::tl_id!("ui.you_can_restore_it_from_history"));
                        } else {
                            ui.add_space(6.0);
                            ui.label(crate::i18n::format_message_id(
                                "ui.move_the_picked_pages_to_this_notebooks_recycle_bin_pages_n",
                                &[("n", &recycled.to_string())],
                            ));
                            for item in targets.iter().filter(|item| !item.permanent()) {
                                ui.label(format!("- {}", item.title));
                            }
                        }
                    }
                });
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    let no = modal_button(ui, t, crate::tl_id!("ui.cancel"), false);
                    let yes = if destructive {
                        let label = if notebook { heading } else { crate::tl_id!("ui.delete_permanently") };
                        modal_button_destructive(ui, t, label)
                    } else {
                        modal_button(ui, t, heading, true)
                    };
                    hold_modal_focus(if destructive { &no } else { &yes }, &[&no, &yes]);
                    cancel = no.clicked();
                    go = yes.clicked();
                });
            });
        if go && !cancel {
            self.delete_reviewed(targets, notebook);
        }
        !go && !cancel
    }

    // A retry of the last failed pick is a single deletion. A different row
    // (or a different notebook) may still have a selection of its own.
    fn forget_removed_picks(&mut self, path: &Path) {
        self.picked_pages.retain(|p| !p.starts_with(path));
        self.put_down.retain(|p| !p.starts_with(path));
        if self.pick_anchor.as_ref().is_some_and(|p| p.starts_with(path)) {
            self.pick_anchor = self.picked_pages.first().cloned();
        }
    }

    fn delete_reviewed(&mut self, targets: &[Target], notebook: bool) {
        let Some(first) = targets.first() else { return };
        let path = &first.path;
        // Protection may change while the question is open. Refuse the whole stale review.
        if targets.iter().any(|item| recycle::disposition(&item.path).is_ok_and(|d| d != item.disposition))
            || (notebook && Target::read(path).as_ref() != Some(first))
        {
            self.alert(
                "delete-failed",
                crate::tl_id!("ui.delete"),
                &crate::i18n::format_message_id("ui.could_not_complete_the_action_error", &[("error", &first.title)]),
            );
            return;
        }
        if notebook {
            match notecraft_store::ops::remove_tree(path) {
                Ok(()) => {
                    self.forget_removed_picks(path);
                    // The delete result is what this reports. A recent-list save that
                    // fails here does not turn a deleted notebook into an error; the
                    // stale entry is filtered out of the list because its folder is gone.
                    let _ = self.forget_recent_notebook(path);
                    if self.editor.as_ref().is_some_and(|editor| editor.dir.starts_with(path)) {
                        self.editor = None;
                        self.pad = None;
                        if self.backstage.is_some() {
                            self.backstage = Some("Open");
                        }
                    }
                    if self.selected.as_ref().is_some_and(|row| row.starts_with(path)) {
                        self.selected = None;
                    }
                    self.open.remove(path);
                    let _ = self.run("tree.refresh", &Params::new());
                    self.say(crate::tl_id!("ui.deleted_notebook"));
                }
                Err(error) => {
                    let message = crate::i18n::format_message_id("ui.the_notebook_could_not_be_deleted_error", &[("error", &error.to_string())]);
                    self.alert("delete-failed", crate::tl_id!("ui.delete_notebook"), &message);
                }
            }
            return;
        }
        let mut removed = Vec::new();
        let mut failed = Vec::new();
        // A picked ancestor already takes its picked descendants with it.
        for item in targets.iter().filter(|t| !targets.iter().any(|p| p.path != t.path && t.path.starts_with(&p.path))) {
            let group = targets.iter().filter(|p| p.path.starts_with(&item.path));
            let disposition = if item.permanent() { "permanent" } else { "recycle" };
            let args = params(&[("path", &path_str(&item.path)), ("disposition", disposition)]);
            let as_reviewed = group.clone().all(|p| Target::read(&p.path).as_ref() == Some(p));
            if as_reviewed && self.run("node.delete", &args).is_some() {
                let was_open = self.editor.as_ref().is_some_and(|e| e.dir.starts_with(&item.path));
                if was_open {
                    self.editor = None;
                    self.pad = None;
                    self.page_revision = None;
                }
                if was_open || self.selected.as_ref().is_some_and(|s| s.starts_with(&item.path)) {
                    self.selected = item.path.parent().map(Path::to_path_buf);
                }
                removed.extend(group);
            } else {
                // The alert names the pages, not the reason; `run` logs that of a refusal.
                if !as_reviewed {
                    log::warn!("a page was not deleted: it is not as it was when the question was asked");
                }
                failed.extend(group);
            }
        }
        if targets.len() > 1 {
            self.picked_pages = failed.iter().map(|p| p.path.clone()).collect();
            self.pick_anchor = self.picked_pages.first().cloned();
            self.put_down.clear();
        } else if failed.is_empty() {
            self.forget_removed_picks(path);
        }
        let mut messages = Vec::new();
        for (permanent, label) in [(true, crate::tl_id!("ui.permanently_deleted")), (false, crate::tl_id!("ui.moved_to_the_notebook_recycle_bin"))] {
            let names: Vec<_> = removed.iter().filter(|p| p.permanent() == permanent).map(|p| p.title.as_str()).collect();
            if !names.is_empty() {
                messages.push(if targets.len() == 1 {
                    label.to_owned()
                } else if failed.is_empty() {
                    format!("{label} ({})", names.len())
                } else {
                    format!("{label} ({}) {}", names.len(), names.join(", "))
                });
            }
        }
        if failed.is_empty() {
            self.say(messages.join(" / "));
        } else {
            let names = failed.iter().map(|p| p.title.as_str()).collect::<Vec<_>>().join(", ");
            messages.push(crate::i18n::format_message_id("ui.could_not_complete_the_action_error", &[("error", &names)]));
            self.alert("delete-failed", crate::tl_id!("ui.delete"), &messages.join("\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_batch_retry_drops_the_last_pick_but_not_an_unrelated_selection() {
        let t = notecraft_store::testing::TempDir::new("delete-retry");
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        let mut session = Session::new(&t.path().join("notebooks"), settings).expect("session");
        let sample = notecraft_engine::sample::create_sample(&mut session, None).expect("sample");
        let mut app = NoteCraftApp::new(session);
        let retry = &sample.md_page;
        let section = retry.parent().expect("section");
        app.protect_section(section, "passphrase").expect("protect");
        app.unlock_section(section, "passphrase").expect("unlock");
        app.picked_pages = vec![sample.deep_page.clone(), retry.clone()];
        let reviewed = [Target::read(&sample.deep_page).expect("ordinary"), Target::read(retry).expect("protected")];
        let away = t.path().join("away");
        notecraft_store::testing::move_folder(retry, &away).expect("temporarily unavailable");
        app.delete_reviewed(&reviewed, false);
        assert_eq!(app.picked_pages.as_slice(), std::slice::from_ref(retry));
        assert_eq!(app.pick_anchor.as_ref(), Some(retry));
        notecraft_store::testing::move_folder(&away, retry).expect("available again");

        // Deleting a different row must preserve the remaining pick.
        app.delete_reviewed(&[Target::read(&sample.html_page).expect("another page")], false);
        assert!(!sample.html_page.exists());
        assert_eq!(app.picked_pages.as_slice(), std::slice::from_ref(retry));
        assert_eq!(app.pick_anchor.as_ref(), Some(retry));

        app.delete_reviewed(&[Target::read(retry).expect("review again")], false);
        assert!(!retry.exists());
        assert!(app.picked_pages.is_empty(), "the successful retry must leave no stale selection");
        assert!(app.pick_anchor.is_none());
    }
}
