param([Parameter(Mandatory = $true)][string]$Root)
$ErrorActionPreference = 'Stop'
$p = "$Root\app\src\keymap.rs"
$t = [System.IO.File]::ReadAllText($p, [System.Text.Encoding]::UTF8)

$fn = @'
    /// Notepad++'s "Validate shortcuts.xml", applied to the file we actually
    /// use. `load` is deliberately forgiving - a missing file is normal, a bad
    /// line is skipped - and forgiving is the right behaviour at startup, where
    /// a broken file must not stop the editor from opening. It is the wrong
    /// behaviour when the user wants to know why their edit did not take effect:
    /// every failure is silent, so a typo in a command id reads as "the editor
    /// ignored me". This reports each one.
    pub fn validate(path: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let Ok(text) = std::fs::read_to_string(path) else {
            problems.push(format!("cannot read {} (it may not exist)", path.display()));
            return problems;
        };
        let Ok(file) = toml::from_str::<ShortcutFile>(&text) else {
            problems.push(format!("{} is not valid TOML", path.display()));
            return problems;
        };
        let defaults = Self::defaults();
        let mut seen: std::collections::HashMap<Accel, String> = std::collections::HashMap::new();
        for (n, e) in file.shortcut.iter().enumerate() {
            let Some(accel) = Accel::parse(&e.key) else {
                problems.push(format!(
                    "entry {}: "{}" is not a key I recognise (use Ctrl+, Alt+, Shift+ and a key name)",
                    n + 1,
                    e.key
                ));
                continue;
            };
            if !e.command.is_empty() {
                let known = command_from_id(&e.command).is_some();
                if !known {
                    problems.push(format!(
                        "entry {}: "{}" is not a command (entry {} on {})",
                        n + 1,
                        e.command,
                        e.key,
                        path.display()
                    ));
                }
            }
            if let Some(prev) = seen.get(&accel) {
                problems.push(format!(
                    "entry {}: "{}" is bound twice, also at entry {prev}",
                    n + 1,
                    e.key
                ));
            }
            seen.insert(accel, (n + 1).to_string());
            // A binding that reproduces a default is not an error, but it is
            // dead weight in the file and it hides the real customisation from
            // anyone reading it, so it is worth naming.
            if !e.command.is_empty()
                && defaults.get(&accel).is_some_and(|c| command_id(c) == e.command)
            {
                problems.push(format!(
                    "entry {}: "{}" on {} is already the built-in binding",
                    n + 1,
                    e.command,
                    e.key
                ));
            }
        }
        problems
    }

'@
$anchor = '    /// Write the table out, recording only what differs from the defaults:'
if (-not $t.Contains($anchor)) { Write-Output "ANCHOR MISSING"; exit 1 }
$t = $t.Replace($anchor, ($fn + $anchor))
[System.IO.File]::WriteAllText($p, $t, (New-Object System.Text.UTF8Encoding $false))
Write-Output "validate added"
