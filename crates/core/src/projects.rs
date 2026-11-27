// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright the MacPad++ contributors

//! Notepad++'s Project Panels.
//!
//! Upstream has three panels, each holding named projects, each project holding
//! a list of files. The point is a list you build once and return to: the panel
//! is not a directory listing, it is a *selection*, which is why a project keeps
//! its files in the order they were added and why removing one is a normal
//! operation.
//!
//! This module is the data and the operations on it, with tests. The panel is
//! only a view of it, and the file format is a `toml` round-trip, so the
//! interesting cases - adding, removing, renaming, moving a file between
//! projects - are all checkable here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One project: a name and the files it lists.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// The project name.
    pub name: String,
    /// The files, in the order they were added.
    #[serde(default)]
    pub files: Vec<PathBuf>,
}

/// The three panels, addressed 0..=2 as upstream numbers them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPanels {
    /// Panel 1.
    #[serde(default)]
    pub one: Vec<Project>,
    /// Panel 2.
    #[serde(default)]
    pub two: Vec<Project>,
    /// Panel 3.
    #[serde(default)]
    pub three: Vec<Project>,
}

impl ProjectPanels {
    /// The projects of one panel.
    pub fn panel(&self, which: usize) -> &Vec<Project> {
        match which {
            0 => &self.one,
            1 => &self.two,
            _ => &self.three,
        }
    }

    /// The projects of one panel, mutably.
    pub fn panel_mut(&mut self, which: usize) -> &mut Vec<Project> {
        match which {
            0 => &mut self.one,
            1 => &mut self.two,
            _ => &mut self.three,
        }
    }

    /// Add a project to a panel. An empty name becomes "Project N" so the panel
    /// always has something to show, and a name already in the panel gets a
    /// number rather than colliding.
    pub fn add_project(&mut self, which: usize, name: &str) -> usize {
        let list = self.panel_mut(which);
        let base = if name.trim().is_empty() {
            format!("Project {}", list.len() + 1)
        } else {
            name.trim().to_string()
        };
        let mut name = base.clone();
        let mut n = 2;
        while list.iter().any(|p| p.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        list.push(Project {
            name,
            files: Vec::new(),
        });
        list.len() - 1
    }

    /// Remove a project from a panel.
    pub fn remove_project(&mut self, which: usize, index: usize) -> bool {
        let list = self.panel_mut(which);
        if index >= list.len() {
            return false;
        }
        list.remove(index);
        true
    }

    /// Rename a project. Returns false when the index is out of range.
    pub fn rename_project(&mut self, which: usize, index: usize, name: &str) -> bool {
        match self.panel_mut(which).get_mut(index) {
            Some(p) => {
                p.name = name.trim().to_string();
                true
            }
            None => false,
        }
    }

    /// Add files to a project. A file already listed is not added twice: a
    /// project is a set of files shown in a list, and a duplicate would open a
    /// second tab for the same path.
    pub fn add_files(&mut self, which: usize, project: usize, files: &[PathBuf]) -> usize {
        let Some(p) = self.panel_mut(which).get_mut(project) else {
            return 0;
        };
        let mut added = 0;
        for f in files {
            if !p.files.contains(f) {
                p.files.push(f.clone());
                added += 1;
            }
        }
        added
    }

    /// Remove one file from a project, leaving the file on disk alone.
    pub fn remove_file(&mut self, which: usize, project: usize, file: usize) -> bool {
        let Some(p) = self.panel_mut(which).get_mut(project) else {
            return false;
        };
        if file >= p.files.len() {
            return false;
        }
        p.files.remove(file);
        true
    }

    /// Move a file from one project to another, across panels if asked. Returns
    /// false when the source does not exist; the destination project is created
    /// by the caller, not here.
    pub fn move_file(
        &mut self,
        from_panel: usize,
        from_project: usize,
        file: usize,
        to_panel: usize,
        to_project: usize,
    ) -> bool {
        let Some(path) = self
            .panel(from_panel)
            .get(from_project)
            .and_then(|p| p.files.get(file))
            .cloned()
        else {
            return false;
        };
        if !self.remove_file(from_panel, from_project, file) {
            return false;
        }
        self.add_files(to_panel, to_project, std::slice::from_ref(&path));
        true
    }

    /// Every file in every project of every panel, in panel order, duplicates
    /// removed. Used by "open everything in this panel".
    pub fn all_files(&self, which: usize) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for p in self.panel(which) {
            for f in &p.files {
                if !out.contains(f) {
                    out.push(f.clone());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn p(s: &str) -> PathBuf {
        Path::new(s).to_path_buf()
    }

    #[test]
    fn a_project_with_no_name_gets_a_number() {
        let mut pp = ProjectPanels::default();
        let i = pp.add_project(0, "");
        assert_eq!(pp.panel(0)[i].name, "Project 1");
        let j = pp.add_project(0, "   ");
        assert_eq!(pp.panel(0)[j].name, "Project 2");
    }

    #[test]
    fn a_duplicate_name_gets_a_suffix_instead_of_colliding() {
        let mut pp = ProjectPanels::default();
        pp.add_project(0, "Work");
        let j = pp.add_project(0, "Work");
        assert_eq!(pp.panel(0)[j].name, "Work 2");
    }

    #[test]
    fn the_three_panels_are_independent() {
        let mut pp = ProjectPanels::default();
        pp.add_project(0, "One");
        pp.add_project(2, "Three");
        assert_eq!(pp.panel(0).len(), 1);
        assert_eq!(pp.panel(1).len(), 0);
        assert_eq!(pp.panel(2).len(), 1);
        assert_eq!(pp.panel(2)[0].name, "Three");
    }

    #[test]
    fn files_keep_the_order_they_were_added_in() {
        let mut pp = ProjectPanels::default();
        let i = pp.add_project(0, "Work");
        pp.add_files(0, i, &[p("b.txt"), p("a.txt"), p("c.txt")]);
        assert_eq!(
            pp.panel(0)[i].files,
            vec![p("b.txt"), p("a.txt"), p("c.txt")]
        );
    }

    #[test]
    fn a_file_already_in_a_project_is_not_added_twice() {
        let mut pp = ProjectPanels::default();
        let i = pp.add_project(0, "Work");
        pp.add_files(0, i, &[p("a.txt")]);
        let added = pp.add_files(0, i, &[p("a.txt"), p("b.txt")]);
        assert_eq!(added, 1);
        assert_eq!(pp.panel(0)[i].files, vec![p("a.txt"), p("b.txt")]);
    }

    #[test]
    fn removing_a_file_leaves_the_others_in_order() {
        let mut pp = ProjectPanels::default();
        let i = pp.add_project(0, "Work");
        pp.add_files(0, i, &[p("a"), p("b"), p("c")]);
        assert!(pp.remove_file(0, i, 1));
        assert_eq!(pp.panel(0)[i].files, vec![p("a"), p("c")]);
        assert!(!pp.remove_file(0, i, 9));
    }

    #[test]
    fn a_file_can_move_between_projects_and_between_panels() {
        let mut pp = ProjectPanels::default();
        let a = pp.add_project(0, "A");
        let b = pp.add_project(2, "B");
        pp.add_files(0, a, &[p("x"), p("y")]);
        assert!(pp.move_file(0, a, 0, 2, b));
        assert_eq!(pp.panel(0)[a].files, vec![p("y")]);
        assert_eq!(pp.panel(2)[b].files, vec![p("x")]);
        assert!(!pp.move_file(0, a, 9, 2, b));
    }

    #[test]
    fn renaming_a_project_works_and_out_of_range_does_not() {
        let mut pp = ProjectPanels::default();
        let i = pp.add_project(1, "Old");
        assert!(pp.rename_project(1, i, "  New  "));
        assert_eq!(pp.panel(1)[i].name, "New");
        assert!(!pp.rename_project(1, 42, "Nope"));
    }

    #[test]
    fn all_files_collects_every_project_and_drops_duplicates() {
        let mut pp = ProjectPanels::default();
        let a = pp.add_project(0, "A");
        let b = pp.add_project(0, "B");
        pp.add_files(0, a, &[p("x"), p("y")]);
        pp.add_files(0, b, &[p("y"), p("z")]);
        assert_eq!(pp.all_files(0), vec![p("x"), p("y"), p("z")]);
        assert_eq!(pp.all_files(1).len(), 0);
    }

    #[test]
    fn the_panels_round_trip_through_toml() {
        let mut pp = ProjectPanels::default();
        let a = pp.add_project(0, "Work");
        pp.add_files(0, a, &[p("C:\\src\\a.rs"), p("C:\\src\\b.rs")]);
        pp.add_project(2, "Scratch");
        let text = toml::to_string(&pp).expect("serialize");
        let back: ProjectPanels = toml::from_str(&text).expect("deserialize");
        assert_eq!(back, pp);
    }

    #[test]
    fn adding_files_to_a_missing_project_adds_nothing() {
        let mut pp = ProjectPanels::default();
        assert_eq!(pp.add_files(0, 5, &[p("a")]), 0);
    }
}
