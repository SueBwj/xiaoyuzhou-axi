#!/usr/bin/env python3
import argparse
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "rust/xyz-axi/src/skill_guidance.md"
TARGET = ROOT / "skills/xiaoyuzhou/SKILL.md"
HEADER = """---
name: xiaoyuzhou
description: Discover the xyz-axi interface for Xiaoyuzhou authentication, inbox updates, recommendations, listening history, stats, playback queue, progress updates, episode details, primary comments, and local or remote transcripts.
---

"""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    guidance = SOURCE.read_text(encoding="utf-8").replace("`xyz-axi", "`node <skill-dir>/scripts/run.mjs")
    generated = HEADER + """Run the examples with `<skill-dir>` replaced by the absolute path of this Skill's directory. Quote the script path if it contains spaces. Use Node.js 22 or later. The first command downloads and verifies the pinned GitHub release binary; subsequent commands reuse the verified local copy. No separate CLI installation is needed.

If the launcher cannot start the binary, read the `code`, `error`, and `help` fields on stdout. The launcher exits 1, even if the stdout pipe has no reader. Use TOON by default or `--format json`. Invalid or repeated `--format` uses TOON and exits 2, or exits 0 if the stdout pipe has no reader, matching the binary. Download notices stay on stderr. For `CACHE_INTEGRITY_FAILED`, remove only the pinned version's directory under `xiaoyuzhou-axi` in the launcher cache and rerun online. Use `~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` on Linux, and `%LOCALAPPDATA%` or `~/AppData/Local` on Windows. Cache overrides must be absolute paths.

Only change the queue or playback progress when explicitly requested. The user completes QR login in their own interactive terminal.

""" + guidance
    if args.check:
        if not TARGET.is_file() or TARGET.read_text(encoding="utf-8") != generated:
            print("Skill is stale; run python scripts/skill.py", file=sys.stderr)
            return 1
    else:
        TARGET.write_bytes(generated.encode("utf-8"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
