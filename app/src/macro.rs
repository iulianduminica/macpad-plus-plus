// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The macro recorder: Notepad++'s Macro menu.
//!
//! A macro is a list of steps. Notepad++ records keystrokes; recording the
//! *command* the keystroke resolved to is strictly better here, because the
//! macro survives a keymap change and because it is exactly what the app's own
//! dispatch runs — there is no second interpreter to keep in sync.

use serde::{Deserialize, Serialize};

use crate::commands::Command;

/// One recorded action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// A command, run through the same dispatch a menu click goes through.
    Command(Command),
    /// Text the user typed. Consecutive typing merges into one step, so a macro
    /// that inserts "h", "e", "l", "l", "o" one character at a time cannot
    /// happen.
    Insert(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub steps: Vec<Step>,
}

impl Macro {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            steps: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Append a step, merging consecutive typed text into a single insert.
    pub fn push(&mut self, step: Step) {
        if let Step::Insert(new) = &step {
            if let Some(Step::Insert(last)) = self.steps.last_mut() {
                last.push_str(new);
                return;
            }
        }
        self.steps.push(step);
    }
}

/// The recorder's state.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    pub recording: bool,
    /// The macro being built. When appending, it starts as the existing macro
    /// and the new steps go after the old ones.
    pub current: Macro,
    /// Recording into an existing macro (Notepad++'s "Append to Current
    /// Macro"), rather than replacing it.
    pub append: bool,
}

impl Recorder {
    /// Start a fresh recording, discarding the steps recorded so far.
    pub fn start(&mut self) {
        self.current = Macro::default();
        self.append = false;
        self.recording = true;
    }

    /// Start recording on top of `m`, keeping its steps.
    pub fn start_append(&mut self, m: Macro) {
        self.current = m;
        self.append = true;
        self.recording = true;
    }

    pub fn stop(&mut self) {
        self.recording = false;
    }

    pub fn record(&mut self, cmd: Command) {
        if self.recording {
            self.current.push(Step::Command(cmd));
        }
    }

    pub fn record_text(&mut self, text: &str) {
        if self.recording && !text.is_empty() {
            self.current.push(Step::Insert(text.to_string()));
        }
    }
}

/// The saved macros, as one JSON file. Notepad++ keeps them in `macros.xml`
/// next to the settings; the shape is ours because the recorded unit is a
/// command, not a Scintilla message.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroLibrary {
    pub macros: Vec<Macro>,
}

impl MacroLibrary {
    pub fn find(&self, name: &str) -> Option<&Macro> {
        self.macros.iter().find(|m| m.name == name)
    }

    /// Insert `m`, replacing a macro of the same name.
    pub fn put(&mut self, m: Macro) {
        match self.macros.iter_mut().find(|x| x.name == m.name) {
            Some(slot) => *slot = m,
            None => self.macros.push(m),
        }
    }
}

pub fn save(path: &std::path::Path, lib: &MacroLibrary) -> Result<(), String> {
    let s = serde_json::to_string_pretty(lib).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| e.to_string())
}

pub fn load(path: &std::path::Path) -> Result<MacroLibrary, String> {
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

/// Notepad++'s "Run Multiple" asks for a count; zero is meaningless, so a
/// macro always runs at least once.
pub fn run_count(requested: usize) -> usize {
    requested.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Command;

    #[test]
    fn consecutive_typed_text_merges_into_one_insert() {
        let mut m = Macro::default();
        m.push(Step::Insert("he".into()));
        m.push(Step::Insert("llo".into()));
        assert_eq!(m.len(), 1);
        assert_eq!(m.steps[0], Step::Insert("hello".into()));
    }

    #[test]
    fn a_command_between_two_inserts_keeps_them_separate() {
        let mut m = Macro::default();
        m.push(Step::Insert("ab".into()));
        m.push(Step::Command(Command::MoveLineUp));
        m.push(Step::Insert("cd".into()));
        assert_eq!(m.len(), 3);
        assert_eq!(m.steps[1], Step::Command(Command::MoveLineUp));
    }

    #[test]
    fn the_recorder_only_records_while_recording() {
        let mut r = Recorder::default();
        r.record(Command::MoveLineUp);
        r.record_text("no");
        assert!(r.current.is_empty(), "not recording yet");
        r.start();
        r.record(Command::MoveLineUp);
        r.record_text("yes");
        assert_eq!(r.current.len(), 2);
        r.stop();
        r.record(Command::MoveLineDown);
        assert_eq!(r.current.len(), 2, "stopped recording");
    }

    #[test]
    fn starting_fresh_discards_the_previous_steps() {
        let mut r = Recorder::default();
        r.start();
        r.record(Command::MoveLineUp);
        r.start();
        assert!(r.current.is_empty());
    }

    #[test]
    fn appending_keeps_the_existing_steps_and_adds_after_them() {
        let mut r = Recorder::default();
        let m = Macro {
            name: "two".into(),
            steps: vec![Step::Command(Command::MoveLineUp)],
        };
        r.start_append(m);
        r.record(Command::MoveLineDown);
        assert_eq!(r.current.len(), 2);
        assert_eq!(r.current.name, "two");
        assert!(r.append);
    }

    #[test]
    fn an_empty_text_insert_is_not_recorded() {
        let mut r = Recorder::default();
        r.start();
        r.record_text("");
        assert!(r.current.is_empty());
    }

    #[test]
    fn a_library_replaces_a_macro_of_the_same_name() {
        let mut lib = MacroLibrary::default();
        lib.put(Macro::new("a"));
        lib.put(Macro::new("b"));
        assert_eq!(lib.macros.len(), 2);
        let mut a = Macro::new("a");
        a.push(Step::Command(Command::MoveLineUp));
        lib.put(a);
        assert_eq!(lib.macros.len(), 2);
        assert_eq!(lib.find("a").unwrap().len(), 1);
        assert!(lib.find("c").is_none());
    }

    #[test]
    fn a_library_round_trips_through_the_file() {
        let mut lib = MacroLibrary::default();
        let mut m = Macro::new("indent and sort");
        m.push(Step::Command(Command::LineOp(3)));
        m.push(Step::Insert("  tabbed\ntext".into()));
        m.push(Step::Command(Command::SelectAll));
        lib.put(m);

        let dir = std::env::temp_dir().join(format!("macpad-macros-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("macros.json");
        save(&path, &lib).expect("save");
        let back = load(&path).expect("load");
        assert_eq!(back, lib, "the file is the library");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn run_multiple_always_runs_at_least_once() {
        assert_eq!(run_count(0), 1);
        assert_eq!(run_count(1), 1);
        assert_eq!(run_count(40), 40);
    }
}
