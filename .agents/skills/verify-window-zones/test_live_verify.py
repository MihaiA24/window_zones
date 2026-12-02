#!/usr/bin/env python3
"""Smoke the public verifier against a fresh, checkout-owned app profile."""
import json
from pathlib import Path
import subprocess


DRIVER = Path(__file__).resolve().with_name("verify")


def verify(*arguments, capture=False, check=True):
    return subprocess.run([str(DRIVER), *arguments], text=True, capture_output=capture, check=check)


def main():
    verify("launch")
    try:
        verify("doctor")
        evidence = Path(verify("logs", "--path-only", capture=True).stdout.strip())
        verify("drive", "cli", "--expect", "Dispatch state: Succeeded", "--expect",
               "last move: x=0 y=0 w=960 h=1080", "--", "dispatch", "Alt+Ctrl+Left")
    finally:
        verify("cleanup")

    stopped = verify("doctor", capture=True, check=False)
    state = json.loads(stopped.stdout)
    if stopped.returncode != 1 or state["launched"] or state["active_process"] or state["x11"]["present"]:
        raise RuntimeError(f"Verifier profile or display still active: {stopped.stdout}")
    if not (evidence / "launch.json").is_file() or not (evidence / "actions.jsonl").stat().st_size:
        raise RuntimeError(f"Missing retained evidence: {evidence}")
    print(f"PASS verifier live smoke\nEvidence: {evidence}")


if __name__ == "__main__":
    main()
