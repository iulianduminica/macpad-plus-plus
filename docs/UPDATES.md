# Updates, and who is allowed to offer one

MacPad++ checks for an update, says what it found, and stops there. It never installs
anything without being asked, and it never acts on an answer it cannot verify. This
file records how that works and how the release key is held, because the difference
between an updater and a download endpoint is a piece of paper.

## What is checked, in order

1. **The signature.** A release publishes `macpad-manifest.json` and
   `macpad-manifest.json.minisign`. The signature is checked against the public key
   compiled into this program from `keys/macpad-minisign.pub`. Nothing in the
   manifest is read before that check passes: a version, a URL and a hash that
   anyone can type are not information, they are input.
2. **The manifest's own shape.** `schema` must be the version this program
   implements; asset names may not contain a path separator; every URL must be
   HTTPS; a size of zero and a hash that is not 64 lowercase hex characters are
   refused. A manifest the program would refuse is a build failure in CI, not a
   message on someone's screen.
3. **That the manifest describes the release it came from.** The version in the
   manifest must be the version the release page reports. A signed manifest for a
   different build is signed, well-formed, and a lie about this release.
4. **The bytes, twice.** Each file is fetched into a staging folder under the temp
   directory; `Content-Length` is compared to the manifest's size while downloading,
   and the SHA-256 of what landed on disk is compared to the manifest's hash. A set
   where one file fails is refused as a set.
5. **That this process may write there.** The plan names each target and its
   `.old` backup. If a write probe says the install folder belongs to the system,
   the program says so and hands off to the installer; it does not elevate itself.

A refusal is a sentence, not a spinner. `the newest release publishes no signed
manifest`, `the signed manifest lists 0.2.2, the release page reports 0.2.1` and
`the bytes received are not the bytes the manifest describes` are answers a person
can act on, and they are the designed outcomes, not error paths.

## Replacing files, and the undo

`apply` renames the current file to `<name>.old`, copies the staged bytes into the
real name, and deletes the `.old` entries only after every copy succeeded — until
that moment they are the way back. If a copy fails, the earlier entries are restored
in reverse order, and the answer is `RolledBack` (nothing installed) or, if a
restoration itself failed, `Mixed`, whose message says plainly that some files are
new and some are old and that the program should be reinstalled from the download
page. A half-installed update is a program whose version number describes files it
no longer contains.

A running executable is renamed, not deleted, because Windows lets a directory
entry of a mapped image be renamed and not deleted. The consequence is documented in
the code and in a test: after updating a running program, one `.old` file stays
until the program exits, and the next update replaces it — `std::fs::rename` on
Windows is `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`.

The installer handoff is `MacPad-Setup.exe`, whose manifest declares
`level="requireAdministrator"`; the build reads that resource back out with `mt.exe`,
so the elevation is a checked fact about the shipped file. There is no
`ShellExecuteW("runas")` in the updater: a second elevation path with a second prompt
and no installer behind it is not a safety feature.

## The release key

The public key is committed: `keys/macpad-minisign.pub`. The private key belongs to
the person who publishes, and to nothing else.

Generate one:

```
cargo run --release -p macpad-updater --bin macpad-keygen -- \
  --pub macpad-minisign.pub --secret macpad-secret.key
```

Set the secret in the repository: **Settings → Secrets and variables → Actions →
`MACPAD_SIGNING_KEY`**, its value the whole contents of `macpad-secret.key`. The
secret is read once per run, written to a file next to the binary that signs, and
deleted immediately after.

Then the release's manifest is signed, and CI verifies it before the job passes:

```
cargo run --release -p macpad-updater --bin macpad-manifest -- \
  --dir dist --version 0.2.1 --base-url https://github.com/<owner>/<repo>/releases/download/v0.2.1
cargo run --release -p macpad-updater --bin macpad-sign -- \
  --manifest dist/macpad-manifest.json --key signing.key
cargo run --release -p macpad-updater --bin macpad-check -- \
  --manifest dist/macpad-manifest.json --signature dist/macpad-manifest.json.minisign
```

`macpad-check` prints `TRUSTED` and exits 0, or prints `UNTRUSTED` and exits 1.
**With no secret set, the release ships an unsigned manifest and the run summary
says so** — `manifest: **unsigned** - no signing key in this repository's secrets;
the updater will refuse it`. That is the state of `v0.2.1`: the manifest lists all
five assets and every published file's SHA-256 matches it, and installed programs
refuse to offer the update, which is the correct answer to an inventory nobody
signed.

`macpad-apply` runs the same chain on the command line, for a portable install:

```
cargo run --release -p macpad-updater --bin macpad-apply -- \
  --manifest macpad-manifest.json --signature macpad-manifest.json.minisign \
  --staged <dir with the verified files> --install <the install folder>
```

Without `--apply` it prints the plan and changes nothing, which is what makes a
rehearsal safe.

## A format note, so nobody is surprised

The signature envelope is minisign's format — the two base64 blocks, `untrusted`
comment line included — and the Ed25519 signature is over `keynum || pubkey ||
message`. That is a deliberate deviation from upstream minisign, which salts the
message with Argon2id. The consequence: `minisign -V` will not verify what
`macpad-sign` produces, and `macpad-check` will not verify what `minisign -S`
produces. The signing tool, the verification tool, the key and the program that
obeys the answer are all in this repository and covered by its tests. Anyone who
needs interop with the `minisign` command should read `crates/updater/src/sign.rs`
before deciding this is the right trade.

## The manifest describes the release, not one job's folder

The manifest is produced by the `Release manifest, signed` job, which depends on the
Windows, macOS and Linux jobs and downloads their artifacts. Measuring a job's own
`dist` misses the files built elsewhere: `v0.2.1` first shipped a manifest of three
assets for a release of five, and later acquired a five-asset manifest from a
**different run**, whose rebuilt bytes differ by hundreds of bytes — so the files
and the inventory disagreed, and the updater refused everything. It was fixed by
republishing the files from the run whose manifest covers them. The rule is simple
and it is the reason this section exists: **a release's manifest is generated by the
run that built its files.**
