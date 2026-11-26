#!/usr/bin/env python3
"""Fail on Clippy warnings that clippy-baseline.json does not record.

    clippy-baseline.py check                 lint this platform; fail on unrecorded warnings
    clippy-baseline.py update [OS ...]       drop fixed warnings from the baseline
    clippy-baseline.py update --accept-new   also record every current warning

OS is linux, windows or macos (default: all three). Other platforms are linted
with `cargo clippy --target`, so their rustup targets must be installed.

A warning is keyed by file, lint and the trimmed source line it points at, so
edits that only shift line numbers do not count as new. Editing a line that
carries a recorded warning makes it new: fix it rather than re-recording it.
"""

import json
import os
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "clippy-baseline.json"
TARGETS = {
    "linux": "x86_64-unknown-linux-gnu",
    "windows": "x86_64-pc-windows-gnu",
    "macos": "x86_64-apple-darwin",
}
HOST = {"linux": "linux", "win32": "windows", "cygwin": "windows", "msys": "windows", "darwin": "macos"}.get(
    sys.platform
)


def lint(os_name):
    """Return (Counter of warning keys, {key: [rendered]}) for one platform."""
    command = ["cargo", "clippy", "--locked", "--all-targets", "--all-features", "--message-format=json"]
    if os_name != HOST:
        command += ["--target", TARGETS[os_name]]
    # Warnings must reach the JSON stream; a caller's deny would turn them into a failed build.
    env = dict(os.environ, CARGO_BUILD_WARNINGS="warn")
    result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, encoding="utf-8")
    seen = set()
    counts = Counter()
    rendered = {}
    for line in result.stdout.splitlines():
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        if message.get("reason") != "compiler-message":
            continue
        diagnostic = message["message"]
        if diagnostic["level"] == "error":
            sys.stderr.write(diagnostic["rendered"])
            continue
        if diagnostic["level"] != "warning" or not diagnostic["code"]:
            continue
        span = next((span for span in diagnostic["spans"] if span["is_primary"]), None)
        path = span["file_name"].replace("\\", "/") if span else ""
        source = span["text"][0]["text"].strip() if span and span["text"] else ""
        code = diagnostic["code"]["code"]
        # The library and its unit-test build report the same warning twice.
        location = (path, span and span["line_start"], span and span["column_start"], code, diagnostic["message"])
        if location in seen:
            continue
        seen.add(location)
        key = (path, code, source)
        counts[key] += 1
        rendered.setdefault(key, []).append(diagnostic["rendered"])
    if result.returncode != 0:
        sys.exit(f"cargo clippy failed for {os_name} (exit {result.returncode})")
    return counts, rendered


def load():
    if not BASELINE.exists():
        return {}
    return json.loads(BASELINE.read_text(encoding="utf-8"))


def flatten(tree):
    return Counter(
        {(path, code, text): count for path, codes in tree.items() for code, texts in codes.items() for text, count in texts.items()}
    )


def nest(counts):
    tree = {}
    for (path, code, text), count in counts.items():
        tree.setdefault(path, {}).setdefault(code, {})[text] = count
    return tree


def check():
    if HOST is None:
        sys.exit(f"clippy-baseline.py: unsupported platform {sys.platform}")
    found, rendered = lint(HOST)
    recorded = flatten(load().get(HOST, {}))
    new = found - recorded
    for key in sorted(new):
        for text in rendered[key]:
            sys.stderr.write(text)
    gone = sum((recorded - found).values())
    if new:
        sys.exit(
            f"clippy: {sum(new.values())} new warning(s) on {HOST} that clippy-baseline.json does not record. "
            "Fix them; the baseline only records warnings that predate it."
        )
    print(f"clippy: no new warnings on {HOST} ({sum(found.values())} recorded in clippy-baseline.json).")
    if gone:
        print(f"clippy: {gone} recorded warning(s) are fixed; run `scripts/clippy-baseline.py update {HOST}` to drop them.")


def update(oses, accept_new):
    baseline = load()
    for os_name in oses:
        found, _ = lint(os_name)
        kept = found if accept_new else found & flatten(baseline.get(os_name, {}))
        baseline[os_name] = nest(kept)
        print(f"{os_name}: {sum(kept.values())} warning(s) recorded")
    BASELINE.write_text(json.dumps(baseline, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def main(argv):
    if argv[:1] == ["check"] and len(argv) == 1:
        check()
    elif argv[:1] == ["update"]:
        accept_new = "--accept-new" in argv
        oses = [arg for arg in argv[1:] if arg != "--accept-new"] or list(TARGETS)
        unknown = [os_name for os_name in oses if os_name not in TARGETS]
        if unknown:
            sys.exit(f"unknown OS {unknown}; expected one of {list(TARGETS)}")
        update(oses, accept_new)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
