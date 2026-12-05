//! Linux's per-user notebook default (issue #705).

use std::path::{Path, PathBuf};

pub(super) fn notebooks_dir(home: &Path, config_home: Option<&Path>) -> PathBuf {
    let config = config_home.filter(|path| path.is_absolute()).map_or_else(|| home.join(".config"), Path::to_path_buf);
    std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|settings| documents_dir(&settings, home))
        .map_or_else(|| super::default_notebooks_dir_for_home(home), |documents| documents.join("NoteCraft"))
}

fn documents_dir(settings: &str, home: &Path) -> Option<PathBuf> {
    let value = settings.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "XDG_DOCUMENTS_DIR").then_some(value.trim())
    })?;
    let quoted = value.strip_prefix('"')?;
    let relative = quoted.strip_prefix("$HOME/").or_else(|| quoted.strip_prefix("$HOME").filter(|rest| rest.starts_with('"')));
    let path = quoted_path(relative.unwrap_or(quoted))?;
    if relative.is_some() {
        return Some(home.join(path.trim_start_matches('/')));
    }
    path.starts_with('/').then(|| PathBuf::from(path))
}

// XDG writes double-quoted shell assignments. Decode the path as data and expand only the
// documented leading $HOME, without running the file or expanding other shell expressions.
fn quoted_path(value: &str) -> Option<String> {
    let mut chars = value.chars();
    let mut path = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let tail = chars.as_str().trim_start();
                return (tail.is_empty() || tail.starts_with('#')).then_some(path);
            }
            '\\' => {
                let escaped = chars.next()?;
                if !matches!(escaped, '\\' | '"' | '$' | '`') {
                    path.push('\\');
                }
                path.push(escaped);
            }
            '$' | '`' => return None,
            _ => path.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_notebook_default_falls_back_for_missing_or_invalid_config() {
        let tmp = crate::testing::TempDir::new("xdg-fallback");
        let home = tmp.path();
        let config = home.join(".config");
        assert_eq!(notebooks_dir(home, None), home.join("Documents").join("NoteCraft"));
        std::fs::create_dir(&config).expect("config folder");
        let file = config.join("user-dirs.dirs");
        std::fs::write(&file, "XDG_DOCUMENTS_DIR=\"relative/folder\"\n").expect("invalid value");
        assert_eq!(notebooks_dir(home, None), home.join("Documents").join("NoteCraft"));
        std::fs::write(&file, "XDG_DOCUMENTS_DIR=\"$HOME/Docs\"\n").expect("documents folder");
        assert_eq!(notebooks_dir(home, Some(Path::new("relative"))), home.join("Docs").join("NoteCraft"));
    }

    #[test]
    fn xdg_value_accepts_absolute_paths_and_literals() {
        let home = Path::new("/home/user");
        let settings = r#"XDG_DOCUMENTS_DIR="/media/My \$avings" # mounted disk"#;
        assert_eq!(documents_dir(settings, home), Some(PathBuf::from("/media/My $avings")));
        assert_eq!(documents_dir(r#"XDG_DOCUMENTS_DIR="$HOME""#, home), Some(home.to_path_buf()));
        assert_eq!(documents_dir(r#"XDG_DOCUMENTS_DIR="$HOME/$(other)""#, home), None);
    }

    #[test]
    fn linux_notebook_default_uses_xdg_documents() {
        let tmp = crate::testing::TempDir::new("xdg-notebooks");
        let home = tmp.path();
        let config = home.join("config");
        std::fs::create_dir(&config).expect("config folder");
        std::fs::write(config.join("user-dirs.dirs"), "XDG_DOCUMENTS_DIR=\"$HOME/Documentos compartidos\"\n").expect("XDG config");
        assert_eq!(notebooks_dir(home, Some(&config)), home.join("Documentos compartidos").join("NoteCraft"));
    }
}
