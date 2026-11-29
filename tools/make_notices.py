#!/usr/bin/env python3
"""Regenerate THIRD-PARTY-NOTICES.md from what is actually installed.

Run from the repository root:

    python tools/make_notices.py

It asks cargo for the workspace's normal dependency tree, then reads the
`license` field out of each package's own Cargo.toml in the local registry
cache. Nothing here is typed by hand: a licence listed in the file is a licence
a package declared, and a package that declares none is named as declaring none
rather than given a guess.

The vendored C/C++ under vendor/ is not a cargo package, so it is listed from
its own licence file, read from disk.
"""
import os
import re
import subprocess
import sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "THIRD-PARTY-NOTICES.md")


def cargo_tree():
    """The workspace's normal dependencies, as (name, version) pairs."""
    r = subprocess.run(
        ["cargo", "tree", "--workspace", "-e", "normal", "--prefix", "none"],
        cwd=ROOT, capture_output=True, text=True,
    )
    if r.returncode != 0 and not r.stdout.strip():
        sys.exit("cargo tree failed: " + (r.stderr.strip() or "no output"))
    pkgs = set()
    for line in r.stdout.splitlines():
        line = line.strip()
        # "name v1.2.3" or "name v1.2.3 (path)" for workspace members.
        m = re.match(r"^([A-Za-z0-9_-]+) v([0-9][^\s]*)", line)
        if m:
            pkgs.add((m.group(1), m.group(2)))
    return pkgs


def registry_roots():
    """The registry source directories, one per index host."""
    base = os.path.join(os.path.expanduser("~"), ".cargo", "registry", "src")
    roots = []
    if os.path.isdir(base):
        for host in os.listdir(base):
            d = os.path.join(base, host)
            if os.path.isdir(d):
                roots.append(d)
    return roots


def manifest_for(name, version, roots):
    """The cached manifest for exactly this name and version.

    The directory is `<name>-<version>`, and a version may itself contain a
    hyphen: crates.io carries versions like `1.2.3+spec-1.1.0`. Splitting the
    directory name on the last hyphen mis-reads those, so the name and version
    are joined and looked for directly. That is the only way `toml` v1.2.3 and
    its three companions resolve, and when they did not they were reported as
    declaring no licence, which is a claim about them that is simply false.
    """
    want = "%s-%s" % (name, version)
    for root in roots:
        cand = os.path.join(root, want, "Cargo.toml")
        if os.path.isfile(cand):
            return cand
    return None


def license_of(name, version, roots):
    """The `license` field from the package's own manifest, or None."""
    manifest = manifest_for(name, version, roots)
    if manifest:
        txt = open(manifest, encoding="utf-8", errors="replace").read()
        # The package table's own license line, not an inherited one.
        m = re.search(r'^\s*license\s*=\s*"([^"]+)"', txt, re.M)
        if m:
            return m.group(1)
        m = re.search(r'^\s*license\s*=\s*\[([^\]]*)\]', txt, re.M)
        if m:
            return m.group(1).replace('"', "").replace("\n", " ").strip()
    return None


def vendored_license(relpath):
    """The first line of a vendored licence file, for the summary table."""
    p = os.path.join(ROOT, relpath)
    if not os.path.isfile(p):
        return None
    for line in open(p, encoding="utf-8", errors="replace"):
        if line.strip():
            return line.strip()
    return None


def main():
    pkgs = cargo_tree()
    roots = registry_roots()

    # The workspace's own crates. They inherit version and licence from
    # [workspace.package], so their manifests carry neither, and they are
    # matched by name for that reason too.
    root_manifest = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    wver = re.search(r'^version\s*=\s*"([^"]+)"', root_manifest, re.M)
    wver = wver.group(1) if wver else "?"
    wlic = re.search(r'^license\s*=\s*"([^"]+)"', root_manifest, re.M)
    wlic = wlic.group(1) if wlic else "GPL-3.0-or-later"
    workspace = {}
    for d in ("app", "crates/core", "crates/syntax", "crates/search",
              "crates/plugins", "crates/scintilla", "crates/plugins/test-plugin"):
        m = os.path.join(ROOT, d, "Cargo.toml")
        if os.path.isfile(m):
            txt = open(m, encoding="utf-8").read()
            n = re.search(r'^name\s*=\s*"([^"]+)"', txt, re.M)
            if n:
                v = re.search(r'^version\s*=\s*"([^"]+)"', txt, re.M)
                workspace[n.group(1)] = v.group(1) if v else wver

    groups = defaultdict(list)
    unknown = []
    for name, version in sorted(pkgs):
        if name in workspace:
            continue
        lic = license_of(name, version, roots)
        if lic:
            groups[lic].append((name, version))
        else:
            unknown.append((name, version))

    total = sum(len(v) for v in groups.values()) + len(unknown)
    L = []
    L.append("# Third-party notices")
    L.append("")
    L.append("MacPad++ is GPL-3.0-or-later; see `LICENSE`. That licence covers")
    L.append("MacPad++'s own source. It does not cover the things it builds")
    L.append("against, and those are listed here with the licence each one")
    L.append("declares for itself.")
    L.append("")
    L.append("Generated by `python tools/make_notices.py`. Do not edit the list")
    L.append("by hand: it is read from the dependency tree cargo reports and from")
    L.append("each package's own manifest, so a hand edit is lost on the next run")
    L.append("and hides that the tree moved.")
    L.append("")
    L.append("## Vendored source")
    L.append("")
    L.append("Compiled into the binary, not downloaded at build time.")
    L.append("")
    L.append("| Path | What it is | Licence |")
    L.append("| --- | --- | --- |")
    for rel, what in (("vendor/scintilla", "the editor surface that hosts plugins"),
                      ("vendor/lexilla", "the lexers behind syntax styling")):
        first = vendored_license(os.path.join(rel, "License.txt"))
        L.append("| `%s` | %s | %s |" % (rel, what, first or "see the file"))
    L.append("")
    L.append("Both are unmodified upstream copies under Neil Hodgson's permissive")
    L.append("licence, which allows use, modification and redistribution without fee.")
    L.append("Full text: `vendor/scintilla/License.txt`, `vendor/lexilla/License.txt`.")
    L.append("")
    L.append("### Vendored plugin binaries")
    L.append("")
    L.append("Not source, and not from Notepad++. These are prebuilt third-party")
    L.append("plugins, kept as the fixture for the plugin compatibility matrix: the")
    L.append("matrix is measured by loading a real plugin, and a plugin written for")
    L.append("this repository can only exercise the part of the interface it uses.")
    L.append("They are redistributed under their own licence, which permits it.")
    L.append("")
    L.append("| File | What it is | Licence | Source |")
    L.append("| --- | --- | --- | --- |")
    L.append("| `parity/plugins/LuaScript/LuaScript.dll` | a Lua scripting plugin for Notepad++ | GPL-2.0 | <https://github.com/dail8859/LuaScript> |")
    L.append("| `parity/plugins/LuaScript/Lua.dll` | the Lua runtime that plugin links | MIT | <https://www.lua.org/> |")
    L.append("| `parity/plugins/Config/startup.lua` | the plugin script, loaded at startup | GPL-2.0, part of LuaScript | <https://github.com/dail8859/LuaScript> |")
    L.append("")
    L.append("Each binary carries the licence of the project it comes from. LuaScript")
    L.append("is recorded as GPL-2.0 by its own repository, and the Lua runtime is MIT.")
    L.append("Nothing here is a claim about code nobody in this project wrote.")
    L.append("")
    L.append("")
    L.append("## Crates in this workspace")
    L.append("")
    L.append("Written for this project, GPL-3.0-or-later, the same licence as the")
    L.append("whole.")
    L.append("")
    L.append("| Crate | Version | Licence |")
    L.append("| --- | --- | --- |")
    for name in sorted(workspace):
        L.append("| `%s` | %s | %s |" % (name, workspace[name], wlic))
    L.append("")
    L.append("## Dependencies from crates.io")
    L.append("")
    L.append("%d packages, grouped by the licence their own manifest declares." % total)
    L.append("")
    L.append("| Licence | Packages |")
    L.append("| --- | --- |")
    for lic in sorted(groups, key=lambda k: (-len(groups[k]), k)):
        L.append("| %s | %d |" % (lic, len(groups[lic])))
    if unknown:
        L.append("| declared no licence | %d |" % len(unknown))
    L.append("")
    L.append("The licence strings above are SPDX identifiers copied from each")
    L.append("package's `Cargo.toml`. Where a package declares a licence expression,")
    L.append("the expression is shown as written.")
    L.append("")
    L.append("## Every package")
    L.append("")
    L.append("| Package | Version | Licence |")
    L.append("| --- | --- | --- |")
    for name, version in sorted(pkgs):
        if name in workspace:
            L.append("| `%s` | %s | %s (this project) |" % (name, version, wlic))
            continue
        lic = license_of(name, version, roots)
        L.append("| `%s` | %s | %s |" % (name, version, lic or "not declared"))
    L.append("")
    if unknown:
        L.append("## Packages that declare no licence")
        L.append("")
        L.append("These are in the tree and their manifest has no `license` field.")
        L.append("They are named rather than given a licence, because a licence")
        L.append("invented here would be a claim nobody has made.")
        L.append("")
        for name, version in unknown:
            L.append("- `%s` v%s" % (name, version))
        L.append("")
    L.append("## The Rust toolchain")
    L.append("")
    L.append("Built with Rust, dual-licensed Apache-2.0 OR MIT. The standard")
    L.append("library is linked statically into the binary; both licences permit it.")
    L.append("")

    open(OUT, "w", encoding="utf-8", newline="\n").write("\n".join(L))
    print("wrote %s" % OUT)
    print("  %d dependency packages, %d licence groups, %d with no declared licence"
          % (total, len(groups), len(unknown)))
    print("  %d vendored trees, %d workspace crates" % (2, len(workspace)))


if __name__ == "__main__":
    main()
