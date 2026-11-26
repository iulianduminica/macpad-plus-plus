//! The Run dialog: Notepad++'s `Search ▸ Run…` (F5).
//!
//! The interesting part is not spawning a process — it is the command line.
//! Notepad++ expands `$(FULL_CURRENT_PATH)` and friends, and the result has to
//! be split into a program and its arguments with the same quoting rules the
//! shell uses, so `python "my script.py" -v` names one program, not two.
//!
//! All of that is pure and tested here; the app only spawns what this returns.

use std::path::Path;

/// What a `$(…)` variable can read from the editor.
#[derive(Clone, Debug, Default)]
pub struct Context<'a> {
    /// The active document's path, when it has one.
    pub path: Option<&'a Path>,
    /// The word under the caret.
    pub current_word: &'a str,
    /// The directory MacPad++ itself lives in (`$(NPP_DIRECTORY)`).
    pub app_dir: Option<&'a Path>,
    /// The clock, so the date variables are testable.
    pub now: Option<chrono::DateTime<chrono::Local>>,
}

impl<'a> Context<'a> {
    /// A context whose date and time variables read the local clock. The app
    /// builds one of these: the core owns the chrono dependency, so the caller
    /// never has to name a chrono type.
    pub fn live(path: Option<&'a Path>, current_word: &'a str, app_dir: Option<&'a Path>) -> Self {
        Self {
            path,
            current_word,
            app_dir,
            now: Some(chrono::Local::now()),
        }
    }
}

/// Expand Notepad++'s `$(VARIABLE)` forms. An unknown name is left alone, so a
/// literal `$(foo)` in a command survives rather than vanishing.
pub fn expand(cmd: &str, cx: &Context<'_>) -> String {
    let mut out = String::with_capacity(cmd.len());
    let bytes: Vec<char> = cmd.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '$' && bytes.get(i + 1) == Some(&'(') {
            let close = bytes[i + 2..].iter().position(|&c| c == ')');
            if let Some(off) = close {
                let name: String = bytes[i + 2..i + 2 + off].iter().collect();
                match value(&name, cx) {
                    Some(v) => out.push_str(&v),
                    // Unknown: keep the text exactly as the user wrote it.
                    None => {
                        out.extend(bytes[i..i + off + 3].iter());
                    }
                }
                i += off + 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn value(name: &str, cx: &Context<'_>) -> Option<String> {
    // The path variables expand to an empty string when the document has no
    // path — an unsaved buffer — as Notepad++ does, so the command stays
    // runnable rather than receiving a literal `$(NAME_PART)`.
    let s = |o: Option<&Path>| {
        o.map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    match name {
        "FULL_CURRENT_PATH" => Some(s(cx.path)),
        "CURRENT_DIRECTORY" => Some(s(cx.path.and_then(|p| p.parent()))),
        "NAME_PART" => Some(
            cx.path
                .and_then(|p| p.file_stem())
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
        "EXT_PART" => Some(
            cx.path
                .and_then(|p| p.extension())
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
        "NPP_DIRECTORY" => Some(s(cx.app_dir)),
        "CURRENT_WORD" => Some(cx.current_word.to_string()),
        "YEAR" | "MONTH" | "DAY" | "HOUR" | "MINUTE" | "SECOND" => {
            let now = cx.now?;
            use chrono::{Datelike, Timelike};
            let v: i64 = match name {
                "YEAR" => now.year() as i64,
                "MONTH" => now.month() as i64,
                "DAY" => now.day() as i64,
                "HOUR" => now.hour() as i64,
                "MINUTE" => now.minute() as i64,
                _ => now.second() as i64,
            };
            // Notepad++ pads the clock parts to two digits.
            Some(if name == "YEAR" {
                v.to_string()
            } else {
                format!("{v:02}")
            })
        }
        _ => None,
    }
}

/// Split a command line into the program and its arguments, with the shell's
/// quoting rules: a quoted run stays one argument, and a bare path with spaces
/// in it does not.
pub fn split(cmd: &str) -> (String, Vec<String>) {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut started = false;
    for ch in cmd.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    parts.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        parts.push(cur);
    }
    if parts.is_empty() {
        return (String::new(), Vec::new());
    }
    let program = parts.remove(0);
    (program, parts)
}

/// A command the user saved, as Notepad++ keeps them in `shortcuts.xml`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    pub name: String,
    pub cmd: String,
}

/// The saved-run list.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Library {
    pub runs: Vec<Saved>,
}

impl Library {
    pub fn put(&mut self, s: Saved) {
        match self.runs.iter_mut().find(|x| x.name == s.name) {
            Some(slot) => *slot = s,
            None => self.runs.push(s),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.runs.retain(|x| x.name != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cx<'a>(path: &'a Path, word: &'a str) -> Context<'a> {
        Context {
            path: Some(path),
            current_word: word,
            app_dir: Some(Path::new("/opt/macpad")),
            now: None,
        }
    }

    #[test]
    fn the_path_variables_expand() {
        let p = PathBuf::from("/home/me/My Notes/report.txt");
        let c = cx(&p, "alpha");
        assert_eq!(
            expand("$(FULL_CURRENT_PATH)", &c),
            "/home/me/My Notes/report.txt"
        );
        assert_eq!(expand("$(NAME_PART)", &c), "report");
        assert_eq!(expand("$(EXT_PART)", &c), "txt");
        assert_eq!(expand("$(CURRENT_DIRECTORY)", &c), "/home/me/My Notes");
        assert_eq!(expand("$(CURRENT_WORD)", &c), "alpha");
        assert_eq!(expand("$(NPP_DIRECTORY)", &c), "/opt/macpad");
    }

    #[test]
    fn variables_work_inside_a_longer_command() {
        let p = PathBuf::from("/tmp/a.py");
        let c = cx(&p, "word");
        assert_eq!(
            expand("python \"$(FULL_CURRENT_PATH)\" --out $(NAME_PART).out", &c),
            "python \"/tmp/a.py\" --out a.out"
        );
    }

    #[test]
    fn an_unknown_variable_is_left_as_written() {
        let p = PathBuf::from("/tmp/a.py");
        let c = cx(&p, "");
        assert_eq!(expand("echo $(NOT_A_THING)", &c), "echo $(NOT_A_THING)");
        // An unterminated `$(` is text, not a variable.
        assert_eq!(expand("echo $(NAME_PART", &c), "echo $(NAME_PART");
        assert_eq!(expand("100$", &c), "100$");
    }

    #[test]
    fn a_document_with_no_path_gives_empty_path_variables() {
        let c = Context {
            path: None,
            current_word: "w",
            app_dir: None,
            now: None,
        };
        // The names resolve, to nothing: the command stays runnable.
        assert_eq!(expand("echo $(NAME_PART)", &c), "echo ");
        // A date variable has no clock here, so it is left alone.
        assert_eq!(expand("echo $(YEAR)", &c), "echo $(YEAR)");
    }

    #[test]
    fn the_clock_variables_are_padded() {
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2026, 3, 5, 9, 7, 2).unwrap();
        let c = Context {
            path: Some(Path::new("/tmp/a")),
            current_word: "",
            app_dir: None,
            now: Some(now),
        };
        assert_eq!(expand("$(YEAR)-$(MONTH)-$(DAY)", &c), "2026-03-05");
        assert_eq!(expand("$(HOUR):$(MINUTE):$(SECOND)", &c), "09:07:02");
    }

    #[test]
    fn a_quoted_argument_with_spaces_stays_one_argument() {
        let (prog, args) = split("python \"my script.py\" -v");
        assert_eq!(prog, "python");
        assert_eq!(args, vec!["my script.py", "-v"]);
    }

    #[test]
    fn a_quoted_program_with_spaces_is_one_program() {
        let (prog, args) = split("\"C:\\Program Files\\tool.exe\" --go");
        assert_eq!(prog, "C:\\Program Files\\tool.exe");
        assert_eq!(args, vec!["--go"]);
    }

    #[test]
    fn splitting_tolerates_awkward_input() {
        assert_eq!(split(""), (String::new(), Vec::new()));
        assert_eq!(split("   "), (String::new(), Vec::new()));
        let (prog, args) = split("  ls   -la   /tmp  ");
        assert_eq!(prog, "ls");
        assert_eq!(args, vec!["-la", "/tmp"]);
        // An unbalanced quote: the rest of the line is one argument.
        let (prog, args) = split("sh -c \"echo hi");
        assert_eq!(prog, "sh");
        assert_eq!(args, vec!["-c", "echo hi"]);
    }

    #[test]
    fn a_library_replaces_an_entry_of_the_same_name() {
        let mut lib = Library::default();
        lib.put(Saved {
            name: "build".into(),
            cmd: "make".into(),
        });
        lib.put(Saved {
            name: "test".into(),
            cmd: "make test".into(),
        });
        assert_eq!(lib.runs.len(), 2);
        lib.put(Saved {
            name: "build".into(),
            cmd: "make -j8".into(),
        });
        assert_eq!(lib.runs.len(), 2);
        assert_eq!(lib.runs[0].cmd, "make -j8");
        lib.remove("test");
        assert_eq!(lib.runs.len(), 1);
    }
}
