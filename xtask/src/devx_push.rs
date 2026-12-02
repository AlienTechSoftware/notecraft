//! Run the full local push gate, on request.
//!
//! The pre-push hook no longer requires this: it runs only the fast checks
//! (branch freshness, PII, formatting of the changed files), and CI is the
//! gate. `cargo xtask pre-push` stays for anyone who wants the same full
//! gate locally before pushing.

use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git").args(args).current_dir(root).output().map_err(|e| format!("cannot run git {}: {e}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!("git {} failed", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn require_clean_tree(root: &Path) -> Result<(), String> {
    let status = git(root, &["status", "--porcelain", "--untracked-files=normal"])?;
    if status.is_empty() {
        Ok(())
    } else {
        Err("the working tree must be clean for a push validation; commit or move the changes, then retry".into())
    }
}

fn assert_current_branch(root: &Path) -> Result<(), String> {
    super::quality::check_branch(root, &["--push".into()])
}

/// Run the complete local push gate (PII and `cargo xtask ci`) on the clean commit.
/// Opt-in: the pre-push hook runs only the fast checks, and CI is the gate.
pub fn prepare(root: &Path) -> Result<(), String> {
    assert_current_branch(root)?;
    require_clean_tree(root)?;

    // On Windows, plain `bash` can be the WSL launcher, which may not start. Prefer Git for
    // Windows' bash when it is installed; the script is plain POSIX shell.
    let bash = if cfg!(windows) && std::path::Path::new(r"C:\Program Files\Git\bin\bash.exe").exists() {
        r"C:\Program Files\Git\bin\bash.exe"
    } else {
        "bash"
    };
    let pii = Command::new(bash)
        .args(["SKILLS/nc-devx/scripts/check-pii.sh", "origin/main"])
        .current_dir(root)
        .status()
        .map_err(|e| format!("cannot run the PII check: {e}"))?;
    if !pii.success() {
        return Err("the PII check failed".into());
    }

    let status = Command::new("cargo").args(["xtask", "ci"]).current_dir(root).status().map_err(|e| format!("cannot run cargo xtask ci: {e}"))?;
    if !status.success() {
        return Err("cargo xtask ci failed".into());
    }

    // The branch or its base may have moved while CI ran.
    assert_current_branch(root)?;
    println!("pre-push: full gate passed (opt-in local check; CI is the gate)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git_ok(root: &Path, args: &[&str]) {
        let status = Command::new("git").args(args).current_dir(root).status().expect("run git");
        assert!(status.success(), "git {} failed", args.join(" "));
    }

    #[test]
    fn validation_requires_a_clean_worktree() {
        let root = std::env::temp_dir().join(format!("notecraft-push-clean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temporary repository");
        git_ok(&root, &["init", "-q"]);
        fs::write(root.join("tracked.txt"), "committed\n").expect("write tracked file");
        git_ok(&root, &["add", "tracked.txt"]);
        let commit = Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "test"])
            .current_dir(&root)
            .status()
            .expect("git commit");
        assert!(commit.success());
        assert!(require_clean_tree(&root).is_ok());
        fs::write(root.join("untracked.txt"), "changed\n").expect("write untracked file");
        assert!(require_clean_tree(&root).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
