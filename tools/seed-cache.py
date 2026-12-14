#!/usr/bin/env python3
"""Write recorded answers into a cache folder as the applet's own cache files.

usage: seed-cache.py [--fresh <seconds>] <cache folder> <provider> <place> <age seconds> <answer.json>...

Each answer is a recorded body with a `.meta` file beside it that gives its
`kind`, `url`, `status` and `date`. The files are written in the form the
applet reads at start: `<provider>-<kind>.json`, with the body as text.

Recorded answers are fixed in time, and the applet refuses a cache file older
than a week and an observation that is too old to describe the present. So
every time in the bodies, and the time each answer arrived, is moved by the
same amount: the newest answer then arrived `age seconds` ago. Each answer is
written as already stale, so that the first round asks again for all of
them; the forecast on the panel at start can then only come from these
files.

With --fresh, each answer instead stays fresh for that many seconds after
it arrived, so that the applet uses it as it is and asks for nothing while
it lasts. The screenshots need that: a request on a machine with no network
would fail and put an error line into the picture.
"""

import datetime
import json
import os
import re
import sys

# A time with an offset, as the bodies write it: 2026-11-24T01:32:25+00:00,
# with optional fractions of a second and a Z for UTC.
ISO_TIME = re.compile(
    r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})")


def read_meta(path):
    meta = {}
    with open(path, encoding="utf-8") as lines:
        for line in lines:
            name, _, value = line.rstrip("\n").partition(": ")
            meta[name] = value
    return meta


def utc_text(moment):
    return moment.astimezone(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def shifted_body(body, shift):
    """The body with each time moved by `shift`, in its own offset and form."""
    def move(match):
        text = match.group(0)
        moment = datetime.datetime.fromisoformat(text.replace("Z", "+00:00"))
        moved = (moment + shift).isoformat()
        if text.endswith("Z"):
            moved = moved.replace("+00:00", "Z")
        return moved
    return ISO_TIME.sub(move, body)


def main(args):
    # Without --fresh an answer is fresh for one second only, so that it is
    # stale by the time the applet reads it.
    fresh_seconds = 1
    if args[:1] == ["--fresh"]:
        if len(args) < 2 or not args[1].isdigit() or int(args[1]) < 1:
            sys.exit("--fresh needs a whole number of seconds above 0")
        fresh_seconds = int(args[1])
        args = args[2:]
    if len(args) < 5:
        sys.exit(__doc__.strip().split("\n\n")[1])
    folder, provider, place, age = args[0], args[1], args[2], int(args[3])
    answers = []
    for body_path in args[4:]:
        meta = read_meta(body_path[:-len(".json")] + ".meta")
        arrived = datetime.datetime.strptime(
            meta["date"], "%a, %d %b %Y %H:%M:%S GMT").replace(tzinfo=datetime.timezone.utc)
        with open(body_path, encoding="utf-8") as body:
            answers.append((meta, arrived, body.read()))

    now = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)
    newest = max(arrived for _, arrived, _ in answers)
    shift = now - datetime.timedelta(seconds=age) - newest
    os.makedirs(folder, mode=0o700, exist_ok=True)
    for meta, arrived, body in answers:
        fetched = arrived + shift
        record = {
            "format": "sundog-cache",
            "version": 1,
            "provider": provider,
            "kind": meta["kind"],
            "place": place,
            "url": meta["url"],
            "status": int(meta["status"]),
            "fetched_at": utc_text(fetched),
            "fresh_until": utc_text(fetched + datetime.timedelta(seconds=fresh_seconds)),
            "body": shifted_body(body, shift),
        }
        path = os.path.join(folder, f"{provider}-{meta['kind']}.json")
        with open(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w",
                  encoding="utf-8") as out:
            json.dump(record, out, indent=2, ensure_ascii=False)
            out.write("\n")


if __name__ == "__main__":
    main(sys.argv[1:])
