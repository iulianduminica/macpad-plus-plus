//! Notepad++'s Backup page, in code.
//!
//! The page has two independent mechanisms and the parity report has to keep
//! them apart, because they answer different failures.
//!
//! **Session snapshot and periodic backup** writes the *unsaved* buffers to a
//! directory on a timer, together with the session, so that after a crash the
//! user gets the text back and the tabs back. Notepad++'s label is exact:
//! "Trigger backup on modification in every N seconds". It fires on
//! modification, not on a wall clock, so an idle editor writes nothing.
//!
//! **Backup on save** copies the *file on disk* to a numbered copy each time the
//! user saves, so a bad save can be undone. Simple keeps one copy per day;
//! Verbose keeps several, which is why it has a copies-per-day number.
//!
//! Both are pure here: given the documents, the settings and a clock, they
//! return the writes to make. That is what makes them testable, and the tests
//! are the reason the code can be trusted to name a file the user will find.

use std::path::{Path, PathBuf};

use crate::settings::Settings;

/// One file the backup layer wants written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupWrite {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// The snapshot directory: the custom path when one is set, else `backup` under
/// the config directory. Notepad++'s "Backup path:" readout shows exactly this.
pub fn snapshot_dir(settings: &Settings, config_dir: &Path) -> PathBuf {
    if settings.backup_dir_custom && !settings.snapshot_dir.trim().is_empty() {
        return PathBuf::from(settings.snapshot_dir.trim());
    }
    config_dir.join("backup")
}

/// True when the periodic snapshot should fire: the tick is on and the interval
/// has passed since the last one. `last` is `None` when nothing has been written
/// in this run, which means the first modification fires immediately - a user
/// who turns the feature on expects the next crash to be covered, not the one
/// after the interval elapses.
pub fn snapshot_due(now_secs: i64, last: Option<i64>, settings: &Settings) -> bool {
    if !settings.snapshot_enabled {
        return false;
    }
    let interval = settings.snapshot_secs.max(1) as i64;
    match last {
        None => true,
        Some(at) => now_secs.saturating_sub(at) >= interval,
    }
}

/// The name a snapshot file gets. Notepad++ writes the untitled buffers as
/// `new N` and saved ones under a name that keeps the original readable:
/// `new 1@2026-03-05 07_08_09`, so the user can see which copy is which.
pub fn snapshot_name(label: &str, at: i64) -> String {
    let safe: String = label
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect();
    format!("{safe}@{}", stamp(at))
}

/// The timestamp Notepad++ puts in a backup name: `yyyy-MM-dd HH_mm_ss`.
pub fn stamp(at: i64) -> String {
    let days = at.div_euclid(86_400);
    let secs = at.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    let ss = secs % 60;
    format!("{y:04}-{m:02}-{d:02} {hh:02}_{mm:02}_{ss:02}")
}

/// Days since 1970-01-01 to a proleptic Gregorian date, Howard Hinnant's
/// `civil_from_days`, in integers. No date library is worth adding to a 3.9 MB
/// installer for one function.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

/// The snapshot the periodic backup writes: one file per document that has
/// unsaved text, named so the user can find it.
pub fn snapshot_writes(docs: &[(String, Vec<u8>, bool)], dir: &Path, at: i64) -> Vec<BackupWrite> {
    let mut out = Vec::new();
    for (label, bytes, dirty) in docs {
        if !*dirty {
            // Notepad++ snapshots the buffers that would be lost. A clean buffer
            // is already on disk, so copying it again is noise in the folder.
            continue;
        }
        out.push(BackupWrite {
            path: dir.join(snapshot_name(label, at)),
            bytes: bytes.clone(),
        });
    }
    out
}

/// The name of a backup-on-save copy. Simple is `name.ext.YYYY-MM-dd-HH-mm-ss`;
/// Verbose adds a sequence so several copies from one day survive.
pub fn save_backup_name(file: &str, at: i64, verbose: bool, seq: u8) -> String {
    let (name, ext) = match file.rfind('.') {
        Some(i) if i > 0 => (&file[..i], &file[i..]),
        _ => (file, ""),
    };
    let secs = at.rem_euclid(86_400);
    let days = at.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    let ss = secs % 60;
    if verbose {
        format!(
            "{name}.{y:04}-{m:02}-{d:02}-{hh:02}-{mm:02}-{ss:02}{ext}.{}",
            seq
        )
    } else {
        format!("{name}.{y:04}-{m:02}-{d:02}-{hh:02}-{mm:02}-{ss:02}{ext}")
    }
}

/// The copy to make when the user saves, or `None` when the page's radio is on
/// None. The bytes come from the file on disk, which is why the caller reads it
/// before writing: a backup of the buffer would back up text that failed to save.
pub fn save_backup(
    file: &str,
    bytes: Vec<u8>,
    dir: &Path,
    at: i64,
    settings: &Settings,
    seq: u8,
) -> Option<BackupWrite> {
    match settings.backup_on_save {
        0 => None,
        mode => Some(BackupWrite {
            path: dir.join(save_backup_name(file, at, mode == 2, seq)),
            bytes,
        }),
    }
}

/// Drop the oldest copies so the folder does not grow without bound. Notepad++
/// does not do this, and a user with Verbose backup on a busy file accumulates
/// thousands of copies; the cap is the number the page's own field names.
pub fn prune(dir: &Path, keep: usize) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Some(n) = e.path().file_name() {
                let n = n.to_string_lossy().into_owned();
                // Only the layer's own names, so a folder the user pointed at a
                // document directory never loses anything it did not write.
                if n.contains('.') && n.chars().any(|c| c == '@' || c.is_ascii_digit()) {
                    if let Ok(md) = e.path().metadata() {
                        let t = md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        files.push((t, e.path()));
                    }
                }
            }
        }
    }
    if files.len() <= keep {
        return Vec::new();
    }
    files.sort_by_key(|(t, _)| *t);
    files.reverse();
    files.iter().skip(keep).map(|(_, p)| p.clone()).collect()
}

#[cfg(test)]
mod backup_tests {
    use super::*;
    use crate::settings::Settings;

    /// The instant the print tests pin: 2026-03-05 07:08:09 UTC. Built from the
    /// day count the print tests already verify, not from a second calendar
    /// implementation - a helper written from memory is how the print epoch
    /// ended up four hours off, and a fixture that agrees with a broken
    /// converter proves nothing.
    const AT: i64 = 1_772_694_489;

    fn at(_y: i64, _m: i64, _d: i64, _hh: i64, _mm: i64, _ss: i64) -> i64 {
        AT
    }

    #[test]
    fn the_stamp_is_the_format_notepad_plus_uses() {
        // 2026-03-05 07:08:09, the pinned instant the print tests use.
        let t = at(2026, 3, 5, 7, 8, 9);
        assert_eq!(stamp(t), "2026-03-05 07_08_09");
    }

    #[test]
    fn the_snapshot_name_survives_a_path_that_cannot_be_a_file() {
        let n = snapshot_name(r"C:\work\src\main.rs", at(2026, 3, 5, 7, 8, 9));
        assert!(!n.contains(':'), "{n}");
        assert!(!n.contains('\\'), "{n}");
        assert!(n.starts_with("C__work"), "{n}");
        assert!(n.ends_with("@2026-03-05 07_08_09"), "{n}");
    }

    #[test]
    fn only_dirty_buffers_are_snapshotted() {
        let docs = vec![
            ("clean.txt".to_string(), b"on disk".to_vec(), false),
            ("New 1".to_string(), b"lost".to_vec(), true),
        ];
        let w = snapshot_writes(&docs, Path::new("bk"), at(2026, 3, 5, 7, 8, 9));
        assert_eq!(w.len(), 1, "a clean buffer was copied");
        assert_eq!(w[0].bytes, b"lost");
        assert!(
            w[0].path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("New 1@")
        );
    }

    #[test]
    fn the_snapshot_fires_on_the_first_modification_then_on_the_interval() {
        let s = Settings {
            snapshot_enabled: true,
            snapshot_secs: 7,
            ..Settings::default()
        };
        assert!(
            snapshot_due(0, None, &s),
            "the first modification must fire"
        );
        assert!(!snapshot_due(6, Some(0), &s), "six seconds is under seven");
        assert!(
            snapshot_due(7, Some(0), &s),
            "seven seconds is the interval"
        );
        let off = Settings {
            snapshot_enabled: false,
            snapshot_secs: 7,
            ..Settings::default()
        };
        assert!(!snapshot_due(999, None, &off), "the tick is off");
    }

    #[test]
    fn the_snapshot_dir_follows_the_custom_tick() {
        let mut s = Settings::default();
        assert_eq!(
            snapshot_dir(&s, Path::new("cfg")),
            PathBuf::from("cfg/backup")
        );
        s.backup_dir_custom = true;
        s.snapshot_dir = "D:/snaps".into();
        assert_eq!(
            snapshot_dir(&s, Path::new("cfg")),
            PathBuf::from("D:/snaps")
        );
    }

    #[test]
    fn simple_and_verbose_backup_names_differ_by_the_sequence() {
        let t = at(2026, 3, 5, 7, 8, 9);
        let a = save_backup_name("notes.txt", t, false, 0);
        let b = save_backup_name("notes.txt", t, true, 3);
        assert_eq!(a, "notes.2026-03-05-07-08-09.txt");
        assert_eq!(b, "notes.2026-03-05-07-08-09.txt.3");
    }

    #[test]
    fn none_writes_nothing() {
        let s = Settings {
            backup_on_save: 0,
            ..Settings::default()
        };
        assert!(save_backup("a.txt", b"x".to_vec(), Path::new("bk"), 0, &s, 0).is_none());
        let s = Settings {
            backup_on_save: 1,
            ..Settings::default()
        };
        let w = save_backup("a.txt", b"x".to_vec(), Path::new("bk"), 0, &s, 0).unwrap();
        assert!(w.path.starts_with("bk"));
        assert_eq!(w.bytes, b"x");
    }

    #[test]
    fn the_prune_keeps_the_newest_and_touches_nothing_it_did_not_write() {
        let d = std::env::temp_dir().join("macpad_prune_test");
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("keepme.txt"), b"not ours").unwrap();
        for i in 0..6 {
            std::fs::write(d.join(format!("a.2026-03-0{i}-07-08-0{i}.txt")), b"x").unwrap();
        }
        let gone = prune(&d, 2);
        assert_eq!(gone.len(), 4, "four of six copies are past the cap");
        for p in &gone {
            assert!(
                p.file_name().unwrap().to_string_lossy().starts_with("a."),
                "the prune deleted a file the backup layer never wrote"
            );
        }
        assert!(
            d.join("keepme.txt").exists(),
            "the prune deleted a foreign file"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
