#!/usr/bin/env python3
"""Run lint A on the product, with the generated files read for private terms only.

Cargo.lock and THIRD-PARTY.md are written by tools, not by people: the first
lists crate names made of a short word and a digit, which have the shape of
an internal ID, and
the second holds the licence texts of the dependencies word for word, with
their authors' e-mail addresses and section numbers, which no one may edit.
Lint A would refuse every one of those lines. The private terms check still
reads these files, so a private term can never hide in them; only the
patterns meant for prose that people write are skipped.

usage: lint-a.py [<root>]
"""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "lib"))

import lint_a  # noqa: E402

GENERATED = {"Cargo.lock", "THIRD-PARTY.md"}

_doc_lines = lint_a.doc_lines


def doc_lines(path, text):
    if pathlib.PurePath(path).as_posix() in GENERATED:
        return []
    return _doc_lines(path, text)


lint_a.doc_lines = doc_lines

if __name__ == "__main__":
    sys.exit(lint_a.main(sys.argv[1:]))
