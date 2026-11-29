<!--
One thing per pull request. If it fixes an issue, link it, so the issue closes
when this merges.
-->

fix #

## What changed

One paragraph. Say what the code does now that it did not do before, in terms a
user would notice.

## Why

The problem this solves, and why this approach rather than the obvious other
one.

## Checks

Paste the real output, not a claim that it passed.

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

If the change touches behaviour measured against Notepad++, also run the
verifiers in `tools/` and paste their summary lines. See `AUDIT.md` for which
one covers what.

## Size

The installer is 4,413,096 bytes today. If this adds a dependency, paste the
new size from `powershell -File tools/package.ps1` and say what the dependency
bought.

## Plugin ABI

Tick this if you changed anything in `crates/plugins`, `vendor/`, the message
constants, `HANDLED`, `name_of`, or the docking structs.

- [ ] I did not change the plugin ABI
- [ ] I changed it, and the layout test in `crates/plugins/src/abi.rs` passes
      with the new offsets written down and explained

The layout test pins the size, the alignment and every field offset of the
struct shared with a plugin. A plugin is foreign code: if the offsets move, the
plugin reads garbage, and nothing at runtime will say so.

## Screenshots

For anything visible, attach a before and after. `tools/shot.ps1` captures the
real window.

## Disclosure

Say whether an AI tool wrote any of this, and which one. Notepad++'s own
contribution rules require it, and it is a fair rule to keep.
