#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Repository tasks, run as `cargo xtask <task>`.
//!
//! ```text
//! ci        the local gate: fmt check, clippy -D warnings, tests, i18n-audit, layers, assets, docs, text, language-count, demo-check.
//!           CI runs more (cargo deny, check-branch, PII, script self-tests, voice and Android
//!           clippy, coverage floor); CONTRIBUTING.md lists the CI-only checks.
//! fmt       cargo fmt --check
//! clippy    cargo clippy --workspace --all-targets -- -D warnings
//! test      cargo test --workspace
//! layers    check that crates only depend on lower layers, and that nothing below the UI uses egui
//! assets    check that every file under assets/ has a row in ATTRIBUTION.md
//! docs      check that relative links in the Markdown files point at files that exist
//! language-count  check that every release packaging check expects the Welcome notebook's real
//!           number of language folders
//! text      check text files: no byte order mark in source, manifests or Markdown, and plain
//!           punctuation (no em or en dashes, no curly quotes) in Markdown, per .agents/TONE.md;
//!           add `--fix` to rewrite those issues
//! i18n-audit check UI string IDs, hard-coded text, and locale catalog coverage (fails on untranslated IDs; ci only reports them)
//! screenshots  regenerate docs/images from the real window with the headless runner
//! coverage  measure coverage, compare platform baselines, or check the 80% line coverage floor;
//!           `--update` writes this run as the new baseline
//! devx-time PHASE -- COMMAND [ARGS...]  measure a build/test command and report timing regressions
//! check-branch [--push]  the branch and history checks of quality levels L1 and L2
//! fmt-staged  cargo fmt --check on the staged Rust files only, without vendor/
//! fmt-pushed  cargo fmt --check on the Rust files the branch changes against origin/main, without vendor/
//! pre-push  run PII and the full CI gate before pushing (opt-in; the pre-push hook runs only the fast checks)
//! commit-msg FILE        the commit message check, for the commit-msg hook
//! version   print the workspace version; `version set X.Y.Z[-pre]` changes it
//! demo [html|cmgfm|both]            build one or both official demo formats (default: both)
//! demo-copy [html|cmgfm] [--replace]  copy one bundled demo format; --replace approves overwriting a changed scratch copy
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

mod coverage;
mod devx_push;
mod devx_timing;
mod i18n_audit;
mod language_count;
mod quality;
mod version;

/// The layer of each workspace crate. A crate may depend only on crates in lower layers.
const LAYERS: &[(&str, u8)] = &[
    ("notecraft-model", 0),
    ("craft-voice-core", 1),
    ("craft-voice-runtime", 3),
    // Copied from craft-libs; depends on no NoteCraft crate (see crates/craft-update/README.md).
    ("craft-update", 0),
    ("notecraft-math", 1),
    ("notecraft-diagram", 1),
    ("notecraft-ink", 1),
    ("notecraft-input-language", 1),
    ("notecraft-onenote", 1),
    ("notecraft-ocr", 1),
    ("notecraft-search", 1),
    ("notecraft-formats", 1),
    ("notecraft-text", 1),
    ("notecraft-proofing", 1),
    ("notecraft-store", 2),
    ("notecraft-import", 3),
    ("notecraft-engine", 4),
    ("notecraft-mcp", 5),
    ("notecraft-ui-egui", 6),
    ("notecraft-setup", 6),
    ("notecraft", 7),
    ("notecraft-web", 7),
    ("notecraft-cli", 7),
    ("notecraft-android", 7),
    // The Kotlin app's native library and its binding generator (mobile-ui/kotlin-android/bridge and bindgen).
    ("notecraft-android-bridge", 7),
    ("notecraft-android-bindgen", 7),
    ("xtask", 7),
    ("notecraft-demo", 7),
    // The OCR lab is a tool, never shipped; like the apps it may use the UI crates.
    // If it moves out of this repository (issue #1007), this entry goes with it.
    ("notecraft-ocr-lab", 7),
];

/// Crates that nothing below the UI layer (6) may depend on.
const UI_ONLY: &[&str] = &["egui", "eframe", "egui_extras", "egui_kittest", "winit", "rfd"];

fn root() -> PathBuf {
    // xtask lives at <root>/xtask, and cargo sets this to its directory.
    let here = std::env::var("CARGO_MANIFEST_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("xtask"));
    here.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

fn cargo(root: &Path, args: &[&str]) -> Result<(), String> {
    println!("$ cargo {}", args.join(" "));
    let status = Command::new("cargo").args(args).current_dir(root).status().map_err(|e| format!("cannot run cargo: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed", args.first().copied().unwrap_or(""))) }
}

/// The real package name in a dependency value, when it renames the key:
/// `alias = { package = "egui", ... }` names `egui`.
fn renamed_package(value: &str) -> Option<String> {
    for (i, _) in value.match_indices("package") {
        let before_ok = i == 0 || matches!(value.as_bytes()[i - 1], b'{' | b',' | b' ' | b'\t');
        let Some(rest) = value[i + "package".len()..].trim_start().strip_prefix('=') else { continue };
        if before_ok && let Some(name) = rest.trim_start().strip_prefix('"') {
            return name.split('"').next().map(str::to_string);
        }
    }
    None
}

/// Whether a table header is a normal-dependencies table: `[dependencies]`,
/// `[target.'cfg(...)'.dependencies]`, or the table form of one entry,
/// `[dependencies.NAME]` / `[target.'cfg(...)'.dependencies.NAME]`, which
/// returns the entry name. Dev and build dependencies are not layer
/// dependencies, in any form.
fn dependency_table(header: &str) -> Option<Option<String>> {
    let inner = header.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner == "dependencies" {
        return Some(None);
    }
    if let Some(name) = inner.strip_prefix("dependencies.") {
        return Some(Some(name.trim().trim_matches('"').trim_matches('\'').to_string()));
    }
    if inner.starts_with("target.") {
        if inner.ends_with(".dependencies") {
            return Some(None);
        }
        if let Some((_, name)) = inner.rsplit_once(".dependencies.") {
            return Some(Some(name.trim().trim_matches('"').trim_matches('\'').to_string()));
        }
    }
    None
}

/// The dependency package names in a Cargo.toml: every normal dependency,
/// plain, target-specific, table-form, dotted (`egui.workspace = true`) and
/// renamed (`alias = { package = "egui" }`). Not dev or build dependencies.
fn dependencies(toml: &str) -> Vec<String> {
    let toml = toml.trim_start_matches('\u{feff}');
    let mut out = Vec::new();
    // The entry whose table we are in, for `[dependencies.NAME]`; a
    // `package = "..."` line inside renames it.
    let mut table_entry: Option<String> = None;
    let mut in_deps = false;
    // Bracket depth of a value that spans lines, so its continuation lines
    // are not read as new entries.
    let mut depth = 0i32;
    let mut pending: Option<String> = None;
    for line in toml.lines() {
        let t = line.trim();
        if depth > 0 {
            depth += t.matches(['{', '[']).count() as i32 - t.matches(['}', ']']).count() as i32;
            if let Some(real) = renamed_package(t) {
                pending = Some(real);
            }
            if depth <= 0
                && let Some(name) = pending.take()
            {
                out.push(name);
            }
            continue;
        }
        if t.starts_with('[') {
            if let Some(name) = table_entry.take() {
                out.push(name);
            }
            match dependency_table(t) {
                Some(entry) => {
                    in_deps = entry.is_none();
                    table_entry = entry;
                }
                None => in_deps = false,
            }
            continue;
        }
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if table_entry.is_some() {
            if t.split('=').next().map(str::trim) == Some("package")
                && let Some(real) = renamed_package(t)
            {
                table_entry = Some(real);
            }
            continue;
        }
        if in_deps && let Some((key, value)) = t.split_once('=') {
            // A dotted key names the dependency first: `egui.workspace = true`.
            let key = key.trim().trim_matches('"').trim_matches('\'');
            let name = renamed_package(value).unwrap_or_else(|| key.split('.').next().unwrap_or(key).trim().to_string());
            depth = value.matches(['{', '[']).count() as i32 - value.matches(['}', ']']).count() as i32;
            if depth > 0 {
                pending = Some(name);
            } else {
                out.push(name);
            }
        }
    }
    if let Some(name) = table_entry {
        out.push(name);
    }
    if let Some(name) = pending {
        out.push(name);
    }
    out
}

fn package_name(toml: &str) -> Option<String> {
    let toml = toml.trim_start_matches('\u{feff}');
    let mut in_pkg = false;
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[package]";
            continue;
        }
        if in_pkg
            && let Some((key, value)) = t.split_once('=')
            && key.trim() == "name"
        {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// The quoted strings of a `key = [ "...", ... ]` array in the `[workspace]`
/// table of the root manifest, which may span lines.
fn workspace_array(toml: &str, key: &str) -> Vec<String> {
    let mut in_workspace = false;
    let mut collecting = false;
    let mut out = Vec::new();
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') && !collecting {
            in_workspace = t == "[workspace]";
            continue;
        }
        if !in_workspace {
            continue;
        }
        if !collecting {
            let Some((k, value)) = t.split_once('=') else { continue };
            if k.trim() != key {
                continue;
            }
            collecting = true;
            let value = value.trim();
            out.extend(value.split('"').skip(1).step_by(2).map(str::to_string));
            if value.contains(']') {
                break;
            }
            continue;
        }
        out.extend(t.split('"').skip(1).step_by(2).map(str::to_string));
        if t.contains(']') {
            break;
        }
    }
    out
}

/// The manifest of every workspace member, from the root manifest's
/// `members` (with `/*` globs expanded and `exclude` honoured), so a crate
/// cannot escape the layer check by living outside `crates/` and `apps/`.
fn member_manifests(root: &Path) -> Result<Vec<PathBuf>, String> {
    let text = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("Cargo.toml: {e}"))?;
    let members = workspace_array(&text, "members");
    if members.is_empty() {
        return Err("Cargo.toml: no workspace members found".into());
    }
    let exclude = workspace_array(&text, "exclude");
    let mut manifests = Vec::new();
    for member in &members {
        if let Some(dir) = member.strip_suffix("/*") {
            let rd = fs::read_dir(root.join(dir)).map_err(|e| format!("{dir}: {e}"))?;
            for entry in rd.filter_map(|e| e.ok()) {
                let rel = format!("{dir}/{}", entry.file_name().to_string_lossy());
                let manifest = entry.path().join("Cargo.toml");
                if manifest.is_file() && !exclude.contains(&rel) {
                    manifests.push(manifest);
                }
            }
        } else {
            manifests.push(root.join(member).join("Cargo.toml"));
        }
    }
    manifests.sort();
    manifests.dedup();
    Ok(manifests)
}

fn layer_of(name: &str) -> Option<u8> {
    LAYERS.iter().find(|(n, _)| *n == name).map(|(_, l)| *l)
}

/// Problems with the dependencies of one crate, given its manifest text.
fn layer_problems(toml: &str) -> Vec<String> {
    let Some(name) = package_name(toml) else {
        return vec!["a Cargo.toml has no [package] name".into()];
    };
    let Some(mine) = layer_of(&name) else {
        return vec![format!("{name}: not listed in xtask LAYERS (add it)")];
    };
    let mut problems = Vec::new();
    for dep in dependencies(toml) {
        if let Some(theirs) = layer_of(&dep) {
            if theirs >= mine {
                problems.push(format!("{name} (layer {mine}) depends on {dep} (layer {theirs}); dependencies must point to lower layers"));
            }
        } else if mine < 6 && UI_ONLY.contains(&dep.as_str()) {
            problems.push(format!("{name} (layer {mine}) depends on {dep}; only the UI layer and apps may use it"));
        }
    }
    problems
}

fn layers(root: &Path) -> Result<(), String> {
    let mut problems = Vec::new();
    let manifests = member_manifests(root)?;
    for m in &manifests {
        let text = fs::read_to_string(m).map_err(|e| format!("{}: {e}", m.display()))?;
        problems.extend(layer_problems(&text));
    }
    println!("layers: checked {} crates", manifests.len());
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

fn generated_root_entry(root: &Path, path: &Path) -> bool {
    if path.parent() != Some(root) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    matches!(name, ".git" | ".phase1" | "dist" | "target" | "out" | "prototypes" | "snapshots" | "my-notebooks")
}

fn files_under(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let meta = fs::symlink_metadata(dir).map_err(|e| format!("inspect {}: {e}", dir.display()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("not a regular source directory: {}", dir.display()));
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read an entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| format!("inspect {}: {e}", path.display()))?;
        // Skip generated root directories before inspecting their contents (such as DMG links).
        // A worktree's .git is a file. Other regular files with these names are still source.
        if generated_root_entry(root, &path) && (kind.is_dir() || path.file_name().is_some_and(|name| name == ".git")) {
            continue;
        }
        if kind.is_dir() {
            files_under(root, &path, out)?;
        } else if kind.is_file() {
            out.push(path);
        } else {
            return Err(format!("cannot validate a source symlink or special file: {}", path.display()));
        }
    }
    Ok(())
}

/// Collect every regular file for an exact directory comparison. Reject links and special files.
fn comparison_files_under(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read an entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| format!("inspect {}: {e}", path.display()))?;
        if kind.is_dir() {
            comparison_files_under(&path, out)?;
        } else if kind.is_file() {
            out.push(path);
        } else {
            return Err(format!("cannot compare a symlink or special file: {}", path.display()));
        }
    }
    Ok(())
}

/// Relative paths (with `/`) of asset files that ATTRIBUTION.md does not mention in backticks.
fn unattributed(attribution: &str, assets: &[String]) -> Vec<String> {
    assets.iter().filter(|a| !attribution.contains(&format!("`{a}`"))).cloned().collect()
}

fn assets(root: &Path) -> Result<(), String> {
    let attribution = fs::read_to_string(root.join("ATTRIBUTION.md")).map_err(|e| format!("ATTRIBUTION.md: {e}"))?;
    let mut files = Vec::new();
    files_under(root, &root.join("assets"), &mut files)?;
    files_under(root, &root.join("docs").join("images"), &mut files)?;
    let rel: Vec<String> = files
        .iter()
        .filter_map(|f| f.strip_prefix(root).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|p| !p.ends_with(".gitkeep"))
        .collect();
    let missing = unattributed(&attribution, &rel);
    println!("assets: {} files, {} without an ATTRIBUTION.md row", rel.len(), missing.len());
    if missing.is_empty() { Ok(()) } else { Err(format!("add a row to ATTRIBUTION.md for:\n  {}", missing.join("\n  "))) }
}

/// Relative link targets in Markdown text: `[text](target)` where the target is not a web
/// address, an anchor, or a mail link. The `#anchor` part is dropped.
fn relative_links(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut rest = line;
        while let Some(i) = rest.find("](") {
            let after = &rest[i + 2..];
            let Some(end) = after.find(')') else { break };
            let target = after[..end].trim();
            rest = &after[end..];
            let target = target.split_whitespace().next().unwrap_or("");
            if target.is_empty() || target.starts_with('#') || target.contains("://") || target.starts_with("mailto:") {
                continue;
            }
            out.push(target.split('#').next().unwrap_or("").to_string());
        }
    }
    out.retain(|t| !t.is_empty());
    out
}

fn docs(root: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    files_under(root, root, &mut files)?;
    // Every Markdown file in the tree is checked, with three exclusions:
    // - The Welcome notebook's content files are laid out by `cargo xtask demo`; their links
    //   are relative to the pages they become, and the generator checks every one against the
    //   built notebook. The built notebook under docs/demo/DemoNotebook is checked here.
    // - `vendor/` holds patched dependencies, not our documentation.
    // - `SKILLS/` holds agent skill files, which cross-reference each other by skill name
    //   and carry example markup; they are not repository documentation links.
    let excluded = [root.join("docs").join("demo").join("scripts").join("content"), root.join("vendor"), root.join("SKILLS")];
    files.retain(|f| !excluded.iter().any(|dir| f.starts_with(dir)));
    let mut problems = BTreeMap::new();
    let mut checked = 0;
    for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "md") && f.is_file()) {
        let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let dir = f.parent().unwrap_or(root);
        for link in relative_links(&text) {
            checked += 1;
            if !dir.join(&link).exists() {
                problems.insert(format!("{} -> {link}", f.strip_prefix(root).unwrap_or(f).display()), ());
            }
        }
    }
    println!("docs: {checked} relative links checked, {} broken", problems.len());
    if problems.is_empty() { Ok(()) } else { Err(format!("broken links:\n  {}", problems.keys().cloned().collect::<Vec<_>>().join("\n  "))) }
}

/// Problems in one text file, given its name and bytes.
fn text_problems(name: &str, bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        out.push(format!("{name}: starts with a byte order mark (save as UTF-8 without BOM)"));
    }
    if name.ends_with(".md") {
        let text = String::from_utf8_lossy(bytes);
        for (c, what) in [
            ('\u{2014}', "an em dash"),
            ('\u{2013}', "an en dash"),
            ('\u{2018}', "a curly quote"),
            ('\u{2019}', "a curly quote"),
            ('\u{201c}', "a curly quote"),
            ('\u{201d}', "a curly quote"),
        ] {
            if text.contains(c) {
                out.push(format!("{name}: contains {what}; use plain ASCII punctuation"));
            }
        }
    }
    out
}

fn fixed_text(name: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut text = String::from_utf8(bytes.to_vec()).map_err(|_| format!("{name}: invalid UTF-8; cannot fix automatically"))?;
    if text.starts_with('\u{FEFF}') {
        text = text.trim_start_matches('\u{FEFF}').to_string();
    }
    if name.ends_with(".md") {
        text = text.replace(['\u{2014}', '\u{2013}'], "-").replace(['\u{2018}', '\u{2019}'], "'").replace(['\u{201C}', '\u{201D}'], "\"");
    }
    Ok(text.into_bytes())
}

fn text(root: &Path, fix: bool) -> Result<(), String> {
    let mut files = Vec::new();
    files_under(root, root, &mut files)?;
    let mut problems = Vec::new();
    let mut n = 0;
    for f in files {
        let rel = f.strip_prefix(root).unwrap_or(&f);
        let name = rel.to_string_lossy().replace('\\', "/");
        if !(name.ends_with(".rs") || name.ends_with(".toml") || name.ends_with(".md")) {
            continue;
        }
        n += 1;
        let bytes = fs::read(&f).map_err(|e| format!("{name}: {e}"))?;
        if fix {
            let updated = fixed_text(&name, &bytes)?;
            if updated != bytes {
                fs::write(&f, updated).map_err(|e| format!("{name}: {e}"))?;
            }
            continue;
        }
        problems.extend(text_problems(&name, &bytes));
    }
    println!("text: {n} files checked, {} problems", problems.len());
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// Regenerates `docs/images` by running scripts/readme-screens.jsonl through the headless
/// runner (`crates/ui-egui/examples/ui_shot.rs`).
fn screenshots(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join("docs").join("images")).map_err(|e| e.to_string())?;
    cargo(root, &["run", "-q", "-p", "notecraft-ui-egui", "--example", "ui_shot", "--", "scripts/readme-screens.jsonl"])?;
    // The README's Home image documents the Brazilian Portuguese UI, while the other
    // screenshots remain in English. Run it separately because ui_shot applies one language
    // to the whole process.
    cargo(root, &["run", "-q", "-p", "notecraft-ui-egui", "--example", "ui_shot", "--", "scripts/readme-ribbon-home-pt-BR.jsonl"])
}

/// Copies one checked-in demo format to the ignored test notebooks folder.
/// The source is read-only; `--replace` is the explicit approval to replace a changed copy.
fn demo_copy(root: &Path, args: &[String]) -> Result<(), String> {
    let mut format: Option<&str> = None;
    let mut replace = false;
    for arg in args {
        match arg.as_str() {
            "html" | "cmgfm" if format.is_none() => format = Some(arg),
            "--replace" if !replace => replace = true,
            _ => return Err(format!("unknown or repeated demo-copy argument '{arg}'. Usage: cargo xtask demo-copy [html|cmgfm] [--replace]")),
        }
    }
    let format = format.unwrap_or("html");
    let source = root.join("docs").join("demo").join("DemoNotebook").join(format);
    if !source.is_dir() {
        return Err(format!("demo source folder is missing: {} (run `cargo xtask demo` first)", source.display()));
    }

    let notebooks = root.join("my-notebooks");
    match fs::symlink_metadata(&notebooks) {
        Ok(meta) if meta.file_type().is_symlink() => return Err(format!("refusing to copy through a symlink: {}", notebooks.display())),
        Ok(meta) if !meta.is_dir() => return Err(format!("not a folder: {}", notebooks.display())),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&notebooks).map_err(|e| format!("create {}: {e}", notebooks.display()))?
        }
        Err(e) => return Err(format!("inspect {}: {e}", notebooks.display())),
    }

    // Each edition has its own local folder, so both can be kept: HTML in welcome-notebook (the default),
    // CMGFM in welcome-notebook-cmgfm.
    let folder_name = if format == "cmgfm" { "welcome-notebook-cmgfm" } else { "welcome-notebook" };
    let target = notebooks.join(folder_name);
    match fs::symlink_metadata(&target) {
        Ok(meta) if meta.file_type().is_symlink() => return Err(format!("refusing to replace a symlink: {}", target.display())),
        Ok(meta) if !meta.is_dir() => return Err(format!("not a folder: {}", target.display())),
        Ok(_) if same_directory(&source, &target)? => {
            println!("{} is already current; scratch copy unchanged", target.display());
            return Ok(());
        }
        Ok(_) if !replace => {
            return Err(format!(
                "scratch demo differs from the official demo at {}; review it, then approve replacement with `cargo xtask demo-copy {format} --replace`",
                target.display()
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("inspect {}: {e}", target.display())),
    }

    let staging = notebooks.join(format!(".demo-copy-{}", std::process::id()));
    if staging.exists() {
        return Err(format!("temporary copy folder already exists: {}", staging.display()));
    }
    fs::create_dir(&staging).map_err(|e| format!("create {}: {e}", staging.display()))?;
    let staged_notebook = staging.join(folder_name);
    if let Err(e) = copy_directory(&source, &staged_notebook) {
        return Err(match fs::remove_dir_all(&staging) {
            Ok(()) => e,
            Err(cleanup) => format!("{e}; partial copy remains at {} because cleanup failed: {cleanup}", staging.display()),
        });
    }

    let backup = staging.join("previous-copy");
    if target.exists()
        && let Err(e) = fs::rename(&target, &backup)
    {
        return Err(match fs::remove_dir_all(&staging) {
            Ok(()) => format!("move existing test copy to staging: {e}"),
            Err(cleanup) => format!(
                "move existing test copy to staging: {e}; temporary folder remains at {} because cleanup failed: {cleanup}",
                staging.display()
            ),
        });
    }
    if let Err(e) = fs::rename(&staged_notebook, &target) {
        if backup.exists()
            && let Err(restore) = fs::rename(&backup, &target)
        {
            return Err(format!(
                "install new test copy failed ({e}); restoring the previous copy also failed ({restore}); it remains at {}",
                backup.display()
            ));
        }
        return Err(match fs::remove_dir_all(&staging) {
            Ok(()) => format!("install new test copy: {e}"),
            Err(cleanup) => {
                format!("install new test copy: {e}; temporary folder remains at {} because cleanup failed: {cleanup}", staging.display())
            }
        });
    }
    fs::remove_dir_all(&staging)
        .map_err(|e| format!("copy is ready at {}, but temporary cleanup failed at {}: {e}", target.display(), staging.display()))?;
    println!("copied {} to {} (source unchanged)", source.display(), target.display());
    Ok(())
}

/// Compares regular directory trees without following symlinks.
fn same_directory(left: &Path, right: &Path) -> Result<bool, String> {
    let mut left_files = Vec::new();
    let mut right_files = Vec::new();
    comparison_files_under(left, &mut left_files)?;
    comparison_files_under(right, &mut right_files)?;
    let relative = |root: &Path, files: &mut Vec<PathBuf>| -> Result<(), String> {
        for file in files.iter_mut() {
            *file = file.strip_prefix(root).map_err(|e| format!("compare {}: {e}", file.display()))?.to_path_buf();
        }
        files.sort();
        Ok(())
    };
    relative(left, &mut left_files)?;
    relative(right, &mut right_files)?;
    if left_files != right_files {
        return Ok(false);
    }
    for rel in left_files {
        let a = fs::read(left.join(&rel)).map_err(|e| format!("read {}: {e}", left.join(&rel).display()))?;
        let b = fs::read(right.join(&rel)).map_err(|e| format!("read {}: {e}", right.join(&rel).display()))?;
        if a != b {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Copies a directory tree without following or reproducing symlinks.
fn copy_directory(source: &Path, target: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(source).map_err(|e| format!("inspect {}: {e}", source.display()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(format!("not a regular directory: {}", source.display()));
    }
    fs::create_dir(target).map_err(|e| format!("create {}: {e}", target.display()))?;
    let entries = fs::read_dir(source).map_err(|e| format!("read {}: {e}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read an entry in {}: {e}", source.display()))?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        let kind = entry.file_type().map_err(|e| format!("inspect {}: {e}", from.display()))?;
        if kind.is_dir() {
            copy_directory(&from, &to)?;
        } else if kind.is_file() {
            fs::copy(&from, &to).map_err(|e| format!("copy {} to {}: {e}", from.display(), to.display()))?;
        } else {
            return Err(format!("refusing to copy a special file: {}", from.display()));
        }
    }
    Ok(())
}

fn run_test(root: &Path, recorder: &mut devx_timing::Recorder) -> Result<(), String> {
    recorder.measure("workspace-tests", || cargo(root, &["test", "--workspace", "--exclude", "notecraft-ui-egui"]))?;
    // Pixel assertions hold the shared renderer for their full test. Semantic UI tests need no
    // renderer and can run concurrently with each other and with the serialized pixel tests.
    recorder.measure("ui-tests", || cargo(root, &["test", "-p", "notecraft-ui-egui"]))
}

/// The local gate, in order. CI runs these and more; the CI-only checks are
/// listed in CONTRIBUTING.md, and a test below keeps that list honest.
const CI_TASKS: &[&str] = &["fmt", "clippy", "test", "i18n-audit", "layers", "assets", "docs", "text", "language-count", "demo-check"];

fn run_ci(root: &Path) -> Result<(), String> {
    let mut recorder = devx_timing::Recorder::new(root, "ci");
    for task in CI_TASKS.iter().copied() {
        println!("\n== {task} ==");
        let result = match task {
            "test" => run_test(root, &mut recorder),
            // Untranslated locale entries are reported but do not block the local gate; the
            // standalone `cargo xtask i18n-audit` (the nightly warning job) fails on them.
            "i18n-audit" => recorder.measure(task, || i18n_audit::run_for_ci(root)),
            _ => recorder.measure(task, || run_task(root, task, &[])),
        };
        if let Err(error) = result {
            recorder.finish(false);
            return Err(format!("{task}: {error}"));
        }
    }
    println!("\nci: all checks passed");
    recorder.finish(true);
    Ok(())
}

fn run_test_with_timing(root: &Path) -> Result<(), String> {
    let mut recorder = devx_timing::Recorder::new(root, "test");
    let result = run_test(root, &mut recorder);
    recorder.finish(result.is_ok());
    result
}

fn run(task: &str, options: &[String]) -> Result<(), String> {
    let root = root();
    match task {
        "ci" if options.is_empty() => run_ci(&root),
        "ci" => Err("usage: cargo xtask ci".into()),
        "test" if options.is_empty() => run_test_with_timing(&root),
        "test" => Err("usage: cargo xtask test".into()),
        "devx-time" => devx_timing::run_timed_command(&root, options),
        "pre-push" if options.is_empty() => devx_push::prepare(&root),
        "pre-push" => Err("usage: cargo xtask pre-push".into()),
        _ => run_task(&root, task, options),
    }
}

/// The OCR checks a developer can run in one command: the OCR lab's unit tests, and, when the
/// models are set (NOTECRAFT_OCR_MODELS, the folder with the two ONNX files), a headless read of the
/// smoke fixtures. Without models the second part is skipped and says so.
fn ocr_check(root: &Path, options: &[String]) -> Result<(), String> {
    if !options.is_empty() {
        return Err("usage: cargo xtask ocr-check".into());
    }
    cargo(root, &["test", "-p", "notecraft-ocr-lab"])?;
    let Some(models) = std::env::var_os("NOTECRAFT_OCR_MODELS") else {
        println!("ocr-check: models not set (NOTECRAFT_OCR_MODELS); skipped the headless read of the smoke fixtures");
        return Ok(());
    };
    let folder = root.join("crates").join("ocr").join("tests").join("fixtures").join("mvp-smoke");
    let folder = folder.to_string_lossy().into_owned();
    let models = models.to_string_lossy().into_owned();
    cargo(root, &["run", "-q", "-p", "notecraft-ocr-lab", "--", "--check", "--folder", &folder, "--models", &models])
}

/// Output of a `git` command, or why it could not run.
fn git_output(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git").args(args).current_dir(root).output().map_err(|e| format!("cannot run git {}: {e}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!("git {} failed", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The Rust files in NUL-separated `git diff --name-only -z` output, without
/// the patched dependencies in `vendor/`: CI's `cargo fmt --all` does not
/// check them either.
fn changed_rs_files(output: &str) -> Vec<String> {
    output.split('\0').filter(|p| p.ends_with(".rs") && !p.starts_with("vendor/")).map(str::to_string).collect()
}

/// `cargo fmt --check` on the given files, or nothing when the list is empty.
fn fmt_files(root: &Path, files: &[String], what: &str) -> Result<(), String> {
    if files.is_empty() {
        println!("fmt: no {what} Rust files to check");
        return Ok(());
    }
    let mut args: Vec<&str> = vec!["fmt", "--", "--check"];
    args.extend(files.iter().map(String::as_str));
    cargo(root, &args)
}

/// `cargo fmt --check` on the staged Rust files only, so another session's
/// unfinished work cannot block a commit.
fn fmt_staged(root: &Path) -> Result<(), String> {
    let output = git_output(root, &["diff", "--cached", "--name-only", "-z", "--diff-filter=ACMR"])?;
    fmt_files(root, &changed_rs_files(&output), "staged")
}

/// `cargo fmt --check` on the Rust files this branch changes against
/// `origin/main`, so another session's unfinished work cannot block a push.
fn fmt_pushed(root: &Path) -> Result<(), String> {
    let base = git_output(root, &["merge-base", "origin/main", "HEAD"]).map(|s| s.trim().to_string()).ok().filter(|b| !b.is_empty());
    let Some(base) = base else {
        println!("fmt-pushed: no origin/main to compare with; checking the whole tree");
        return cargo(root, &["fmt", "--all", "--", "--check"]);
    };
    let output = git_output(root, &["diff", "--name-only", "-z", "--diff-filter=ACMR", &base, "HEAD"])?;
    fmt_files(root, &changed_rs_files(&output), "changed against origin/main")
}

fn run_task(root: &Path, task: &str, options: &[String]) -> Result<(), String> {
    match task {
        "fmt" => cargo(root, &["fmt", "--all", "--", "--check"]),
        "fmt-staged" if options.is_empty() => fmt_staged(root),
        "fmt-staged" => Err("usage: cargo xtask fmt-staged".into()),
        "fmt-pushed" if options.is_empty() => fmt_pushed(root),
        "fmt-pushed" => Err("usage: cargo xtask fmt-pushed".into()),
        "clippy" => cargo(root, &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
        "i18n-audit" => {
            if !options.is_empty() {
                return Err("usage: cargo xtask i18n-audit".into());
            }
            i18n_audit::run(root)
        }
        "layers" => layers(root),
        "assets" => assets(root),
        "language-count" if options.is_empty() => language_count::run(root),
        "language-count" => Err("usage: cargo xtask language-count".into()),
        "docs" => docs(root),
        "text" => {
            let fix = options == ["--fix"];
            if !fix && !options.is_empty() {
                return Err("usage: cargo xtask text [--fix]".into());
            }
            text(root, fix)
        }
        "ocr-check" => ocr_check(root, options),
        "screenshots" => screenshots(root),
        "coverage" => coverage::run(root, options),
        "check-branch" => quality::check_branch(root, options),
        "commit-msg" => match options {
            [file] => quality::commit_msg(Path::new(file)),
            _ => Err("usage: cargo xtask commit-msg FILE".into()),
        },
        // The Welcome notebook (docs/demo/DemoNotebook) from its content, and the check that
        // the checked-in copy is current.
        "demo" => {
            // cargo xtask demo [html|cmgfm|both] [--copy html|cmgfm]: builds the editions chosen, then
            // copies one edition (HTML by default) into the local dev copy my-notebooks/welcome-notebook.
            let mut selection = "both".to_string();
            let mut copy = vec!["html".to_string()];
            let usage = "usage: cargo xtask demo [html|cmgfm|both] [--copy html|cmgfm|both] (defaults: both, --copy html)";
            let mut rest = options.iter();
            if let Some(first) = options.first().filter(|f| !f.starts_with("--")) {
                if !["html", "cmgfm", "both"].contains(&first.as_str()) {
                    return Err(usage.into());
                }
                selection = first.clone();
                rest.next();
            }
            while let Some(arg) = rest.next() {
                match (arg.as_str(), rest.next()) {
                    ("--copy", Some(format)) if format == "both" => copy = vec!["html".to_string(), "cmgfm".to_string()],
                    ("--copy", Some(format)) if ["html", "cmgfm"].contains(&format.as_str()) => copy = vec![format.clone()],
                    _ => return Err(usage.into()),
                }
            }
            cargo(root, &["run", "--quiet", "-p", "notecraft-demo", "--", "build", &selection])?;
            // The scratch copy is replaced from docs/demo: the source is the one truth.
            for format in copy {
                demo_copy(root, &[format, "--replace".into()])?;
            }
            Ok(())
        }
        "demo-check" => cargo(root, &["run", "--quiet", "-p", "notecraft-demo", "--", "check"]),
        "demo-copy" => Err("demo-copy accepts options; use `cargo xtask demo-copy [html|cmgfm] [--replace]`".into()),
        other => Err(format!(
            "unknown task '{other}'. Tasks: ci fmt fmt-staged fmt-pushed clippy test i18n-audit layers assets docs text language-count screenshots coverage check-branch pre-push commit-msg version demo demo-check demo-copy devx-time"
        )),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let task = args.first().cloned().unwrap_or_else(|| "ci".into());
    let repo_root = root();
    let result = match task.as_str() {
        "version" => version::run(&repo_root, &args[1..]),
        "demo-copy" => demo_copy(&repo_root, &args[1..]),
        _ => run(&task, &args[1..]),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_TREE_ID: AtomicU64 = AtomicU64::new(0);

    fn create_test_tree(parent: &Path, mut next_name: impl FnMut() -> String) -> std::io::Result<PathBuf> {
        loop {
            let path = parent.join(next_name());
            match fs::create_dir(&path) {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    struct TestTree(PathBuf);

    impl TestTree {
        fn new() -> Self {
            let path = create_test_tree(&std::env::temp_dir(), || {
                let id = NEXT_TEST_TREE_ID.fetch_add(1, Ordering::Relaxed);
                format!("notecraft-xtask-{}-{id}", std::process::id())
            })
            .expect("create test tree");
            Self(path)
        }
    }

    impl Drop for TestTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const MODEL: &str = "[package]\nname = \"notecraft-model\"\n\n[dependencies]\n";
    const GOOD_STORE: &str = "[package]\nname = \"notecraft-store\"\n[dependencies]\nnotecraft-model = { workspace = true }\nnotecraft-formats = { workspace = true }\n[dev-dependencies]\negui_kittest = { workspace = true }\n";

    #[test]
    fn test_tree_creation_retries_a_name_collision() {
        let parent = TestTree::new();
        fs::create_dir(parent.0.join("occupied")).expect("reserve first test tree name");
        let mut names = ["occupied", "available"].into_iter();

        let created = create_test_tree(&parent.0, || names.next().expect("test name").to_owned()).expect("create a tree after collision");

        assert_eq!(created, parent.0.join("available"));
    }

    #[test]
    fn generated_exclusions_apply_only_at_repository_root() {
        let tree = TestTree::new();
        for name in ["dist", "out", "target", "snapshots", ".phase1"] {
            assert!(generated_root_entry(&tree.0, &tree.0.join(name)));
            assert!(!generated_root_entry(&tree.0, &tree.0.join("docs").join(name)));
            assert!(!generated_root_entry(&tree.0, &tree.0.join("assets").join(name)));
        }
        assert!(!generated_root_entry(&tree.0, &tree.0.join("docs")));
    }

    #[test]
    fn walker_includes_nested_source_directories_with_generated_names() {
        let tree = TestTree::new();
        let nested = tree.0.join("docs/out");
        fs::create_dir_all(&nested).expect("nested docs");
        fs::write(nested.join("page.md"), "[link](missing.md)").expect("page");
        let mut files = Vec::new();
        files_under(&tree.0, &tree.0, &mut files).expect("walk source");
        assert_eq!(files, vec![nested.join("page.md")]);
        assert!(text(&tree.0, false).is_ok());
        fs::write(nested.join("page.md"), "bad \u{2014} punctuation").expect("bad text");
        assert!(text(&tree.0, false).is_err(), "nested generated names must not bypass text checks");
    }

    #[cfg(unix)]
    #[test]
    fn walker_rejects_source_file_symlinks() {
        let tree = TestTree::new();
        fs::write(tree.0.join("source.md"), "source").expect("source");
        std::os::unix::fs::symlink("source.md", tree.0.join("linked.md")).expect("file link");
        assert!(files_under(&tree.0, &tree.0, &mut Vec::new()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn walker_rejects_source_directory_symlinks() {
        let tree = TestTree::new();
        fs::create_dir(tree.0.join("docs")).expect("docs");
        std::os::unix::fs::symlink("docs", tree.0.join("linked")).expect("directory link");
        assert!(files_under(&tree.0, &tree.0, &mut Vec::new()).is_err());
        assert!(files_under(&tree.0, &tree.0.join("linked"), &mut Vec::new()).is_err());
    }

    #[test]
    fn walker_excludes_generated_root_directories() {
        let tree = TestTree::new();
        for name in [".git", ".phase1", "dist", "target", "out", "prototypes", "snapshots", "my-notebooks"] {
            let generated = tree.0.join(name);
            fs::create_dir(&generated).expect("generated directory");
            fs::write(generated.join("not-source.md"), "generated").expect("generated file");
            #[cfg(unix)]
            std::os::unix::fs::symlink("/Applications", generated.join("Applications")).expect("DMG link");
        }
        let mut files = Vec::new();
        files_under(&tree.0, &tree.0, &mut files).expect("skip generated trees");
        assert!(files.is_empty());
    }

    #[test]
    fn walker_preserves_regular_files_with_generated_names() {
        let tree = TestTree::new();
        let source = tree.0.join("out");
        fs::write(&source, "source").expect("source file");
        let mut files = Vec::new();
        files_under(&tree.0, &tree.0, &mut files).expect("walk regular file");
        assert_eq!(files, vec![source]);
    }

    #[test]
    fn directory_comparison_sees_nested_files_even_with_generated_names() {
        let tree = TestTree::new();
        let left = tree.0.join("left");
        let right = tree.0.join("right");
        fs::create_dir_all(left.join("snapshots")).expect("left");
        fs::create_dir_all(right.join("snapshots")).expect("right");
        fs::write(left.join("snapshots/page.md"), "original").expect("source file");
        fs::write(right.join("snapshots/page.md"), "changed").expect("target file");
        assert_eq!(same_directory(&left, &right), Ok(false));
    }

    #[cfg(unix)]
    #[test]
    fn directory_comparison_rejects_an_extra_symlink() {
        let tree = TestTree::new();
        let left = tree.0.join("left");
        let right = tree.0.join("right");
        fs::create_dir(&left).expect("left");
        fs::create_dir(&right).expect("right");
        fs::write(left.join("page.md"), "same").expect("left page");
        fs::write(right.join("page.md"), "same").expect("right page");
        std::os::unix::fs::symlink("page.md", right.join("extra.md")).expect("extra link");
        assert!(same_directory(&left, &right).is_err());
    }

    #[test]
    fn reads_package_and_dependencies() {
        assert_eq!(package_name(MODEL).as_deref(), Some("notecraft-model"));
        assert_eq!(dependencies(GOOD_STORE), vec!["notecraft-model", "notecraft-formats"], "dev-dependencies are not layer dependencies");
    }

    #[test]
    fn an_upward_dependency_is_a_problem() {
        let bad = "[package]\nname = \"notecraft-model\"\n[dependencies]\nnotecraft-store = { workspace = true }\n";
        assert_eq!(layer_problems(bad).len(), 1);
        let same = "[package]\nname = \"notecraft-store\"\n[dependencies]\nnotecraft-store = { workspace = true }\n";
        assert_eq!(layer_problems(same).len(), 1, "a crate may not depend on its own layer");
        assert!(layer_problems(GOOD_STORE).is_empty());
    }

    #[test]
    fn egui_below_the_ui_layer_is_a_problem() {
        let bad = "[package]\nname = \"notecraft-engine\"\n[dependencies]\negui = { workspace = true }\n";
        assert_eq!(layer_problems(bad).len(), 1);
        let ok = "[package]\nname = \"notecraft-ui-egui\"\n[dependencies]\negui = { workspace = true }\nnotecraft-engine = { workspace = true }\n";
        assert!(layer_problems(ok).is_empty());
    }

    #[test]
    fn an_unlisted_crate_is_reported() {
        assert_eq!(layer_problems("[package]\nname = \"mystery\"\n").len(), 1);
        assert_eq!(layer_problems("no package here").len(), 1);
    }

    #[test]
    fn attribution_rows_are_matched_by_path() {
        let a = "| `assets/brand/a.png` | x |\n";
        assert_eq!(unattributed(a, &["assets/brand/a.png".into(), "assets/brand/b.png".into()]), vec!["assets/brand/b.png"]);
    }

    #[test]
    fn finds_relative_links_only() {
        let md = "See [a](docs/a.md), [b](https://x.test), [c](#top), [d](../e.md#sec \"title\") and ![i](img/x.png).\n```\n[no](not/a/link.md)\n```\n[mail](mailto:a@b.c)\n";
        assert_eq!(relative_links(md), vec!["docs/a.md", "../e.md", "img/x.png"]);
    }

    #[test]
    fn text_rules() {
        assert!(text_problems("a.rs", b"fn main() {}").is_empty());
        assert_eq!(text_problems("a.toml", &[0xEF, 0xBB, 0xBF, b'x']).len(), 1);
        assert_eq!(text_problems("a.md", "a \u{2014} b".as_bytes()).len(), 1);
        assert_eq!(text_problems("a.md", "\u{201c}quoted\u{201d}".as_bytes()).len(), 2);
        assert!(text_problems("a.rs", "// \u{2014} allowed in source".as_bytes()).is_empty(), "only Markdown is held to plain punctuation");
    }

    #[test]
    fn text_fix_rewrites_bom_and_markdown_punctuation() {
        let fixed = fixed_text("a.md", "\u{FEFF}a \u{2014} \u{2018}quote\u{2019}".as_bytes()).expect("valid UTF-8");
        assert_eq!(fixed, b"a - 'quote'");
        let source = fixed_text("a.rs", "// \u{2014}".as_bytes()).expect("valid UTF-8");
        assert_eq!(source, "// \u{2014}".as_bytes());
    }

    #[test]
    fn the_layer_table_covers_every_crate_of_this_repo() {
        let root = root();
        let manifests = member_manifests(&root).expect("workspace members");
        assert!(manifests.len() >= 8, "found {} crates", manifests.len());
        assert!(
            manifests.iter().any(|m| m.to_string_lossy().replace('\\', "/").ends_with("tools/ocr-lab/Cargo.toml")),
            "the OCR lab is a workspace member and must be scanned: {manifests:?}"
        );
        for m in manifests {
            let text = fs::read_to_string(&m).expect("manifest");
            let name = package_name(&text).expect("name");
            assert!(layer_of(&name).is_some(), "{name} is missing from LAYERS");
        }
    }

    #[test]
    fn every_dependency_form_is_read() {
        let toml = "[package]\nname = \"notecraft-store\"\n\
            [dependencies]\nnotecraft-model = { workspace = true }\n\
            egui.workspace = true\n\
            alias = { package = \"rfd\", workspace = true }\n\
            [target.'cfg(windows)'.dependencies]\nnotecraft-engine = { workspace = true }\n\
            [dependencies.winit]\nworkspace = true\n\
            [target.'cfg(unix)'.dependencies.eframe]\nworkspace = true\n\
            [dev-dependencies]\negui_kittest = { workspace = true }\n\
            [target.'cfg(windows)'.dev-dependencies]\nnotecraft-mcp = { workspace = true }\n\
            [build-dependencies]\nnotecraft-engine = { workspace = true }\n";
        assert_eq!(
            dependencies(toml),
            vec!["notecraft-model", "egui", "rfd", "notecraft-engine", "winit", "eframe"],
            "target, table-form, dotted and renamed dependencies count; dev and build do not"
        );
        // Each form is a layer problem for a crate below the UI layer.
        assert_eq!(layer_problems(toml).len(), 5, "{:?}", layer_problems(toml));
        let renamed_table = "[package]\nname = \"notecraft-store\"\n[dependencies.pretty]\npackage = \"egui\"\nworkspace = true\n";
        assert_eq!(dependencies(renamed_table), vec!["egui"]);
        assert_eq!(layer_problems(renamed_table).len(), 1);
    }

    #[test]
    fn layers_scans_every_workspace_member() {
        let tree = TestTree::new();
        fs::write(tree.0.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/*\", \"tools/ocr-lab\"]\nexclude = [\"crates/placeholder\"]\n")
            .expect("root manifest");
        for (dir, name, deps) in [
            ("crates/model", "notecraft-model", ""),
            ("crates/placeholder", "mystery", "egui = { workspace = true }\n"),
            ("tools/ocr-lab", "notecraft-ocr-lab", "eframe = { workspace = true }\nnotecraft-ui-egui = { workspace = true }\n"),
        ] {
            fs::create_dir_all(tree.0.join(dir)).expect("member folder");
            fs::write(tree.0.join(dir).join("Cargo.toml"), format!("[package]\nname = \"{name}\"\n[dependencies]\n{deps}")).expect("member manifest");
        }
        assert_eq!(layers(&tree.0), Ok(()), "the tool counts as an app; the excluded placeholder is not a member");
        // A member that is not in LAYERS fails, wherever it lives.
        fs::write(tree.0.join("tools/ocr-lab/Cargo.toml"), "[package]\nname = \"mystery-tool\"\n[dependencies]\neframe = { workspace = true }\n")
            .expect("unlisted tool");
        assert!(layers(&tree.0).is_err());
    }

    #[test]
    fn docs_checks_markdown_outside_docs() {
        let tree = TestTree::new();
        for dir in ["packaging", "SKILLS/example", "vendor/dep", "crates/model"] {
            fs::create_dir_all(tree.0.join(dir)).expect("folder");
        }
        fs::write(tree.0.join("packaging/guide.md"), "[ok](../crates/model/README.md)").expect("good link");
        fs::write(tree.0.join("crates/model/README.md"), "readme").expect("readme");
        // The documented exclusions do not fail the gate.
        fs::write(tree.0.join("SKILLS/example/SKILL.md"), "[skill](other-skill)").expect("skill file");
        fs::write(tree.0.join("vendor/dep/README.md"), "[gone](missing.md)").expect("vendored readme");
        assert_eq!(docs(&tree.0), Ok(()));
        fs::write(tree.0.join("packaging/guide.md"), "[gone](missing.md)").expect("broken link");
        let err = docs(&tree.0).expect_err("a broken link outside docs/ fails");
        assert!(err.contains("guide.md"), "{err}");
    }

    #[test]
    fn changed_rs_files_keeps_only_rust_files() {
        assert_eq!(changed_rs_files("a.rs\0b.md\0crates/x/c.rs\0"), vec!["a.rs".to_string(), "crates/x/c.rs".to_string()]);
        assert!(changed_rs_files("").is_empty());
        assert!(changed_rs_files("README.md\0").is_empty());
    }

    #[test]
    fn changed_rs_files_leaves_out_vendored_code_as_ci_does() {
        // `cargo fmt --all`, which CI runs, does not visit `vendor/`: a branch
        // that changes a patched dependency must pass here too.
        assert!(changed_rs_files("vendor/winit/src/lib.rs\0").is_empty());
        // Only the folder at the root is vendored code.
        let ours = ["crates/x/vendor/a.rs", "vendored/b.rs"];
        assert_eq!(changed_rs_files("vendor/winit/src/lib.rs\0crates/x/vendor/a.rs\0vendored/b.rs\0"), ours);
    }

    #[test]
    fn this_repository_passes_its_own_layer_check() {
        assert_eq!(layers(&root()), Ok(()));
    }

    #[test]
    fn git_runs_every_hook_on_linux_and_macos() {
        // Git skips a hook without the executable bit there, and only prints a hint. The mode is
        // read from the index, so this also holds on Windows, where files have no such bit.
        let staged = git_output(&root(), &["ls-files", "--stage", ".githooks"]).expect("the hooks' modes");
        for name in ["pre-commit", "commit-msg", "pre-push"] {
            assert!(staged.lines().any(|hook| hook.ends_with(&format!("\t.githooks/{name}"))), "{name} is missing: {staged}");
        }
        for hook in staged.lines() {
            assert!(hook.starts_with("100755 "), "run `git update-index --chmod=+x` on this hook: {hook}");
        }
    }

    #[test]
    fn the_ci_only_checks_are_documented() {
        // `cargo xtask ci` is the local gate, not the whole of CI. Every
        // CI-only check stays named in CONTRIBUTING.md so a green local run
        // is never mistaken for a green pull request. Add a CI job, add it
        // here and there.
        let contributing = fs::read_to_string(root().join("CONTRIBUTING.md")).expect("CONTRIBUTING.md");
        for check in ["cargo deny", "check-branch", "PII scan", "script self-tests", "voice feature", "Android clippy", "coverage floor"] {
            assert!(contributing.contains(check), "CONTRIBUTING.md does not list the CI-only check: {check}");
            assert!(!CI_TASKS.contains(&check), "{check} is in the local gate; take it off the CI-only list");
        }
    }
}
