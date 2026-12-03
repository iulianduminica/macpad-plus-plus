//! `macpad-manifest` - describe a release's files, for the signature to cover.
//!
//! CI runs this over the artefacts it has just built. Every field the updater
//! will be told - the name, the download URL, the exact size, the SHA-256 - is
//! measured here from the bytes on disk, so the manifest cannot drift from the
//! release: a file that changed after packaging changes the hash, and a hash
//! that changed makes the signature stale, which is the point of signing it.
//!
//! Usage:
//!   macpad-manifest --dir <dist> --version 0.2.1 --base-url <https://…/download/v0.2.1>
//!       [--notes-url <url>] [--out <path>]

use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = need(&args, "--dir");
    let version = need(&args, "--version");
    let base = need(&args, "--base-url");
    let notes = value(&args, "--notes-url").unwrap_or_default();
    let (Some(dir), Some(version), Some(base)) = (dir, version, base) else {
        eprintln!(
            "usage: macpad-manifest --dir <dist> --version <v> --base-url <url> [--notes-url <url>] [--out <path>]"
        );
        exit(2);
    };
    let out = value(&args, "--out").unwrap_or_else(|| format!("{dir}/macpad-manifest.json"));
    if !base.starts_with("https://") {
        // The manifest is signed, and a signed manifest pointing at plain HTTP
        // is still refused by the app; failing at build time says which file is
        // wrong, in the job that wrote it.
        eprintln!("the base URL must be https: {base}");
        exit(2);
    }

    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| {
            eprintln!("cannot read {dir}: {e}");
            exit(1);
        })
        .filter_map(|e| e.ok())
        // Only files. `dist` also holds the unpacked portable folder, and CI
        // learned that the hard way: `std::fs::read` on a directory answers
        // "Access is denied" on Windows, which is a fine error for a program
        // that meant to open a file and a useless one for a release build.
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && !n.ends_with(".minisign") && n != "macpad-manifest.json")
        .collect();
    files.sort();
    if files.is_empty() {
        eprintln!("no release files in {dir}; a manifest with no assets is not a release");
        exit(1);
    }

    let base = base.trim_end_matches('/');
    let mut json = String::from("{\n  \"schema\": 1,\n");
    json.push_str(&format!("  \"version\": {:?},\n", version.trim()));
    json.push_str(&format!("  \"date\": {:?},\n", today()));
    json.push_str(&format!("  \"notes_url\": {notes:?},\n  \"assets\": [\n"));
    for (i, name) in files.iter().enumerate() {
        let path = format!("{dir}/{name}");
        let bytes = std::fs::read(&path).unwrap_or_else(|e| {
            eprintln!("cannot read {path}: {e}");
            exit(1);
        });
        let hash = macpad_updater::asset_sha256(&bytes);
        // The whole URL is one string: `{:?}` on the base alone closes the
        // quote before the name, and the manifest is not valid JSON. That is a
        // release CI cannot publish, so it is built as one value here.
        let url = format!("{base}/{}", name.replace('\\', "/"));
        json.push_str(&format!(
            "    {{\"name\": {:?}, \"url\": {:?}, \"size\": {}, \"sha256\": {:?}}}{}\n",
            name,
            url,
            bytes.len(),
            hash,
            if i + 1 == files.len() { "" } else { "," }
        ));
        println!("  {name}  {} bytes  {hash}", bytes.len());
    }
    json.push_str("  ]\n}\n");

    std::fs::write(&out, &json).unwrap_or_else(|e| {
        eprintln!("cannot write {out}: {e}");
        exit(1);
    });
    println!("wrote {out} with {} asset(s)", files.len());

    // Refuse to emit a manifest the app will not accept: the same parser the
    // updater uses, run here, so a bad release fails in CI and not on a machine.
    match macpad_updater::Manifest::parse(json.as_bytes()) {
        macpad_updater::ParseOutcome::Ok(_) => {}
        macpad_updater::ParseOutcome::Rejected(e) => {
            eprintln!("the manifest this run wrote is not acceptable to the updater: {e:?}");
            exit(1);
        }
    }
}

/// Today's date as `YYYY-MM-DD`, from the Unix clock: the build has no clock
/// crate, and a release date that is the packaging date is honest enough for the
/// dialog's own words. The conversion is the civil-from-days algorithm, in its
/// own reference form - an first attempt at it printed year 57, which a test
/// below is the reason cannot happen again.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(secs.div_euclid(86_400))
}

/// Days since 1970-01-01 to a proleptic Gregorian date.
fn civil_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }).div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe.div_euclid(1460) + doe.div_euclid(36_524) - doe.div_euclid(146_096))
        .div_euclid(365);
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe.div_euclid(4) - yoe.div_euclid(100));
    let mp = (5 * doy + 2).div_euclid(153);
    let d = doy - (153 * mp + 2).div_euclid(5) + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{:02}-{d:02}", m)
}

fn value(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn need(args: &[String], flag: &str) -> Option<String> {
    value(args, flag).filter(|v| !v.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days_land_on_known_dates() {
        assert_eq!(civil_from_days(0), "1970-01-01", "the epoch");
        assert_eq!(civil_from_days(1), "1970-01-02");
        assert_eq!(
            civil_from_days(59),
            "1970-03-01",
            "1970 was not a leap year"
        );
        assert_eq!(civil_from_days(-1), "1969-12-31", "before the epoch");
        assert_eq!(civil_from_days(19_567), "2023-07-29");
        assert_eq!(civil_from_days(20_089), "2025-01-01");
        assert_eq!(
            civil_from_days(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs() as i64
                    / 86_400
            )
            .split('-')
            .next()
            .unwrap()
            .len(),
            4,
            "a four-digit year, not year 57"
        );
    }
}
