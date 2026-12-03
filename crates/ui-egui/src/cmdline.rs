//! Command lines the person types for a tool NoteCraft runs, such as the video recorder of
//! Insert > Record Video (issue #261): a program and its arguments, `{file}` standing for the
//! file the tool is to write.

/// Where a command is told to write its file.
pub const FILE: &str = "{file}";

/// A program and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
}

impl Command {
    pub fn new(program: &str, args: &[&str]) -> Command {
        Command { program: program.to_string(), args: args.iter().map(|a| a.to_string()).collect() }
    }

    /// Reads a command line: words split at spaces, with "double quotes" around a word that has
    /// spaces in it. `None` for an empty line or an unclosed quote.
    pub fn parse(line: &str) -> Option<Command> {
        let mut words = Vec::new();
        let mut word = String::new();
        let (mut quoted, mut started) = (false, false);
        for c in line.trim().chars() {
            match c {
                '"' => {
                    quoted = !quoted;
                    started = true;
                }
                c if c.is_whitespace() && !quoted => {
                    if started {
                        words.push(std::mem::take(&mut word));
                        started = false;
                    }
                }
                c => {
                    word.push(c);
                    started = true;
                }
            }
        }
        if quoted {
            return None;
        }
        if started {
            words.push(word);
        }
        let mut words = words.into_iter();
        let program = words.next().filter(|p| !p.is_empty())?;
        Some(Command { program, args: words.collect() })
    }

    /// Whether the command is told where to write its file.
    pub fn writes_a_file(&self) -> bool {
        self.args.iter().any(|a| a.contains(FILE))
    }

    /// The arguments with `{file}` replaced by `file`.
    pub fn args_for(&self, file: &str) -> Vec<String> {
        self.args.iter().map(|a| a.replace(FILE, file)).collect()
    }

    /// The command line, as [`Command::parse`] reads it.
    pub fn line(&self) -> String {
        std::iter::once(&self.program)
            .chain(&self.args)
            .map(|w| if w.is_empty() || w.contains(char::is_whitespace) { format!("\"{w}\"") } else { w.clone() })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether the program is FFmpeg, which stops cleanly when told `q`.
    pub fn is_ffmpeg(&self) -> bool {
        let name = self.program.rsplit(['/', '\\']).next().unwrap_or_default();
        std::path::Path::new(name).file_stem().is_some_and(|s| s.eq_ignore_ascii_case("ffmpeg"))
    }
}

/// The full path of `program` on the search path, if it is there.
pub fn find(program: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
        let exe = candidate.with_extension("exe");
        (cfg!(windows) && exe.is_file()).then_some(exe)
    })
}

#[cfg(test)]
mod tests {
    use super::{Command, FILE};

    #[test]
    fn a_command_line_is_read_with_quotes_and_written_back() {
        let command = Command::parse(r#"  "C:\Program Files\FFmpeg\ffmpeg.exe" -f dshow  {file} "#).expect("a command");
        assert_eq!(command.program, r"C:\Program Files\FFmpeg\ffmpeg.exe");
        assert_eq!(command.args, vec!["-f", "dshow", FILE]);
        assert!(command.writes_a_file() && command.is_ffmpeg());
        assert_eq!(command.args_for("out.mkv"), vec!["-f", "dshow", "out.mkv"]);
        assert_eq!(Command::parse(&command.line()), Some(command));
        assert!(!Command::parse("obs --startrecording").expect("a command").writes_a_file());
        assert_eq!(Command::parse("   "), None);
        assert_eq!(Command::parse("\"unclosed {file}"), None);
        assert_eq!(Command::parse(r#"rec "" {file}"#).expect("an empty word").args, vec!["", FILE]);
    }
}
