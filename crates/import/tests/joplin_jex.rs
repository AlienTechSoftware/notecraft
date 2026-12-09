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
