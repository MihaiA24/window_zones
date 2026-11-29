#!/usr/bin/env python3
"""Fail when a script signals a process by bare PID.

A PID read from a record, /proc or `pgrep` can name a different process by the
time it is signalled. Signal recorded processes through
scripts/smoke/owned_process.py: `owned_process.signal_identity(pid, start, signum)`
in Python, `owned_process signal PID SIGNAL` in smoke shell modules. Both check the
PID/start identity through a pidfd.

Still allowed: Popen.kill()/terminate()/send_signal() on a child you started and
have not reaped, signalling yourself (`$$`, os.getpid()), and `kill -0` probes.

check-signals.json holds:
- "baseline": lines that predate this check, per file and trimmed line text.
  A command continued with a trailing backslash counts as one line, joined by
  spaces. Editing a recorded line makes it new. Delete entries once their line
  is fixed.
- "exceptions": files a human approved, each with "reason", "expires"
  (YYYY-MM-DD) and "approved_by". Comments in code never exempt a line.
"""

import datetime
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG = ROOT / "scripts" / "check-signals.json"
OWNER = "scripts/smoke/owned_process.py"
# The owner signals by identity; this file only spells the banned patterns.
UNSCANNED = {OWNER, "scripts/check-signals.py"}
SIGNALLING = re.compile(
    r"\bos\.kill\s*\((?!\s*os\.getpid\(\))"
    r"|\bfrom\s+os\s+import\b.*\bkill(?:pg)?\b"
    r"|\bos\.killpg\s*\("
    r"|\bpidfd_send_signal\s*\("
    r"|(?<![\w.$/-])(?:pkill|killall)\b"
    # Shell `kill` with any signal but 0, at a PID other than this shell's $$ (job specs like %1 are owned children).
    r"|(?<![\w.$/-])kill(?!\s+-0\b)(?:\s+(?:-s\s+\w+|-[\w\"$]+))*\s+(?:--\s+-?)?(?![\"']?\$\$)[\"']?[$\d]"
)


def scripts():
    listed = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, stdout=subprocess.PIPE, check=True).stdout
    for name in listed.decode("utf-8").split("\0"):
        path = ROOT / name
        if not name or name in UNSCANNED or not path.is_file():
            continue
        if name.endswith((".py", ".sh")):
            yield name, path
        elif "." not in Path(name).name:
            with path.open("rb") as stream:
                first = stream.readline()
            if first.startswith(b"#!") and re.search(rb"\b(python3?|bash|sh)\b", first):
                yield name, path


def violations():
    for name, path in scripts():
        pending, start = [], 0
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            text = line.strip()
            if not pending:
                if text.startswith("#"):
                    continue
                start = number
            # A continued command is scanned whole, so `kill \` cannot hide its PID.
            if text.endswith("\\"):
                pending.append(text[:-1].strip())
                continue
            text = " ".join([*pending, text])
            pending = []
            if SIGNALLING.search(text):
                yield name, start, text


def main():
    config = json.loads(CONFIG.read_text(encoding="utf-8"))
    today = datetime.date.today().isoformat()
    failed = False
    for name, exception in sorted(config["exceptions"].items()):
        if not all(exception.get(key) for key in ("reason", "expires", "approved_by")):
            failed = True
            print(f"{CONFIG.name}: exception for {name} needs reason, expires and approved_by.", file=sys.stderr)
        elif exception["expires"] < today:
            failed = True
            print(f"{CONFIG.name}: exception for {name} expired on {exception['expires']}.", file=sys.stderr)
    found = [hit for hit in violations() if hit[0] not in config["exceptions"]]
    recorded = Counter({(name, text): count for name, lines in config["baseline"].items() for text, count in lines.items()})
    remaining = recorded.copy()
    new = []
    for name, number, text in found:
        if remaining[(name, text)] > 0:
            remaining[(name, text)] -= 1
        else:
            new.append((name, number, text))
    for name, number, text in new:
        print(f"{name}:{number}: signals a process by bare PID: {text}", file=sys.stderr)
    if new:
        failed = True
        print(
            f"signals: {len(new)} new bare-PID signal(s). Use owned_process.signal_identity(pid, start, signum) "
            f"from {OWNER}, or `owned_process signal PID SIGNAL` in smoke shell modules.",
            file=sys.stderr,
        )
    stale = sum(remaining.values())
    if stale:
        print(f"signals: {stale} baseline line(s) are gone; delete them from {CONFIG.name}.")
    if failed:
        sys.exit(1)
    print(f"signals: no new bare-PID signals ({len(found)} recorded in {CONFIG.name}).")


if __name__ == "__main__":
    main()
