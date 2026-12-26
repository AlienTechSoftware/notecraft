use notecraft_import::Existing;
use notecraft_import::joplin::{JoplinOptions, import_jex};
use notecraft_model::{NodeKind, PageFormat};
use notecraft_store::testing::TempDir;
use notecraft_store::tree::{child_dirs, page_file, read_node};
use std::fs::{self, File};
use std::path::Path;
use tar::{Builder, Header};

fn append_tar_bytes(builder: &mut Builder<File>, path: &str, bytes: &[u8]) {
    let mut header = Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder.append_data(&mut header, path, bytes).expect("append tar entry");
}

fn joplin_folder(id: &str, title: &str, parent_id: &str) -> String {
    format!("{title}\n\nid: {id}\nparent_id: {parent_id}\ntype_: 2\n")
}

fn joplin_note(id: &str, title: &str, body: &str, parent_id: &str, is_todo: u8, todo_completed: u64) -> String {
    format!(
        "{title}\n\n{body}\n\nid: {id}\nparent_id: {parent_id}\nis_todo: {is_todo}\ntodo_completed: {todo_completed}\nmarkup_language: 1\ntype_: 1\n"
    )
}

fn joplin_resource(id: &str, title: &str, filename: &str, ext: &str, mime: &str) -> String {
    format!("{title}\n\nid: {id}\nmime: {mime}\nfilename: {filename}\nfile_extension: {ext}\ntype_: 4\n")
}

fn joplin_tag(id: &str, title: &str) -> String {
    format!("{title}\n\nid: {id}\ntype_: 5\n")
}

fn joplin_note_tag(id: &str, note_id: &str, tag_id: &str) -> String {
    format!("\n\nid: {id}\nnote_id: {note_id}\ntag_id: {tag_id}\ntype_: 6\n")
}

fn write_sample_jex(path: &Path) {
    let file = File::create(path).expect("create jex");
    let mut builder = Builder::new(file);

    let f_work = "11111111111111111111111111111111";
    let f_proj = "22222222222222222222222222222222";
    let n_kickoff = "33333333333333333333333333333333";
    let n_todo = "44444444444444444444444444444444";
    let r_png = "55555555555555555555555555555555";
    let r_txt = "66666666666666666666666666666666";
    let t_imp = "77777777777777777777777777777777";
    let nt_1 = "88888888888888888888888888888888";

    append_tar_bytes(&mut builder, &format!("{f_work}.md"), joplin_folder(f_work, "Work", "").as_bytes());
    append_tar_bytes(&mut builder, &format!("{f_proj}.md"), joplin_folder(f_proj, "Projects", f_work).as_bytes());

    let body = "## Agenda\n\n- Review design\n- [x] Confirm scope\n\n![Diagram](:/55555555555555555555555555555555)\n\nSee [Spec](:/66666666666666666666666666666666).\n";
    append_tar_bytes(&mut builder, &format!("{n_kickoff}.md"), joplin_note(n_kickoff, "Kickoff", body, f_proj, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{n_todo}.md"), joplin_note(n_todo, "Checklist", "Buy cables", f_work, 1, 0).as_bytes());

    append_tar_bytes(&mut builder, &format!("{r_png}.md"), joplin_resource(r_png, "diagram.png", "diagram.png", "png", "image/png").as_bytes());
    append_tar_bytes(&mut builder, &format!("resources/{r_png}.png"), b"\x89PNG\r\n\x1a\nFAKEPNG");

    append_tar_bytes(&mut builder, &format!("{r_txt}.md"), joplin_resource(r_txt, "spec.txt", "spec.txt", "txt", "text/plain").as_bytes());
    append_tar_bytes(&mut builder, &format!("resources/{r_txt}.txt"), b"hello spec");

    append_tar_bytes(&mut builder, &format!("{t_imp}.md"), joplin_tag(t_imp, "important").as_bytes());
    append_tar_bytes(&mut builder, &format!("{nt_1}.md"), joplin_note_tag(nt_1, n_kickoff, t_imp).as_bytes());

    builder.finish().expect("finish jex");
}

fn find_child(parent: &Path, title: &str, kind: NodeKind) -> Option<std::path::PathBuf> {
    child_dirs(parent).into_iter().find(|d| read_node(d).is_some_and(|n| n.kind == kind && n.title == title))
}

#[test]
fn imports_notebooks_sections_pages_and_resources_in_cmgfm() {
    let tmp = TempDir::new("joplin_cmgfm");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    write_sample_jex(&jex);

    let mut opts = JoplinOptions::new(&jex, &dest);
    opts.format = PageFormat::Cmgfm;
    let report = import_jex(&opts, &mut |_| {}).expect("import jex");

    assert_eq!(report.notebooks_made, 1);
    assert_eq!(report.sections_imported, 2);
    assert_eq!(report.pages, 2);
    assert_eq!(report.images, 1);
    assert_eq!(report.files, 1);

    let nb = find_child(&dest, "Work", NodeKind::Notebook).expect("Work notebook");
    let projects = find_child(&nb, "Projects", NodeKind::Section).expect("Projects section");
    let notes_sec = find_child(&nb, "Notes", NodeKind::Section).expect("Notes section for direct note");

    let kickoff = find_child(&projects, "Kickoff", NodeKind::Page).expect("Kickoff page");
    let (fmt, page_path) = page_file(&kickoff).expect("page file");
    assert_eq!(fmt, PageFormat::Cmgfm);
    let md = fs::read_to_string(&page_path).expect("read md");
    assert!(md.contains("## Agenda"), "{md}");
    assert!(md.contains("assets/diagram.png"), "{md}");
    assert!(md.contains("assets/spec.txt"), "{md}");
    assert!(!md.contains(":/55555555"), "{md}");
    assert!(kickoff.join("assets").join("diagram.png").is_file());
    assert!(kickoff.join("assets").join("spec.txt").is_file());

    let checklist = find_child(&notes_sec, "Checklist", NodeKind::Page).expect("Checklist page");
    let (_, checklist_path) = page_file(&checklist).expect("checklist file");
    let checklist_md = fs::read_to_string(&checklist_path).expect("read checklist");
    assert!(checklist_md.contains("[ ]"), "{checklist_md}");
}

#[test]
fn imports_into_html_format() {
    let tmp = TempDir::new("joplin_html");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    write_sample_jex(&jex);

    let mut opts = JoplinOptions::new(&jex, &dest);
    opts.format = PageFormat::Html;
    let report = import_jex(&opts, &mut |_| {}).expect("import html");
    assert_eq!(report.pages, 2);

    let nb = find_child(&dest, "Work", NodeKind::Notebook).expect("Work notebook");
    let projects = find_child(&nb, "Projects", NodeKind::Section).expect("Projects section");
    let kickoff = find_child(&projects, "Kickoff", NodeKind::Page).expect("Kickoff page");
    let (fmt, page_path) = page_file(&kickoff).expect("page file");
    assert_eq!(fmt, PageFormat::Html);
    let html = fs::read_to_string(&page_path).expect("read html");
    assert!(html.contains("<h2>Agenda</h2>"), "{html}");
    assert!(html.contains("assets/diagram.png"), "{html}");
    assert!(html.contains("assets/spec.txt"), "{html}");
}

#[test]
fn dry_run_writes_nothing() {
    let tmp = TempDir::new("joplin_dry");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    write_sample_jex(&jex);

    let mut opts = JoplinOptions::new(&jex, &dest);
    opts.dry_run = true;
    let report = import_jex(&opts, &mut |_| {}).expect("dry run");
    assert_eq!(report.pages, 2);
    assert!(child_dirs(&dest).is_empty());
}

#[test]
fn existing_skip_and_replace_work() {
    let tmp = TempDir::new("joplin_existing");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    write_sample_jex(&jex);

    let opts = JoplinOptions::new(&jex, &dest);
    let first = import_jex(&opts, &mut |_| {}).expect("first");
    assert_eq!(first.pages, 2);

    let mut skip_opts = JoplinOptions::new(&jex, &dest);
    skip_opts.existing = Existing::Skip;
    let skipped = import_jex(&skip_opts, &mut |_| {}).expect("skip");
    assert_eq!(skipped.pages, 0);
    assert!(!skipped.skipped.is_empty());

    let mut replace_opts = JoplinOptions::new(&jex, &dest);
    replace_opts.existing = Existing::Replace;
    let replaced = import_jex(&replace_opts, &mut |_| {}).expect("replace");
    assert_eq!(replaced.pages, 2);
    assert_eq!(child_dirs(&dest).len(), 1);
}

#[test]
fn missing_jex_returns_error() {
    let tmp = TempDir::new("joplin_missing");
    let opts = JoplinOptions::new(tmp.path().join("nope.jex"), tmp.path());
    assert!(import_jex(&opts, &mut |_| {}).is_err());
}

#[test]
fn dry_run_respects_existing_skip_policy() {
    let tmp = TempDir::new("joplin_dry_skip");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    write_sample_jex(&jex);

    let opts = JoplinOptions::new(&jex, &dest);
    let first = import_jex(&opts, &mut |_| {}).expect("first");
    assert_eq!(first.pages, 2);

    let mut dry_skip = JoplinOptions::new(&jex, &dest);
    dry_skip.dry_run = true;
    dry_skip.existing = Existing::Skip;
    let report = import_jex(&dry_skip, &mut |_| {}).expect("dry skip");
    assert_eq!(report.pages, 0);
    assert_eq!(report.notebooks_made, 0);
    assert_eq!(report.skipped.len(), 1);
}

#[test]
fn code_blocks_and_inline_code_keep_literal_resource_ids() {
    let tmp = TempDir::new("joplin_code_literal");
    let jex = tmp.path().join("code.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");

    let file = File::create(&jex).expect("create jex");
    let mut builder = Builder::new(file);
    let f_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let n_id = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let r_id = "cccccccccccccccccccccccccccccccc";
    let body =
        format!("Literal `![x](:/{r_id})` in inline code and [`code_link`](:/{r_id}).\n\n```markdown\n![x](:/{r_id})\n```\n\n![Real](:/{r_id})\n");
    append_tar_bytes(&mut builder, &format!("{f_id}.md"), joplin_folder(f_id, "CodeTest", "").as_bytes());
    append_tar_bytes(&mut builder, &format!("{n_id}.md"), joplin_note(n_id, "Note", &body, f_id, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{r_id}.md"), joplin_resource(r_id, "diagram.png", "diagram.png", "png", "image/png").as_bytes());
    append_tar_bytes(&mut builder, &format!("resources/{r_id}.png"), b"\x89PNG\r\n\x1a\nFAKEPNG");
    builder.finish().expect("finish");

    let mut opts = JoplinOptions::new(&jex, &dest);
    opts.format = PageFormat::Cmgfm;
    let report = import_jex(&opts, &mut |_| {}).expect("import");
    assert_eq!(report.images, 1);

    let nb = find_child(&dest, "CodeTest", NodeKind::Notebook).expect("nb");
    let sec = find_child(&nb, "Notes", NodeKind::Section).expect("sec");
    let page = find_child(&sec, "Note", NodeKind::Page).expect("page");
    let (_, page_path) = page_file(&page).expect("page file");
    let md = fs::read_to_string(&page_path).expect("read md");
    assert!(md.contains(&format!("`![x](:/{r_id})`")), "{md}");
    assert!(md.contains("[`code_link`](assets/diagram.png)"), "{md}");
    assert!(md.contains(&format!("```markdown\n![x](:/{r_id})\n```")), "{md}");
    assert!(md.contains("![Real](assets/diagram.png)"), "{md}");
}

#[test]
fn missing_resource_blob_is_counted_while_note_link_is_not() {
    let tmp = TempDir::new("joplin_missing_res");
    let jex = tmp.path().join("missing_res.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");

    let file = File::create(&jex).expect("create jex");
    let mut builder = Builder::new(file);
    let f_id = "11111111111111111111111111111111";
    let n_id = "22222222222222222222222222222222";
    let r_missing = "33333333333333333333333333333333";
    let n_other = "44444444444444444444444444444444";
    let body = format!("[Broken](:/{r_missing}) and [Other note](:/{n_other})\n");
    append_tar_bytes(&mut builder, &format!("{f_id}.md"), joplin_folder(f_id, "ResTest", "").as_bytes());
    append_tar_bytes(&mut builder, &format!("{n_id}.md"), joplin_note(n_id, "Links", &body, f_id, 0, 0).as_bytes());
    append_tar_bytes(
        &mut builder,
        &format!("{r_missing}.md"),
        joplin_resource(r_missing, "lost.pdf", "lost.pdf", "pdf", "application/pdf").as_bytes(),
    );
    builder.finish().expect("finish");

    let opts = JoplinOptions::new(&jex, &dest);
    let report = import_jex(&opts, &mut |_| {}).expect("import");
    assert_eq!(report.missing_resources, 1);
}

#[test]
fn root_folder_matching_archive_stem_and_orphan_notes_do_not_collide() {
    let tmp = TempDir::new("joplin_same_stem");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");

    let file = File::create(&jex).expect("create jex");
    let mut builder = Builder::new(file);
    let f_id = "11111111111111111111111111111111";
    let n1 = "22222222222222222222222222222222";
    let n2 = "33333333333333333333333333333333";
    append_tar_bytes(&mut builder, &format!("{f_id}.md"), joplin_folder(f_id, "sample", "").as_bytes());
    append_tar_bytes(&mut builder, &format!("{n1}.md"), joplin_note(n1, "InFolder", "hello", f_id, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{n2}.md"), joplin_note(n2, "Orphan", "world", "", 0, 0).as_bytes());
    builder.finish().expect("finish");

    let opts = JoplinOptions::new(&jex, &dest);
    let report = import_jex(&opts, &mut |_| {}).expect("import");
    assert_eq!(report.notebooks_made, 2);
    assert_eq!(report.pages, 2);
    assert!(report.skipped.is_empty());
    assert_eq!(child_dirs(&dest).len(), 2);
}

#[test]
fn cancelled_replace_preserves_original_notebook() {
    let tmp = TempDir::new("joplin_cancel_replace");
    let jex = tmp.path().join("sample.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    write_sample_jex(&jex);

    let first = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("first");
    assert_eq!(first.pages, 2);

    let orig_nb = find_child(&dest, "Work", NodeKind::Notebook).expect("orig Work");
    let orig_id = read_node(&orig_nb).expect("orig node").id;
    let projects = find_child(&orig_nb, "Projects", NodeKind::Section).expect("orig Projects");
    let kickoff = find_child(&projects, "Kickoff", NodeKind::Page).expect("orig Kickoff");
    let (_, kickoff_path) = page_file(&kickoff).expect("orig kickoff file");
    let mut sentinel_html = fs::read_to_string(&kickoff_path).expect("read kickoff");
    sentinel_html.push_str("\n<!-- SENTINEL_ORIGINAL_CONTENT -->\n");
    fs::write(&kickoff_path, &sentinel_html).expect("write sentinel");

    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cancel_in_cb = std::sync::Arc::clone(&cancel);
    let mut replace_opts = JoplinOptions::new(&jex, &dest);
    replace_opts.existing = Existing::Replace;
    replace_opts.cancelled = Some(cancel);

    let report = import_jex(&replace_opts, &mut |ev| {
        if matches!(ev, notecraft_import::joplin::JoplinEvent::Note { .. }) {
            cancel_in_cb.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .expect("cancelled replace");
    assert!(report.cancelled);
    assert_eq!(report.notebooks_made, 0);
    assert_eq!(report.sections_imported, 0);
    assert_eq!(report.pages, 0);

    // Original Work notebook must still exist with its original ID and sentinel content.
    let after_nb = find_child(&dest, "Work", NodeKind::Notebook).expect("Work after cancel");
    assert_eq!(read_node(&after_nb).expect("after node").id, orig_id);
    let after_projects = find_child(&after_nb, "Projects", NodeKind::Section).expect("Projects after cancel");
    let after_kickoff = find_child(&after_projects, "Kickoff", NodeKind::Page).expect("Kickoff after cancel");
    let (_, after_kickoff_path) = page_file(&after_kickoff).expect("after kickoff file");
    let after_content = fs::read_to_string(&after_kickoff_path).expect("read after kickoff");
    assert!(after_content.contains("SENTINEL_ORIGINAL_CONTENT"), "{after_content}");
    assert_eq!(child_dirs(&dest).len(), 1);
}

fn hex_id(n: u32) -> String {
    format!("{n:032x}")
}

#[test]
fn one_notebook_failing_does_not_stop_the_archive_or_drop_the_report() {
    let tmp = TempDir::new("joplin_one_bad_notebook");
    let jex = tmp.path().join("three.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    let mut builder = Builder::new(File::create(&jex).expect("create jex"));
    for (id, title) in [(1, "Alpha"), (2, "Beta"), (3, "Gamma")] {
        let id = hex_id(id);
        append_tar_bytes(&mut builder, &format!("{id}.md"), joplin_folder(&id, title, "").as_bytes());
    }
    for (id, parent, title) in [(4, 1, "First"), (5, 2, "Partial"), (6, 2, "Break here"), (7, 3, "Last")] {
        let id = hex_id(id);
        append_tar_bytes(&mut builder, &format!("{id}.md"), joplin_note(&id, title, "hello", &hex_id(parent), 0, 0).as_bytes());
    }
    builder.finish().expect("finish jex");

    // Fail after Beta has already written its first page. Replacing just its isolated
    // section directory with a file causes a real create failure on all platforms,
    // even as root; cleanup and later notebooks are still writable.
    let report = import_jex(&JoplinOptions::new(&jex, &dest), &mut |ev| {
        if let notecraft_import::joplin::JoplinEvent::Note { title: "Break here", .. } = ev {
            let beta = child_dirs(&dest)
                .into_iter()
                .find(|p| {
                    read_node(p)
                        .is_some_and(|n| n.kind == NodeKind::Notebook && n.title.starts_with("Joplin partial ") && n.title.ends_with(": Beta"))
                })
                .expect("Beta started");
            let section = find_child(&beta, "Notes", NodeKind::Section).expect("Beta section");
            assert!(find_child(&section, "Partial", NodeKind::Page).is_some());
            fs::remove_dir_all(&section).expect("break test section");
            File::create(&section).expect("replace section with file");
        }
    })
    .expect("the importer returns a report");
    assert_eq!(report.notebooks_made, 2);
    assert_eq!(report.pages, 2, "failed notebook's partial counts are not committed");
    assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
    assert_eq!(report.skipped[0].label, "Beta");
    assert!(report.skipped[0].reason.contains("could not be imported"), "{}", report.skipped[0].reason);
    assert!(report.to_string().contains("Beta"));
    assert!(find_child(&dest, "Alpha", NodeKind::Notebook).is_some());
    assert!(find_child(&dest, "Beta", NodeKind::Notebook).is_none());
    let gamma = find_child(&dest, "Gamma", NodeKind::Notebook).expect("Gamma was imported after Beta");
    let notes = find_child(&gamma, "Notes", NodeKind::Section).expect("Gamma section");
    assert!(find_child(&notes, "Last", NodeKind::Page).is_some());
}

#[test]
fn folders_in_a_parent_cycle_are_imported_not_dropped() {
    let tmp = TempDir::new("joplin_parent_cycle");
    let jex = tmp.path().join("cycle.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");

    let file = File::create(&jex).expect("create jex");
    let mut builder = Builder::new(file);
    let (root, a, b, leaf) = (hex_id(1), hex_id(2), hex_id(3), hex_id(7));
    append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Root", "").as_bytes());
    append_tar_bytes(&mut builder, &format!("{a}.md"), joplin_folder(&a, "Alpha", &b).as_bytes());
    append_tar_bytes(&mut builder, &format!("{b}.md"), joplin_folder(&b, "Beta", &a).as_bytes());
    // Alphabetically first, but not itself a member of the parent cycle.
    append_tar_bytes(&mut builder, &format!("{leaf}.md"), joplin_folder(&leaf, "Aardvark", &b).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(8)), joplin_note(&hex_id(8), "LeafNote", "four", &leaf, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(4)), joplin_note(&hex_id(4), "RootNote", "one", &root, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(5)), joplin_note(&hex_id(5), "NoteA", "two", &a, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(6)), joplin_note(&hex_id(6), "NoteB", "three", &b, 0, 0).as_bytes());
    builder.finish().expect("finish jex");

    let report = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("import cycle");
    assert_eq!(report.pages, 4);
    assert_eq!(report.notebooks_made, 2);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);

    // The cycle is entered at Alpha, the first of the two by title, and Beta
    // hangs under it. The edge back from Beta to Alpha is cut, so each note
    // appears exactly once.
    let alpha = find_child(&dest, "Alpha", NodeKind::Notebook).expect("Alpha notebook");
    let alpha_notes = find_child(&alpha, "Notes", NodeKind::Section).expect("Alpha notes section");
    assert!(find_child(&alpha_notes, "NoteA", NodeKind::Page).is_some());
    let beta = find_child(&alpha, "Beta", NodeKind::SectionGroup).expect("Beta group");
    let beta_notes = find_child(&beta, "Notes", NodeKind::Section).expect("Beta notes section");
    assert!(find_child(&beta_notes, "NoteB", NodeKind::Page).is_some());
    let aardvark = find_child(&beta, "Aardvark", NodeKind::Section).expect("leaf remains under Beta");
    assert!(find_child(&aardvark, "LeafNote", NodeKind::Page).is_some());
    assert!(find_child(&dest, "Aardvark", NodeKind::Notebook).is_none(), "no duplicate leaf notebook");
}

#[test]
fn folder_nesting_past_the_cap_is_reported_as_skipped() {
    for cycle in [false, true] {
        let tmp = TempDir::new("joplin_deep_folders");
        let jex = tmp.path().join("deep.jex");
        let dest = tmp.path().join("notebooks");
        fs::create_dir_all(&dest).expect("mkdir dest");

        // Eighty folders in a single chain, one note in each. The notebook folder
        // and the 64 levels under it import; the 15 folders below that are
        // reported as skipped instead of recursing without bound.
        let file = File::create(&jex).expect("create jex");
        let mut builder = Builder::new(file);
        for i in 0..80u32 {
            let parent = if i == 0 { if cycle { hex_id(80) } else { String::new() } } else { hex_id(i) };
            append_tar_bytes(&mut builder, &format!("{}.md", hex_id(i + 1)), joplin_folder(&hex_id(i + 1), "F", &parent).as_bytes());
            append_tar_bytes(
                &mut builder,
                &format!("{}.md", hex_id(1000 + i)),
                joplin_note(&hex_id(1000 + i), "N", "deep", &hex_id(i + 1), 0, 0).as_bytes(),
            );
        }
        builder.finish().expect("finish jex");

        let mut opts = JoplinOptions::new(&jex, &dest);
        opts.dry_run = true;
        let report = import_jex(&opts, &mut |_| {}).expect("dry run deep chain or cycle");
        assert_eq!(report.notebooks_made, 1);
        assert_eq!(report.pages, 65);
        assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
        assert!(report.skipped[0].reason.contains("nested too deeply, 15 notes left out"), "{}", report.skipped[0].reason);
    }
}

#[test]
fn self_parent_notebook_does_not_duplicate_its_notes_or_descendants() {
    let tmp = TempDir::new("joplin_self_parent");
    let jex = tmp.path().join("self.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    let mut builder = Builder::new(File::create(&jex).expect("jex"));
    let (a, b) = (hex_id(1), hex_id(2));
    append_tar_bytes(&mut builder, &format!("{a}.md"), joplin_folder(&a, "Self", &a).as_bytes());
    append_tar_bytes(&mut builder, &format!("{b}.md"), joplin_folder(&b, "Child", &a).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(3)), joplin_note(&hex_id(3), "One", "one", &a, 0, 0).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(4)), joplin_note(&hex_id(4), "Two", "two", &b, 0, 0).as_bytes());
    builder.finish().expect("finish jex");
    let report = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("import");
    assert_eq!(report.pages, 2);
    let root = find_child(&dest, "Self", NodeKind::Notebook).expect("self notebook");
    assert!(find_child(&root, "Self", NodeKind::SectionGroup).is_none());
    assert!(find_child(&root, "Child", NodeKind::Section).is_some());
}

#[test]
fn deep_omission_counts_match_the_filter_and_survive_a_zero_note_plan() {
    let tmp = TempDir::new("joplin_filtered_depth");
    let jex = tmp.path().join("depth.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    let mut builder = Builder::new(File::create(&jex).expect("jex"));
    for i in 0..80u32 {
        let parent = if i == 0 { String::new() } else { hex_id(i) };
        let title = if i == 65 {
            "Märker"
        } else if i == 66 {
            "Nested"
        } else {
            "F"
        };
        append_tar_bytes(&mut builder, &format!("{}.md", hex_id(i + 1)), joplin_folder(&hex_id(i + 1), title, &parent).as_bytes());
        let note = if i == 0 {
            "Shallow"
        } else if i == 79 {
            "Deep matching"
        } else {
            "Other"
        };
        append_tar_bytes(
            &mut builder,
            &format!("{}.md", hex_id(1000 + i)),
            joplin_note(&hex_id(1000 + i), note, "body", &hex_id(i + 1), 0, 0).as_bytes(),
        );
    }
    builder.finish().expect("finish jex");
    let mut opts = JoplinOptions::new(&jex, &dest);
    opts.dry_run = true;
    opts.only = vec!["Shallow".into()];
    let report = import_jex(&opts, &mut |_| {}).expect("shallow match");
    assert_eq!(report.pages, 1);
    assert!(report.skipped.is_empty());
    opts.only.push("Deep matching".into());
    let report = import_jex(&opts, &mut |_| {}).expect("shallow and deep matches");
    assert_eq!(report.pages, 1);
    assert_eq!(report.skipped.len(), 1);
    assert!(report.skipped[0].reason.contains("1 note left out"));
    opts.only = vec!["MÄRKER NESTED".into()];
    let err = import_jex(&opts, &mut |_| {}).expect_err("only deep matches");
    assert!(err.contains("14 notes left out"), "{err}");
}

#[test]
fn recovered_root_does_not_steal_an_existing_orphan_notebook_title() {
    let tmp = TempDir::new("joplin_recover_orphan_title");
    let jex = tmp.path().join("Recovered.jex");
    let dest = tmp.path().join("notebooks");
    fs::create_dir_all(&dest).expect("mkdir dest");
    for recover in [false, true] {
        let mut builder = Builder::new(File::create(&jex).expect("jex"));
        append_tar_bytes(&mut builder, &format!("{}.md", hex_id(2)), joplin_note(&hex_id(2), "Orphan", "orphan", "", 0, 0).as_bytes());
        if recover {
            let root = hex_id(1);
            append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Recovered", &root).as_bytes());
            append_tar_bytes(&mut builder, &format!("{}.md", hex_id(3)), joplin_note(&hex_id(3), "Recovered note", "cycle", &root, 0, 0).as_bytes());
        }
        builder.finish().expect("finish archive");
        let report = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("import");
        assert_eq!(report.pages, 1);
    }
    let original = find_child(&dest, "Recovered", NodeKind::Notebook).expect("original fallback");
    let original_notes = find_child(&original, "Notes", NodeKind::Section).expect("original notes");
    assert!(find_child(&original_notes, "Orphan", NodeKind::Page).is_some());
    let recovered = find_child(&dest, "Recovered (2)", NodeKind::Notebook).expect("recovered root got a new title");
    let recovered_notes = find_child(&recovered, "Notes", NodeKind::Section).expect("recovered notes");
    assert!(find_child(&recovered_notes, "Recovered note", NodeKind::Page).is_some());
    assert!(find_child(&recovered_notes, "Orphan", NodeKind::Page).is_none());
    assert_eq!(child_dirs(&dest).len(), 2);
}

#[test]
fn depth_truncation_never_replaces_the_wrong_notebook_or_discards_original_edits() {
    for partial in [false, true] {
        let tmp = TempDir::new("joplin_depth_title_collision");
        let jex = tmp.path().join("collision.jex");
        let dest = tmp.path().join("notebooks");
        fs::create_dir_all(&dest).expect("mkdir dest");
        let (first, second) = (hex_id(1), hex_id(2));
        for deep in [false, true] {
            let mut builder = Builder::new(File::create(&jex).expect("jex"));
            // Distinct source titles normalize to the same destination title, in this order.
            append_tar_bytes(&mut builder, &format!("{first}.md"), joplin_folder(&first, "Case  Name", "").as_bytes());
            append_tar_bytes(&mut builder, &format!("{second}.md"), joplin_folder(&second, "Case Name", "").as_bytes());
            if !deep || partial {
                append_tar_bytes(
                    &mut builder,
                    &format!("{}.md", hex_id(100)),
                    joplin_note(&hex_id(100), "First page", if deep { "new" } else { "original sentinel" }, &first, 0, 0).as_bytes(),
                );
            }
            let second_title = if deep { "Second new" } else { "Second old" };
            append_tar_bytes(
                &mut builder,
                &format!("{}.md", hex_id(101)),
                joplin_note(&hex_id(101), second_title, "second", &second, 0, 0).as_bytes(),
            );
            if deep {
                let mut parent = first.clone();
                for i in 0..65u32 {
                    let folder = hex_id(1_000 + i);
                    append_tar_bytes(&mut builder, &format!("{folder}.md"), joplin_folder(&folder, "Deep", &parent).as_bytes());
                    parent = folder;
                }
                append_tar_bytes(
                    &mut builder,
                    &format!("{}.md", hex_id(102)),
                    joplin_note(&hex_id(102), "Omitted", "deep", &parent, 0, 0).as_bytes(),
                );
            }
            builder.finish().expect("finish archive");
            let mut opts = JoplinOptions::new(&jex, &dest);
            if deep {
                opts.existing = Existing::Replace;
            }
            let report = import_jex(&opts, &mut |_| {}).expect("import");
            if deep {
                assert_eq!(report.pages, 1, "only complete second root may be replaced");
                assert!(report.skipped.iter().any(|s| s.reason.contains("1 note left out")));
                if partial {
                    assert!(report.skipped.iter().any(|s| s.reason.contains("replacement withheld")));
                }
            } else {
                assert_eq!(report.pages, 2);
            }
        }
        let original = find_child(&dest, "Case Name", NodeKind::Notebook).expect("first notebook kept");
        let notes = find_child(&original, "Notes", NodeKind::Section).expect("first notes");
        let saved = find_child(&notes, "First page", NodeKind::Page).expect("original page kept");
        let (_, file) = page_file(&saved).expect("page file");
        assert!(fs::read_to_string(file).expect("read original").contains("original sentinel"));
        let second = find_child(&dest, "Case Name (2)", NodeKind::Notebook).expect("second root still owns suffix");
        let notes = find_child(&second, "Notes", NodeKind::Section).expect("second notes");
        assert!(find_child(&notes, "Second new", NodeKind::Page).is_some());
        assert!(find_child(&notes, "Second old", NodeKind::Page).is_none());
        assert_eq!(child_dirs(&dest).len(), 2);
    }
}

#[test]
fn recovered_title_collision_requires_explicit_keep_and_can_be_retried() {
    let tmp = TempDir::new("joplin_recovered_collision");
    let jex = tmp.path().join("cycle.jex");
    let dest = tmp.path().join("notebooks");
    let existing = notecraft_store::ops::create_notebook(&dest, "Recovered", None, &notecraft_store::Settings::default_location()).expect("existing");
    let original_id = read_node(&existing).expect("existing node").id;
    let root = hex_id(1);
    let mut builder = Builder::new(File::create(&jex).expect("jex"));
    append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Recovered", &root).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(2)), joplin_note(&hex_id(2), "Cycle note", "body", &root, 0, 0).as_bytes());
    builder.finish().expect("finish archive");
    let mut opts = JoplinOptions::new(&jex, &dest);
    for mode in [Existing::Skip, Existing::Replace] {
        opts.existing = mode;
        let report = import_jex(&opts, &mut |_| {}).expect("report");
        assert_eq!(report.pages, 0);
        assert!(report.skipped[0].reason.contains("unrelated notebook"));
        assert_eq!(read_node(&existing).expect("original kept").id, original_id);
        assert_eq!(child_dirs(&dest).len(), 1);
    }
    opts.existing = Existing::Keep;
    assert_eq!(import_jex(&opts, &mut |_| {}).expect("keep").pages, 1);
    opts.existing = Existing::Skip;
    let report = import_jex(&opts, &mut |_| {}).expect("retry recovered root");
    assert_eq!(report.pages, 0);
    assert_eq!(report.skipped[0].reason, "already in the destination");
    assert_eq!(read_node(&existing).expect("original kept").id, original_id);
    assert_eq!(child_dirs(&dest).len(), 2);
}

#[test]
fn partial_first_import_cannot_match_the_completed_notebook_on_retry() {
    let tmp = TempDir::new("joplin_partial_retry");
    let jex = tmp.path().join("deep.jex");
    let dest = tmp.path().join("notebooks");
    let root = hex_id(1);
    for deep in [true, false] {
        let mut builder = Builder::new(File::create(&jex).expect("jex"));
        append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Work", "").as_bytes());
        let mut parent = root.clone();
        if deep {
            for i in 0..65u32 {
                let folder = hex_id(1_000 + i);
                append_tar_bytes(&mut builder, &format!("{folder}.md"), joplin_folder(&folder, "Deep", &parent).as_bytes());
                parent = folder;
            }
        }
        append_tar_bytes(&mut builder, &format!("{}.md", hex_id(2)), joplin_note(&hex_id(2), "Shallow", "body", &root, 0, 0).as_bytes());
        append_tar_bytes(&mut builder, &format!("{}.md", hex_id(3)), joplin_note(&hex_id(3), "Deep", "body", &parent, 0, 0).as_bytes());
        builder.finish().expect("finish archive");
        let report = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("import");
        if deep {
            assert_eq!(report.pages, 1);
            assert!(report.skipped.iter().any(|s| s.reason.contains("partial import retained")));
            assert!(find_child(&dest, "Work", NodeKind::Notebook).is_none());
            assert_eq!(child_dirs(&dest).len(), 1);
            let repeated = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("retry unchanged");
            assert_eq!(repeated.pages, 0);
            assert!(repeated.skipped.iter().any(|s| s.reason.contains("previous partial import")));
            assert_eq!(child_dirs(&dest).len(), 1, "no duplicate salvage copy");
        } else {
            assert_eq!(report.pages, 2);
            assert!(report.skipped.is_empty());
            let completed = find_child(&dest, "Work", NodeKind::Notebook).expect("completed");
            let notes = find_child(&completed, "Notes", NodeKind::Section).expect("notes");
            assert!(find_child(&notes, "Deep", NodeKind::Page).is_some());
            assert_eq!(child_dirs(&dest).len(), 2, "partial copy should be preserved separately");
        }
    }
}

#[test]
fn failed_cleanup_does_not_leave_a_completed_title() {
    let tmp = TempDir::new("joplin_cleanup_retry");
    let jex = tmp.path().join("fail.jex");
    let dest = tmp.path().join("notebooks");
    let root = hex_id(1);
    let mut builder = Builder::new(File::create(&jex).expect("jex"));
    append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Work", "").as_bytes());
    for (id, title) in [(2, "First"), (3, "Second")] {
        append_tar_bytes(&mut builder, &format!("{}.md", hex_id(id)), joplin_note(&hex_id(id), title, "body", &root, 0, 0).as_bytes());
    }
    builder.finish().expect("finish archive");
    let retained = dest.join("retained-partial");
    let mut obstruction = None;
    let report = import_jex(&JoplinOptions::new(&jex, &dest), &mut |ev| {
        if let notecraft_import::joplin::JoplinEvent::Note { title: "Second", .. } = ev {
            let stage =
                child_dirs(&dest).into_iter().find(|path| read_node(path).is_some_and(|n| n.title.starts_with("Joplin partial "))).expect("stage");
            let notes = find_child(&stage, "Notes", NodeKind::Section).expect("notes");
            assert!(find_child(&notes, "First", NodeKind::Page).is_some());
            // Retain the partially written notebook but make its old destination
            // a regular file. Both the next page write and notebook cleanup fail.
            fs::rename(&stage, &retained).expect("move partial");
            File::create(&stage).expect("obstruct old path");
            obstruction = Some(stage);
        }
    })
    .expect("report");
    assert_eq!(report.pages, 0);
    assert!(report.skipped[0].reason.contains("could not remove partial notebook"));
    assert!(find_child(&dest, "Work", NodeKind::Notebook).is_none());
    fs::remove_file(obstruction.expect("obstruction")).expect("unblock");
    let retry = import_jex(&JoplinOptions::new(&jex, &dest), &mut |_| {}).expect("retry");
    assert_eq!(retry.pages, 2);
    assert!(retry.skipped.is_empty());
    assert!(find_child(&dest, "Work", NodeKind::Notebook).is_some());
    assert!(retained.is_dir(), "failed cleanup's partial notebook remains available");
}

#[test]
fn replace_cannot_retire_a_successor_that_appears_during_import() {
    let tmp = TempDir::new("joplin_replace_successor");
    let jex = tmp.path().join("cycle.jex");
    let dest = tmp.path().join("notebooks");
    let root = hex_id(1);
    let mut builder = Builder::new(File::create(&jex).expect("jex"));
    append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Work", &root).as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(2)), joplin_note(&hex_id(2), "Note", "body", &root, 0, 0).as_bytes());
    builder.finish().expect("finish archive");
    let mut opts = JoplinOptions::new(&jex, &dest);
    assert_eq!(import_jex(&opts, &mut |_| {}).expect("initial").pages, 1);
    let original = find_child(&dest, "Work", NodeKind::Notebook).expect("initial");
    let before = read_node(&original).expect("original node").id;
    let retired = tmp.path().join("retired-original");
    let mut successor_id = None;
    opts.existing = Existing::Replace;
    let report = import_jex(&opts, &mut |ev| {
        if let notecraft_import::joplin::JoplinEvent::Note { title: "Note", .. } = ev {
            fs::rename(&original, &retired).expect("retire original");
            let successor =
                notecraft_store::ops::create_notebook(&dest, "Work", None, &notecraft_store::Settings::default_location()).expect("successor");
            assert_eq!(successor, original);
            fs::write(successor.join(".notecraft-joplin-recovered"), &root).expect("successor provenance");
            successor_id = Some(read_node(&successor).expect("successor node").id);
        }
    })
    .expect("report");
    assert_eq!(report.pages, 0);
    assert!(report.skipped.iter().any(|s| s.reason.contains("original notebook changed during import")));
    assert_eq!(read_node(&original).expect("successor kept").id, successor_id.expect("successor"));
    assert_eq!(read_node(&retired).expect("original kept").id, before);
    assert_eq!(child_dirs(&dest).len(), 2, "completed replacement retained under its partial title");
}

#[test]
fn ready_but_unpublished_notebook_blocks_an_accidental_duplicate() {
    let tmp = TempDir::new("joplin_ready_retry");
    let jex = tmp.path().join("ready.jex");
    let dest = tmp.path().join("notebooks");
    let root = hex_id(1);
    let mut builder = Builder::new(File::create(&jex).expect("jex"));
    append_tar_bytes(&mut builder, &format!("{root}.md"), joplin_folder(&root, "Work", "").as_bytes());
    append_tar_bytes(&mut builder, &format!("{}.md", hex_id(2)), joplin_note(&hex_id(2), "Note", "body", &root, 0, 0).as_bytes());
    builder.finish().expect("finish archive");
    let pending = notecraft_store::ops::create_notebook_with_initial_title(
        &dest,
        "Work",
        "Joplin partial test: Work",
        None,
        &notecraft_store::Settings::default_location(),
    )
    .expect("retained copy");
    fs::write(pending.join(".notecraft-joplin-partial"), "ready\nWork").expect("previous ready marker");
    let mut opts = JoplinOptions::new(&jex, &dest);
    let report = import_jex(&opts, &mut |_| {}).expect("report");
    assert_eq!(report.pages, 0);
    assert!(report.skipped[0].reason.contains("previous partial import"));
    assert_eq!(child_dirs(&dest).len(), 1);
    opts.existing = Existing::Keep;
    assert_eq!(import_jex(&opts, &mut |_| {}).expect("explicit keep").pages, 1);
    assert_eq!(child_dirs(&dest).len(), 2);
}
