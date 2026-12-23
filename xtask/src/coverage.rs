//! `cargo xtask coverage`: line, function and region coverage with cargo-llvm-cov,
//! compared with this platform's baseline in `docs/coverage.json`.
//!
//! Each platform has its own baseline, because code for one platform only (Windows' keyboard
//! layouts, for one) counts only where it is built. A run is compared with its own platform and
//! nothing else, so a Linux run never reports the Windows-only code as lost.
//!
//! A drop is a warning, never a failure: it is printed, shown as an annotation on GitHub and
//! written to the job summary, and the task still succeeds. `--update` writes this run as the
//! baseline for this platform and leaves the others alone, so a change that raises coverage
//! carries the new figure in the same pull request and git keeps the history. In CI the
//! comparison reads the baseline from the base ref (`--report-existing --base <ref>`), not
//! the working tree, so a change cannot silence its own drop by lowering the baseline.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the baseline lives, from the repository root.
pub const BASELINE: &str = "docs/coverage.json";

/// How many percentage points a figure may fall before it is reported. Smaller moves are
/// noise from tests that take a different path from run to run.
const SLACK: f64 = 0.5;

/// The platforms the README shows a badge for. One with no baseline reads "not measured", so
/// the gap is in plain sight rather than left out.
const PLATFORMS: [&str; 3] = ["windows", "linux", "macos"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Share {
    pub covered: u64,
    pub count: u64,
}

impl Share {
    fn percent(self) -> f64 {
        if self.count == 0 { 100.0 } else { one_decimal(100.0 * self.covered as f64 / self.count as f64) }
    }
}

#[derive(Debug, PartialEq)]
pub struct Summary {
    pub lines: Share,
    pub functions: Share,
    pub regions: Share,
    /// Lines per crate, keyed `crates/engine` or `apps/notecraft`.
    pub crates: BTreeMap<String, Share>,
}

fn one_decimal(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn share(v: &Value) -> Share {
    Share { covered: v["covered"].as_u64().unwrap_or(0), count: v["count"].as_u64().unwrap_or(0) }
}

/// `crates/engine` for `.../crates/engine/src/session.rs`, and `android` for the Android crate
/// at the top of its own folder. Other files outside `crates/` and `apps/` count towards the
/// total only.
fn crate_of(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if path.contains("/android/src/") {
        return Some("android".to_string());
    }
    for top in ["crates", "apps"] {
        let marker = format!("/{top}/");
        if let Some(i) = path.rfind(&marker) {
            let name = path[i + marker.len()..].split('/').next().filter(|n| !n.is_empty())?;
            return Some(format!("{top}/{name}"));
        }
    }
    None
}

/// Reads the JSON summary cargo-llvm-cov writes (LLVM's export format).
pub fn summarize(report: &Value) -> Result<Summary, String> {
    let data = report["data"].get(0).ok_or("the coverage report has no data")?;
    let totals = &data["totals"];
    let mut crates: BTreeMap<String, Share> = BTreeMap::new();
    for file in data["files"].as_array().into_iter().flatten() {
        let Some(key) = file["filename"].as_str().and_then(crate_of) else { continue };
        let s = share(&file["summary"]["lines"]);
        let entry = crates.entry(key).or_default();
        entry.covered += s.covered;
        entry.count += s.count;
    }
    Ok(Summary { lines: share(&totals["lines"]), functions: share(&totals["functions"]), regions: share(&totals["regions"]), crates })
}

/// One platform's baseline for this summary.
pub fn platform_entry(s: &Summary, measured: Value) -> Value {
    let crates: Map<String, Value> = s.crates.iter().map(|(k, v)| (k.clone(), json!({"lines": v.percent(), "count": v.count}))).collect();
    json!({
        "measured": measured,
        "total": {"lines": s.lines.percent(), "functions": s.functions.percent(), "regions": s.regions.percent()},
        "crates": crates,
    })
}

/// The whole file with `entry` as the baseline for `platform`. The other platforms' baselines
/// are kept; a file in any other shape is replaced.
pub fn with_platform(existing: Option<&Value>, platform: &str, entry: Value) -> Value {
    let mut platforms = existing.and_then(|e| e["platforms"].as_object()).cloned().unwrap_or_default();
    platforms.insert(platform.to_string(), entry);
    let badges: Map<String, Value> = PLATFORMS
        .iter()
        .map(|p| {
            let shown = platforms.get(*p).and_then(|e| e["total"]["lines"].as_f64()).map_or("not measured".to_string(), |l| format!("{l:.1}%"));
            ((*p).to_string(), json!(shown))
        })
        .collect();
    json!({
        "about": "Test coverage of the workspace per platform, from `cargo xtask coverage --update`. A run is compared with its own platform; CI warns on a pull request that lowers it by more than 0.5 points and does not block. `badges` feeds the README. See docs/testing.md.",
        "badges": badges,
        "platforms": platforms,
    })
}

/// One sentence per figure that fell by more than `SLACK` since `baseline`, one platform's entry.
pub fn drops(baseline: &Value, now: &Summary) -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |what: String, before: Option<f64>, after: f64| {
        if let Some(before) = before
            && before - after > SLACK
        {
            out.push(format!("{what} coverage fell from {before:.1}% to {after:.1}%"));
        }
    };
    for (name, s) in [("line", now.lines), ("function", now.functions), ("region", now.regions)] {
        let key = format!("{name}s");
        check(format!("total {name}"), baseline["total"][&key].as_f64(), s.percent());
    }
    for (krate, s) in &now.crates {
        check(format!("{krate} line"), baseline["crates"][krate]["lines"].as_f64(), s.percent());
    }
    out
}

fn table(s: &Summary, platform: &str) -> String {
    let mut t = format!("Platform: {platform}\n\n| Crate | Lines | Covered |\n|---|---:|---:|\n");
    let mut rows: Vec<_> = s.crates.iter().collect();
    rows.sort_by_key(|(_, s)| std::cmp::Reverse(s.count));
    for (k, v) in rows {
        t.push_str(&format!("| {k} | {} | {:.1}% |\n", v.count, v.percent()));
    }
    t.push_str(&format!(
        "| **total** | {} | **{:.1}%** (functions {:.1}%, regions {:.1}%) |\n",
        s.lines.count,
        s.lines.percent(),
        s.functions.percent(),
        s.regions.percent()
    ));
    t
}

/// The first line a command prints, or an empty string.
fn first_line(program: &str, args: &[&str], root: &Path) -> String {
    Command::new(program)
        .args(args)
        .current_dir(root)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().next().map(str::to_string))
        .unwrap_or_default()
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|_| root.join("target"))
}

fn check_floor(report: &Value) -> Result<(), String> {
    let lines = &report["data"][0]["totals"]["lines"];
    let (Some(covered), Some(count)) = (lines["covered"].as_u64(), lines["count"].as_u64()) else {
        return Err("coverage evidence unavailable: the report has no total line counts".into());
    };
    if count == 0 || covered > count {
        return Err("coverage evidence unavailable: invalid total line counts".into());
    }
    // No platform name: CI checks every platform's report on one Linux runner, which prints
    // the platform before each check.
    let measurement = format!("Total line coverage: {covered}/{count} lines ({:.3}%)", 100.0 * covered as f64 / count as f64);
    if u128::from(covered) * 5 < u128::from(count) * 4 {
        return Err(format!("{measurement} is below the 80% floor"));
    }
    println!("{measurement} meets the 80% floor");
    Ok(())
}

fn read_report(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn run(root: &Path, options: &[String]) -> Result<(), String> {
    let report_path = target_dir(root).join("coverage-summary.json");
    if let [option, rest @ ..] = options
        && option == "--report-existing"
    {
        // `--base <ref>` compares against that ref's baseline instead of the
        // working tree's, so a pull request cannot silence the drop warning
        // by lowering `docs/coverage.json` in the same change.
        let (platform, base) = report_options(rest)?;
        return report(root, &read_report(&report_path)?, None, platform, base);
    }
    let update = match options {
        [] => false,
        [o] if o == "--update" => true,
        [o] if o == "--check-floor" => {
            let report = read_report(&report_path).map_err(|e| format!("coverage evidence unavailable: {e}"))?;
            return check_floor(&report);
        }
        _ => return Err("usage: cargo xtask coverage [--update | --check-floor | --report-existing [--platform NAME] [--base <ref>]]".into()),
    };
    let tool = first_line("cargo", &["llvm-cov", "--version"], root);
    if tool.is_empty() {
        return Err(
            "cargo-llvm-cov is not installed. Install it with: rustup component add llvm-tools && cargo install cargo-llvm-cov --locked".into()
        );
    }
    if let Some(dir) = report_path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    let report_arg = report_path.to_string_lossy().into_owned();
    // Pixel tests serialize access to the shared renderer within each test binary.
    // Include the UI suite in the workspace run so all tests share the same build graph.
    crate::cargo(root, &["llvm-cov", "--locked", "--workspace", "--exclude", "xtask", "--json", "--summary-only", "--output-path", &report_arg])?;
    report(root, &read_report(&report_path)?, update.then_some(tool.as_str()), std::env::consts::OS, None)
}

/// One platform's entry in a baseline file, when the file has one.
fn platform_baseline<'a>(file: Option<&'a Value>, platform: &str) -> Option<&'a Value> {
    file.map(|f| &f["platforms"][platform]).filter(|b| b.is_object())
}

/// The baseline a run is compared with: the base ref's entry when there is
/// one, else the working tree's. Preferring the base is the point: the
/// working copy is the one a change can lower to hide its own drop.
fn comparison_baseline<'a>(working: Option<&'a Value>, base: Option<&'a Value>, platform: &str) -> Option<&'a Value> {
    platform_baseline(base, platform).or_else(|| platform_baseline(working, platform))
}

/// The baseline file as of a git ref, or why it could not be read.
fn baseline_at(root: &Path, base: &str) -> Result<Value, String> {
    let output = Command::new("git")
        .args(["show", &format!("{base}:{BASELINE}")])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git show: {e}"))?;
    if !output.status.success() {
        return Err(format!("git show {base}:{BASELINE} failed"));
    }
    let text = String::from_utf8(output.stdout).map_err(|e| format!("{BASELINE} at {base}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{BASELINE} at {base}: {e}"))
}

/// The platform an existing report was measured on, and the base ref whose
/// baseline it is compared with. CI merges every platform's report on one
/// Linux runner, so it names the platform; without a name it is this one.
fn report_options<'a>(options: &'a [String]) -> Result<(&'static str, Option<&'a str>), String> {
    let usage = "usage: cargo xtask coverage --report-existing [--platform NAME] [--base <ref>]";
    let mut platform = std::env::consts::OS;
    let mut base = None;
    let mut args = options.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--platform" => {
                let name = args.next().ok_or(usage)?;
                platform = PLATFORMS
                    .into_iter()
                    .find(|known| known == name)
                    .ok_or_else(|| format!("unknown platform '{name}': use one of {}", PLATFORMS.join(", ")))?;
            }
            "--base" => base = Some(args.next().ok_or(usage)?.as_str()),
            _ => return Err(usage.into()),
        }
    }
    Ok((platform, base))
}

fn report(root: &Path, coverage: &Value, update_tool: Option<&str>, platform: &str, base: Option<&str>) -> Result<(), String> {
    let now = summarize(coverage)?;
    let shown = table(&now, platform);
    println!("\n{shown}");

    let baseline_path = root.join(BASELINE);
    let saved: Option<Value> = match fs::read_to_string(&baseline_path) {
        Ok(text) => Some(serde_json::from_str(&text).map_err(|e| format!("{BASELINE}: {e}"))?),
        Err(_) => None,
    };
    let mut notes = Vec::new();
    // The base ref's baseline, when CI named one. An unreadable base (a
    // shallow checkout that never fetched it) falls back to the working
    // copy and says so, rather than failing an advisory warning.
    let base_file: Option<Value> = match (update_tool, base) {
        (None, Some(base)) => match baseline_at(root, base) {
            Ok(file) => Some(file),
            Err(e) => {
                let note = format!("could not read the baseline at {base} ({e}); comparing with the working copy of {BASELINE}");
                println!("coverage: {note}");
                notes.push(note);
                None
            }
        },
        _ => None,
    };
    if let Some(tool) = update_tool {
        let measured = json!({
            "commit": first_line("git", &["rev-parse", "--short", "HEAD"], root),
            "date": first_line("git", &["log", "-1", "--format=%cs"], root),
            "rust": first_line("rustc", &["--version"], root),
            "tool": tool,
        });
        let file = with_platform(saved.as_ref(), platform, platform_entry(&now, measured));
        let body = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        fs::write(&baseline_path, format!("{body}\n")).map_err(|e| format!("write {}: {e}", baseline_path.display()))?;
        println!("coverage: wrote the {platform} baseline in {BASELINE}");
    } else if let Some(baseline) = comparison_baseline(saved.as_ref(), base_file.as_ref(), platform) {
        let fell = drops(baseline, &now);
        if fell.is_empty() {
            println!("coverage: nothing fell by more than {SLACK} points since the {platform} baseline");
        }
        for w in &fell {
            println!("warning: {w}");
            if std::env::var_os("GITHUB_ACTIONS").is_some() {
                println!("::warning title=Coverage fell on {platform}::{w}");
            }
        }
        notes.extend(fell);
    } else {
        let note = format!("there is no {platform} baseline in {BASELINE} yet; `cargo xtask coverage --update` on {platform} writes one");
        println!("coverage: {note}");
        notes.push(note);
    }
    // On GitHub the numbers also go on the run's summary page.
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut page = format!("## Coverage\n\n{shown}");
        for n in &notes {
            page.push_str(&format!("\n- {n}"));
        }
        page.push('\n');
        let _ = fs::OpenOptions::new().create(true).append(true).open(summary).and_then(|mut f| std::io::Write::write_all(&mut f, page.as_bytes()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_uses_unrounded_total_line_coverage() {
        for (covered, count, passes) in [(801, 1000, true), (800, 1000, true), (7999, 10000, false)] {
            let mut report = report();
            report["data"][0]["totals"]["lines"] = json!({"covered": covered, "count": count});
            assert_eq!(check_floor(&report).is_ok(), passes, "{covered}/{count}");
        }
    }

    #[test]
    fn floor_rejects_missing_empty_and_impossible_totals() {
        for lines in [json!(null), json!({"count": 1}), json!({"covered": 0, "count": 0}), json!({"covered": 2, "count": 1})] {
            let mut report = report();
            report["data"][0]["totals"]["lines"] = lines;
            assert!(check_floor(&report).unwrap_err().contains("unavailable"), "{report}");
        }
    }

    #[test]
    fn an_existing_report_is_compared_with_the_platform_it_names() {
        let options = |words: &[&str]| words.iter().map(|word| (*word).to_string()).collect::<Vec<_>>();
        assert_eq!(report_options(&[]), Ok((std::env::consts::OS, None)));
        assert_eq!(report_options(&options(&["--platform", "macos"])), Ok(("macos", None)));
        assert_eq!(report_options(&options(&["--base", "abc123", "--platform", "windows"])), Ok(("windows", Some("abc123"))));
        assert!(report_options(&options(&["--platform", "beos"])).is_err());
        assert!(report_options(&options(&["--platform"])).is_err());
        assert!(report_options(&options(&["--base"])).is_err());
    }

    fn report() -> Value {
        json!({"data": [{
            "totals": {
                "lines": {"covered": 75, "count": 100},
                "functions": {"covered": 9, "count": 10},
                "regions": {"covered": 8, "count": 10}
            },
            "files": [
                {"filename": "C:\\r\\crates\\engine\\src\\a.rs", "summary": {"lines": {"covered": 40, "count": 50}}},
                {"filename": "/r/crates/engine/src/b.rs", "summary": {"lines": {"covered": 10, "count": 10}}},
                {"filename": "/r/apps/notecraft/src/main.rs", "summary": {"lines": {"covered": 5, "count": 20}}},
                {"filename": "/r/tests/x.rs", "summary": {"lines": {"covered": 20, "count": 20}}}
            ]
        }]})
    }

    fn summary() -> Summary {
        summarize(&report()).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn files_are_grouped_by_crate() {
        let s = summary();
        assert_eq!(s.lines, Share { covered: 75, count: 100 });
        assert_eq!(s.crates.get("crates/engine"), Some(&Share { covered: 50, count: 60 }));
        assert_eq!(s.crates.get("apps/notecraft"), Some(&Share { covered: 5, count: 20 }));
        assert_eq!(s.crates.len(), 2, "a file outside crates/ and apps/ counts in the total only");
        assert!(summarize(&json!({})).is_err());
    }

    #[test]
    fn only_a_real_drop_is_reported() {
        let s = summary();
        let same = platform_entry(&s, json!({}));
        assert_eq!(same["total"]["lines"], json!(75.0));
        assert_eq!(same["crates"]["crates/engine"]["lines"], json!(83.3));
        assert!(drops(&same, &s).is_empty(), "the run it was written from does not drop");

        let mut higher = same.clone();
        higher["total"]["lines"] = json!(75.4);
        assert!(drops(&higher, &s).is_empty(), "within the slack");
        higher["total"]["lines"] = json!(80.0);
        higher["crates"]["apps/notecraft"]["lines"] = json!(30.0);
        let fell = drops(&higher, &s);
        assert_eq!(fell.len(), 2, "{fell:?}");
        assert!(fell[0].contains("total line coverage fell from 80.0% to 75.0%"), "{fell:?}");
        assert!(fell[1].contains("apps/notecraft"), "{fell:?}");
        // A crate the baseline has never seen is not a drop.
        assert!(drops(&json!({"total": {}, "crates": {}}), &s).is_empty());
    }

    #[test]
    fn a_lowered_working_baseline_cannot_hide_a_drop_from_the_base() {
        let s = summary();
        // The base says 80%; the change lowered the working copy to this
        // run's own figure, which alone would report nothing.
        let base = with_platform(None, "linux", {
            let mut entry = platform_entry(&s, json!({}));
            entry["total"]["lines"] = json!(80.0);
            entry
        });
        let working = with_platform(None, "linux", platform_entry(&s, json!({})));
        let chosen = comparison_baseline(Some(&working), Some(&base), "linux").expect("base entry");
        let fell = drops(chosen, &s);
        assert_eq!(fell.len(), 1, "{fell:?}");
        assert!(fell[0].contains("fell from 80.0% to 75.0%"), "{fell:?}");
        // Without a base entry the working copy is still used.
        assert!(comparison_baseline(Some(&working), None, "linux").is_some());
        assert!(comparison_baseline(Some(&working), Some(&json!({})), "linux").is_some());
        assert!(comparison_baseline(None, None, "linux").is_none());
    }

    #[test]
    fn each_platform_keeps_its_own_baseline() {
        let s = summary();
        let first = with_platform(None, "windows", platform_entry(&s, json!({})));
        assert_eq!(first["badges"], json!({"windows": "75.0%", "linux": "not measured", "macos": "not measured"}));

        // Writing Linux keeps Windows as it was.
        let mut lower = summary();
        lower.lines = Share { covered: 60, count: 100 };
        let both = with_platform(Some(&first), "linux", platform_entry(&lower, json!({})));
        assert_eq!(both["platforms"]["windows"], first["platforms"]["windows"]);
        assert_eq!(both["badges"]["linux"], json!("60.0%"));
        assert_eq!(both["badges"]["windows"], json!("75.0%"));

        // A file from before platforms were kept apart is replaced, not merged.
        let old = json!({"total": {"lines": 90.0}, "crates": {}});
        let fresh = with_platform(Some(&old), "linux", platform_entry(&s, json!({})));
        assert!(fresh.get("total").is_none());
        assert_eq!(fresh["platforms"].as_object().map(Map::len), Some(1));
    }
}
