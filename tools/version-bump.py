#!/usr/bin/env python3
"""Set the applet's version in every file that holds it.

The version is written in three places, which must agree: the package
version in Cargo.toml, the applet's own entry in Cargo.lock, and the file
VERSION, which release tooling reads without running cargo. A build with
--locked refuses a lock whose entry differs from Cargo.toml, so the three
change together or not at all. The User-Agent of every request is built from
the package version, so it follows without a change of its own.

usage: version-bump.py <version> [--root DIR]

The version is three numbers, such as 0.1.0, and may end in a pre-release
label after a hyphen, such as 0.2.0-dev. --root names the tree to change; the
default is the tree this tool is in, and the tests use a copy.

Exit 0 when the three files hold the version, also when they already did;
1 with the reason when the version has another form or a file lacks the line
to change, and then no file is changed.
"""

import argparse
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

VERSION_FORM = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.]+)?")
SECTION = re.compile(r"^\[.*\]\s*$")
VERSION_LINE = re.compile(r'^version = "[^"]*"$')
NAME_LINE = re.compile(r'^name = "([^"]*)"$')


class BumpError(Exception):
    """A file does not have the form the tool can change safely."""


def package_section(lines):
    """Return the indexes of the lines of the [package] table of Cargo.toml."""
    try:
        start = lines.index("[package]")
    except ValueError:
        raise BumpError("Cargo.toml has no [package] table") from None
    end = start + 1
    while end < len(lines) and not SECTION.match(lines[end]):
        end += 1
    return range(start + 1, end)


def bump_manifest(text, version):
    """Return (package name, new text) of Cargo.toml."""
    lines = text.split("\n")
    section = package_section(lines)
    names = [NAME_LINE.match(lines[i]) for i in section]
    names = [match.group(1) for match in names if match]
    versions = [i for i in section if VERSION_LINE.match(lines[i])]
    if len(names) != 1 or len(versions) != 1:
        raise BumpError("the [package] table of Cargo.toml does not have exactly "
                        "one name line and one version line")
    lines[versions[0]] = f'version = "{version}"'
    return names[0], "\n".join(lines)


def bump_lock(text, name, version):
    """Return the new text of Cargo.lock, with the entry of the package itself changed.

    The package's own entry is the one with its name and no source line; a
    dependency of the same name would come from a registry or a git source.
    """
    blocks = text.split("\n[[package]]\n")
    found = []
    for index, block in enumerate(blocks):
        lines = block.split("\n")
        if f'name = "{name}"' in lines and not any(line.startswith("source = ")
                                                     for line in lines):
            found.append(index)
    if len(found) != 1:
        raise BumpError(f"Cargo.lock has {len(found)} entries of {name} without a "
                        "source, not one")
    lines = blocks[found[0]].split("\n")
    versions = [i for i, line in enumerate(lines) if VERSION_LINE.match(line)]
    if len(versions) != 1:
        raise BumpError(f"the entry of {name} in Cargo.lock has no single version line")
    lines[versions[0]] = f'version = "{version}"'
    blocks[found[0]] = "\n".join(lines)
    return "\n[[package]]\n".join(blocks)


def main(argv):
    parser = argparse.ArgumentParser(prog="version-bump.py")
    parser.add_argument("version")
    parser.add_argument("--root", default=str(ROOT))
    args = parser.parse_args(argv)
    if not VERSION_FORM.fullmatch(args.version):
        print(f"version-bump: {args.version!r} is not a version such as 0.1.0 "
              "(make version-bump VERSION=X.Y.Z)", file=sys.stderr)
        return 1
    root = pathlib.Path(args.root)
    try:
        manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
        lock = (root / "Cargo.lock").read_text(encoding="utf-8")
        name, new_manifest = bump_manifest(manifest, args.version)
        new_lock = bump_lock(lock, name, args.version)
    except (OSError, BumpError) as error:
        print(f"version-bump: {getattr(error, 'strerror', None) or error}", file=sys.stderr)
        return 1
    # Every new text is made before the first write, so a file that cannot be
    # changed leaves the others as they were.
    (root / "Cargo.toml").write_text(new_manifest, encoding="utf-8")
    (root / "Cargo.lock").write_text(new_lock, encoding="utf-8")
    (root / "VERSION").write_text(args.version + "\n", encoding="utf-8")
    print(f"version-bump: Cargo.toml, Cargo.lock and VERSION hold {args.version}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
