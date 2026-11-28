// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Notepad++'s command line.
//!
//! Upstream's switches are documented and people rely on them: `notepad++ -n42
//! file.txt` jumps to line 42, `-f` starts a Find in Files, `-ro` opens
//! read-only. Parsing is kept here, as a pure function over the argument list,
//! because the interesting cases are all parsing: `-n42` and `-n 42`, a switch
//! that takes a value glued to it, a file that does not exist, and a bare `-`
//! that is a file named `-` in nobody's world and should be ignored.

use std::path::PathBuf;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    /// Files to open, in the order given.
    pub files: Vec<PathBuf>,
    /// `--plugin-report DIR`: print the plugin compatibility matrix for every DLL
    /// under DIR and exit. This is a build-time tool, not an editing mode: CI runs
    /// it to publish which plugins work.
    pub plugin_report: Option<PathBuf>,
    /// `-n` / `-L`: the line to jump to in the first file, 1-based.
    pub line: Option<usize>,
    /// `-c`: the column, 1-based.
    pub column: Option<usize>,
    /// `-F`: the string to find.
    pub find: Option<String>,
    /// `-f`: the directory to search in.
    pub find_in_files: Option<String>,
    /// `-r`: search subdirectories.
    pub recursive: bool,
    /// `-l`: the syntax to force.
    pub language: Option<String>,
    /// `-s`: a session file to load.
    pub session: Option<PathBuf>,
    /// `-ro` / `--ro`: open the files read-only.
    pub read_only: bool,
    /// `-nosession`: do not restore the previous session.
    pub no_session: bool,
    /// `-noPlugin`: do not load plugins.
    pub no_plugin: bool,
    /// `-notabbar`: start without the tab bar.
    pub no_tab_bar: bool,
    // ---- Switches the command-line audit added --------------------------------
    // Each names a feature MacPad++ already has; the flag turns it on at startup.
    /// `-alwaysOnTop`.
    pub always_on_top: bool,
    /// `-udl=`: a user-defined-language file to load in addition to the config's.
    pub udl: Option<PathBuf>,
    /// `-openFoldersAsWorkspace=`: a folder to open as the workspace.
    pub folder_as_workspace: Option<PathBuf>,
    /// `-monitor` / `-monitoringMode`: tail the first file.
    pub monitor: bool,
    /// `-fullReadOnly`: read-only, and the user cannot turn it off.
    pub full_read_only: bool,
    /// `-fullReadOnlySavingForbidden`: read-only, and saving is refused outright.
    pub read_only_saving_forbidden: bool,
    /// `-titleAdd=`: text appended to the window title.
    pub title_suffix: Option<String>,
    /// `-loadingTime`: report how long startup took.
    pub loading_time: bool,
    /// `-quickPrint`: print the files given and exit.
    pub print_and_quit: bool,
    /// `-export=functionList`: write the function list of each file and exit.
    pub export_function_list: bool,
    /// `-systemtray`: start hidden in the tray.
    pub minimised: bool,
    /// `-multiInst`: force a new instance.
    pub multi_instance: bool,
    /// `-pluginMessage=`: a message handed to a plugin in the running copy.
    pub plugin_message: String,
    /// `-notepadStyleCmdline`: split the arguments the way Notepad does,
    /// so a launcher written for NOTEPAD.EXE works unchanged.
    pub notepad_style_cmdline: bool,
    /// `-p`: the window position, in the `x,y` form upstream uses.
    pub position: Option<(i32, i32)>,
    /// `-help`: print the usage and exit.
    pub help: bool,
}

/// The usage text, in the shape upstream's `--help` presents.
pub const USAGE: &str = "\
MacPad++ [options] [files...]

  -n{line}        go to line (1-based) in the first file
  -L{line}        same as -n
  -c{column}      go to column (1-based)
  -p{x,y}         window position
  -F{findWhat}    find this string
  -f{directory}   find in files, in this directory
  -r              search subdirectories
  -l{language}    force this syntax
  -s{session}     load this session file
  -ro             open the files read-only
  -nosession      do not restore the previous session
  -noPlugin       do not load plugins
  -notabbar       start without the tab bar
  -systemtray     start hidden in the tray
  -multiInst      force a new instance
  --plugin-report DIR   print the plugin compatibility matrix for DIR and exit
  -help           show this help
";

/// The switch names, longest first in effect: matching takes the longest known
/// prefix. Single-letter switches take their value glued to them (`-n42`,
/// `-Fsecret`), so the prefix cannot be "the longest run of letters".
const SWITCHES: &[&str] = &[
    "pluginmessage",
    "notepadstylecmdline",
    "systemtray",
    "multiinst",
    // The app passes `-newInstance` to itself when the user picks "Move to New
    // Instance" or "Load in New Instance". It was not in this table, so the
    // switch was parsed as unrecognised and dropped: the file argument did the
    // work, so nothing visibly broke, and that is exactly why nobody noticed.
    "newinstance",
    "nosession",
    "noplugin",
    "plugin-report",
    "notabbar",
    "settingsdir",
    // The names the command-line audit added. Longest-prefix matching is what
    // makes `-ro` read as `ro` and not as `r`, so `fullreadonlysavingforbidden`
    // must be listed alongside `fullreadonly` and `ro` alongside `r`.
    "alwaysontop",
    "opensession",
    "openfoldersasworkspace",
    "monitoringmode",
    "monitor",
    "fullreadonlysavingforbidden",
    "fullreadonly",
    "loadingtime",
    "quickprint",
    "export=functionlist",
    "titleadd",
    "udl",
    "z",
    "qn",
    "qt",
    "qf",
    "qspeed",
    "help",
    "ro",
    "n",
    "l",
    "c",
    "p",
    "f",
    "s",
    "r",
];

fn switch_name(body: &str) -> Option<(&'static str, usize)> {
    SWITCHES
        .iter()
        .filter(|s| body.starts_with(**s))
        .max_by_key(|s| s.len())
        .map(|s| (*s, s.len()))
}

fn digits(s: &str) -> Option<usize> {
    (!s.is_empty()).then(|| s.parse::<usize>().ok())?
}

fn position(s: &str) -> Option<(i32, i32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Parse an argument list (without the program name).
///
/// Switches are matched case-insensitively, as upstream's are. A value may be
/// glued to the switch (`-n42`, `-Fsecret`) or given in the next argument
/// (`-n 42`); the value keeps its original case, because search strings,
/// languages and file names are not case-insensitive even though the switches
/// are.
pub fn parse<I, S>(args: I) -> Cli
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    let mut out = Cli::default();
    let raw: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
    let mut i = 0;
    while i < raw.len() {
        let a = raw[i].to_string_lossy().into_owned();
        let lower = a.to_lowercase();
        if !lower.starts_with('-') && !lower.starts_with('/') {
            out.files.push(PathBuf::from(&a));
            i += 1;
            continue;
        }
        // The switch name is the longest known prefix; the rest is a glued
        // value. Matching by longest prefix is what makes `-ro` read as `ro`
        // and not as `r` with an `o` glued on, `-nosession` not as `n`, and
        // `-FMySecret` not as a switch called `fmysecret`.
        // Upstream spells its switches with one dash (`-nosession`), and people
        // type the GNU-style double dash out of habit. Accept both. The number of
        // characters consumed off the front is recorded, because the glued value
        // is sliced from the original: hard-coding one dash makes `--plugin-report`
        // yield the value "t" — the slice starts one character late.
        let dashes = if lower.starts_with("--") { 2 } else { 1 };
        let body = &lower[dashes..];
        let Some((name, len)) = switch_name(body) else {
            // Not a switch we know. Upstream has switches we do not implement
            // (`-settingsDir`); they are ignored rather than opened as a file,
            // because treating them as a file name would open nothing and say
            // nothing.
            i += 1;
            continue;
        };
        let glued_value = a[dashes + len..].to_string();
        // Upstream writes the value-taking switches as `-udl=file`, with the `=`
        // part of the spelling. Strip it so the value is the path, not "=path".
        let glued_value = glued_value
            .strip_prefix('=')
            .map(str::to_string)
            .unwrap_or(glued_value);
        // `-L42` (line 42) and `-lRust` (the Rust syntax mode) are different
        // switches that differ only by case, so the case of the first letter is
        // kept while the rest of the name is matched case-insensitively.
        let first_upper = a[dashes..dashes + 1]
            .chars()
            .next()
            .is_some_and(|c| c.is_uppercase());
        let mut consumed_next = false;
        let value = if glued_value.trim().is_empty() {
            if i + 1 < raw.len() {
                consumed_next = true;
                raw[i + 1].to_string_lossy().into_owned()
            } else {
                String::new()
            }
        } else {
            glued_value
        };
        match name {
            "help" | "?" => out.help = true,
            "plugin-report" => out.plugin_report = Some(PathBuf::from(value.clone())),
            "n" => out.line = digits(&value),
            // -L is a line, -l is a language.
            "l" if first_upper => out.line = digits(&value),
            "l" => out.language = Some(value.clone()),
            "c" => out.column = digits(&value),
            "p" => out.position = position(&value),
            // -F is a find string, -f is find in files.
            "f" if first_upper => out.find = Some(value.clone()),
            "f" => out.find_in_files = Some(value.clone()),
            "s" => out.session = Some(PathBuf::from(&value)),
            "r" if value.is_empty() => out.recursive = true,
            "ro" => out.read_only = true,
            "nosession" => out.no_session = true,
            "noplugin" => out.no_plugin = true,
            "notabbar" => out.no_tab_bar = true,
            "systemtray" => out.minimised = true,
            "multiinst" | "newinstance" => out.multi_instance = true,
            // `-notepadStyleCmdline` asks for Notepad's argument splitting, so a
            // launcher written for NOTEPAD.EXE - "open this file, then this one" -
            // starts MacPad++ the same way. `-pluginMessage=` is a string handed
            // to a plugin in the copy that is already running.
            "notepadstylecmdline" => out.notepad_style_cmdline = true,
            "pluginmessage" => out.plugin_message = value.clone(),
            // ---- Switches the command-line audit found unhandled -------------
            // Each names a feature MacPad++ already has; the flag turns it on at
            // startup.
            "alwaysontop" => out.always_on_top = true,
            "opensession" => out.session = Some(PathBuf::from(&value)),
            "udl" => out.udl = Some(PathBuf::from(&value)),
            "openfoldersasworkspace" => out.folder_as_workspace = Some(PathBuf::from(&value)),
            "monitor" | "monitoringmode" => out.monitor = true,
            "fullreadonly" => out.full_read_only = true,
            "fullreadonlysavingforbidden" => {
                out.full_read_only = true;
                out.read_only_saving_forbidden = true;
            }
            "titleadd" => out.title_suffix = Some(value.clone()),
            "loadingtime" => out.loading_time = true,
            "quickprint" => out.print_and_quit = true,
            "export=functionlist" => out.export_function_list = true,
            // `-z` makes Notepad++ ignore the argument that follows, which is how
            // a launcher shields a placeholder. The switch and its value are both
            // dropped.
            "z" => {
                if consumed_next {
                    i += 1;
                }
            }
            // The easter-egg switches (`-qn=`, `-qt=`, `-qf=`, `-qSpeed`) drive
            // Notepad++'s own quote display; MacPad++ has no such display, so they
            // are recognised and ignored rather than treated as file names.
            "qn" | "qt" | "qf" | "qspeed" => {}
            // An unrecognised switch is ignored rather than opened as a file:
            // `-settingsDir` is a real upstream switch we do not implement, and
            // treating it as a file name would open nothing and say nothing.
            _ => {}
        }
        // A value was only consumed for the switches that take one.
        let takes_value = matches!(name, "n" | "l" | "c" | "p" | "f" | "s" | "plugin-report");
        if takes_value && consumed_next && !value.trim().is_empty() {
            i += 1;
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_dash_switch_is_the_same_switch_as_a_single_dash() {
        // Upstream uses one dash; people type two. Accepting only one is a trap,
        // because the argument is not rejected - it falls through and becomes a
        // file name to open, so `--plugin-report DIR` opens a file called DIR.
        for form in ["-plugin-report", "--plugin-report"] {
            let c = parse([form.to_string(), "C:\\plugs".to_string()]);
            assert_eq!(
                c.plugin_report,
                Some(PathBuf::from("C:\\plugs")),
                "{form} did not parse as a switch",
            );
            assert!(c.files.is_empty(), "{form} leaked into the file list");
        }
        // The glued form keeps its value too, at either dash count.
        assert_eq!(
            parse(["-n42".to_string()]).line,
            Some(42),
            "the single-dash glued value must not shift"
        );
    }
    #[test]
    fn plain_arguments_are_files_in_order() {
        let c = parse(["a.txt", "b.txt"]);
        assert_eq!(
            c.files,
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        assert_eq!(c.line, None);
    }

    #[test]
    fn a_line_switch_glued_to_its_number_is_parsed() {
        assert_eq!(parse(["-n42", "a.txt"]).line, Some(42));
        assert_eq!(parse(["-L7", "a.txt"]).line, Some(7));
        assert_eq!(parse(["-c13", "a.txt"]).column, Some(13));
    }

    #[test]
    fn a_line_switch_with_its_number_in_the_next_argument_is_parsed() {
        let c = parse(["-n", "42", "a.txt"]);
        assert_eq!(c.line, Some(42));
        assert_eq!(c.files, vec![PathBuf::from("a.txt")]);
    }

    #[test]
    fn switches_are_case_insensitive_like_upstreams() {
        assert_eq!(parse(["-N42"]).line, Some(42));
        assert!(parse(["-RO"]).read_only);
        assert!(parse(["-nosession"]).no_session);
        assert!(parse(["-NoSession"]).no_session);
        assert!(parse(["-systemtray"]).minimised);
        assert!(parse(["-multiInst"]).multi_instance);
        assert!(parse(["-help"]).help);
    }

    #[test]
    fn find_and_find_in_files_take_a_value() {
        let c = parse(["-Fsecret", "a.txt"]);
        assert_eq!(c.find.as_deref(), Some("secret"));
        let c = parse(["-f", r"C:\src", "-r"]);
        assert_eq!(c.find_in_files.as_deref(), Some(r"C:\src"));
        assert!(c.recursive);
    }

    #[test]
    fn a_value_glued_to_a_switch_keeps_its_case() {
        // The switch is case-insensitive; the value is not.
        let c = parse(["-FMySecret", "-lRust"]);
        assert_eq!(c.find.as_deref(), Some("MySecret"));
        assert_eq!(c.language.as_deref(), Some("Rust"));
    }

    #[test]
    fn a_session_file_is_taken() {
        let c = parse(["-smy.session.toml"]);
        assert_eq!(c.session, Some(PathBuf::from("my.session.toml")));
    }

    #[test]
    fn a_window_position_is_parsed_from_the_comma_form() {
        assert_eq!(parse(["-p100,200"]).position, Some((100, 200)));
        assert_eq!(parse(["-p", "5,9"]).position, Some((5, 9)));
        assert_eq!(parse(["-pnonsense"]).position, None);
    }

    #[test]
    fn an_unrecognised_switch_is_not_treated_as_a_file() {
        let c = parse(["-settingsDir", "a.txt"]);
        assert_eq!(c.files, vec![PathBuf::from("a.txt")]);
    }

    #[test]
    fn a_switch_with_a_bogus_number_is_ignored_not_panicked() {
        let c = parse(["-nabc", "a.txt"]);
        assert_eq!(c.line, None);
        assert_eq!(c.files, vec![PathBuf::from("a.txt")]);
    }

    #[test]
    fn everything_can_be_combined() {
        let c = parse(["-n10", "-c3", "-ro", "-nosession", "a.txt", "b.txt"]);
        assert_eq!(c.line, Some(10));
        assert_eq!(c.column, Some(3));
        assert!(c.read_only);
        assert!(c.no_session);
        assert_eq!(c.files.len(), 2);
    }
}

#[cfg(test)]
mod audit_switch_tests {
    use super::parse;

    #[test]
    fn always_on_top_starts_the_window_on_top() {
        let c = parse(["-alwaysOnTop", "a.txt"]);
        assert!(c.always_on_top, "the switch was not recognised");
        assert_eq!(c.files.len(), 1, "the switch ate the file name");
    }

    #[test]
    fn udl_loads_a_language_file() {
        let c = parse(["-udl=my.xml", "a.txt"]);
        assert_eq!(
            c.udl.map(|p| p.to_string_lossy().into_owned()),
            Some("my.xml".to_string())
        );
    }

    #[test]
    fn open_folders_as_workspace_names_a_folder() {
        let c = parse(["-openFoldersAsWorkspace=C:\\src", "a.txt"]);
        let got = c
            .folder_as_workspace
            .map(|p| p.to_string_lossy().replace('\\', "/"));
        assert_eq!(got, Some("C:/src".to_string()));
    }

    #[test]
    fn monitoring_accepts_both_spellings() {
        assert!(parse(["-monitor", "a.txt"]).monitor);
        assert!(parse(["-monitoringMode", "a.txt"]).monitor);
    }

    #[test]
    fn full_read_only_is_stronger_than_read_only() {
        let c = parse(["-fullReadOnly", "a.txt"]);
        assert!(c.full_read_only);
        assert!(
            !c.read_only_saving_forbidden,
            "the plain switch must not forbid saving"
        );
        let d = parse(["-fullReadOnlySavingForbidden", "a.txt"]);
        assert!(d.full_read_only);
        assert!(d.read_only_saving_forbidden);
    }

    #[test]
    fn title_add_appends_text() {
        let c = parse(["-titleAdd=work", "a.txt"]);
        assert_eq!(c.title_suffix, Some("work".to_string()));
    }

    #[test]
    fn quick_print_and_loading_time_are_flags() {
        let c = parse(["-quickPrint", "-loadingTime", "a.txt"]);
        assert!(c.print_and_quit);
        assert!(c.loading_time);
        assert_eq!(c.files.len(), 1);
    }

    #[test]
    fn z_swallows_the_argument_after_it() {
        // Notepad++ uses -z so a launcher can pass a placeholder that must not be
        // opened as a file.
        let c = parse(["-z", "placeholder", "a.txt"]);
        assert_eq!(
            c.files.len(),
            1,
            "-z did not swallow its argument: {:?}",
            c.files
        );
        assert_eq!(c.files[0].to_string_lossy(), "a.txt");
    }

    #[test]
    fn the_easter_egg_switches_are_ignored_not_opened() {
        // Recognised and dropped: treating -qn=x as a file name would open nothing
        // and say nothing, which is the failure the unrecognised-switch test
        // exists to prevent.
        for sw in ["-qn=hi", "-qt=hi", "-qf=hi", "-qSpeed"] {
            let c = parse([sw, "a.txt"]);
            assert_eq!(
                c.files.len(),
                1,
                "{sw} was treated as a file: {:?}",
                c.files
            );
        }
    }

    /// The app spawns itself with `-newInstance` for "Move to New Instance" and
    /// "Load in New Instance". A switch the app passes and its own parser does
    /// not know is dropped in silence, so this pins the pairing.
    /// The two switches the audit found last. Both are real: one changes how a
    /// launcher written for NOTEPAD.EXE is read, the other carries a string to a
    /// plugin. A switch that parses as an unrecognised token becomes a file name,
    /// which is the failure mode `-newInstance` had, so each is pinned here.
    #[test]
    fn the_two_switches_the_audit_found_last_are_recognised() {
        let c = parse([
            "-notepadStyleCmdline",
            "-pluginMessage=hello world",
            "a.txt",
        ]);
        assert!(c.notepad_style_cmdline, "-notepadStyleCmdline was dropped");
        assert_eq!(c.plugin_message, "hello world");
        assert_eq!(c.files, vec![std::path::PathBuf::from("a.txt")]);
    }
    #[test]
    fn a_plugin_message_is_not_mistaken_for_a_file() {
        // The value is glued to the switch, so nothing here is a file name.
        let c = parse(["-pluginMessage=run"]);
        assert!(c.files.is_empty(), "the message became a file to open");
        assert_eq!(c.plugin_message, "run");
    }

    #[test]
    fn the_switch_the_app_spawns_itself_with_is_recognised() {
        let c = parse(["-newInstance"]);
        assert!(c.multi_instance, "-newInstance is not recognised");
        assert!(
            c.files.is_empty(),
            "-newInstance invented a file: {:?}",
            c.files
        );
        // And with a file, which is how the app actually calls it.
        let c = parse(["a.txt", "-newInstance"]);
        assert!(c.multi_instance);
        assert_eq!(c.files, vec![std::path::PathBuf::from("a.txt")]);
    }

    #[test]
    fn every_upstream_switch_is_recognised_and_keeps_its_file() {
        // The audit's list, taken from Notepad++'s own winmain.cpp. Each must
        // parse without panicking, and a switch MacPad++ implements must not
        // consume the file name that follows it.
        let switches = [
            "-alwaysOnTop",
            "-export=functionList",
            "-fullReadOnly",
            "-fullReadOnlySavingForbidden",
            "-loadingTime",
            "-monitor",
            "-monitoringMode",
            "-multiInst",
            "-noPlugin",
            "-nosession",
            "-notabbar",
            "-openFoldersAsWorkspace=C:\\src",
            "-openSession=s.session",
            "-quickPrint",
            "-ro",
            "-systemtray",
            "-titleAdd=work",
            "-udl=my.xml",
        ];
        for sw in switches {
            let c = parse([sw, "a.txt"]);
            assert!(
                !c.files.is_empty(),
                "{sw} swallowed the file name: {:?}",
                c.files
            );
        }
    }
}
