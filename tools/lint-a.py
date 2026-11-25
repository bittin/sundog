#!/usr/bin/env python3
"""Run lint A on the product, with data and generated files read for private terms only.

Lint A's other patterns are meant for prose that people write: comments and
docs. Some files are neither, and the words in them are not ours to change:

- The recorded answers of the weather and place services and the results
  computed from them, under tests/data/. They hold the services' own field
  names, such as the geocoder's four numbered "admin" fields, which have the
  shape of an internal ID.
- Cargo.lock, which lists crate names made of a short word and a digit.
- THIRD-PARTY.md, which holds the licence texts of the dependencies word for
  word, with their authors' e-mail addresses and section numbers, and its
  copy THIRD-PARTY-NOTICES.

Lint A would refuse those lines. The private terms check still reads these
files, so a private term can never hide in them; only the prose patterns are
skipped.

usage: lint-a.py [<root>]
"""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "lib"))

import lint_a  # noqa: E402

GENERATED = {"Cargo.lock", "THIRD-PARTY.md", "THIRD-PARTY-NOTICES"}
DATA_FOLDER = pathlib.PurePosixPath("tests/data")

_doc_lines = lint_a.doc_lines


def is_data(path):
    path = pathlib.PurePath(path)
    return path.as_posix() in GENERATED or DATA_FOLDER in path.parents


def doc_lines(path, text):
    if is_data(path):
        return []
    return _doc_lines(path, text)


lint_a.doc_lines = doc_lines

if __name__ == "__main__":
    sys.exit(lint_a.main(sys.argv[1:]))
