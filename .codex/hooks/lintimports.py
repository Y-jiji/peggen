#!/usr/bin/env python3
"""Supply standalone @file.md imports to Codex at session start."""

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Final

LIMIT: Final = 32768


def instructions(root: Path, cwd: Path) -> dict:
    """Collect global and project imports in discovery order, once per file."""
    home = Path(os.environ.get("CODEX_HOME") or Path.home() / ".codex").resolve()
    folders = [home, root]
    for part in cwd.relative_to(root).parts:
        folders.append(folders[-1] / part)
    seen: set[Path] = set()
    warnings: list[str] = []
    remaining = LIMIT

    def expand(path: Path, base: Path, depth: int = 0) -> str:
        """Expand imports in place, omitting the instruction text Codex already loaded."""
        nonlocal remaining
        try:
            file = path.resolve()
            if not file.is_relative_to(base) or file.suffix != ".md" or not file.is_file():
                raise ValueError("expected a Markdown file inside the instruction root")
            if file in seen:
                return ""
            if depth > 32 or len(seen) >= 256:
                raise ValueError("import depth or file count exceeded")
            seen.add(file)
            with file.open("rb") as source:
                data = source.read(remaining + 1)
            if len(data) > remaining:
                raise ValueError("32 KiB instruction budget exceeded")
            remaining -= len(data)
            lines = data.decode().splitlines(keepends=True)
        except (OSError, RuntimeError, ValueError) as error:
            warnings.append(f"{path}: {error}")
            return ""
        output = []
        fence = ""
        for line in lines:
            marker = re.match(r" {0,3}(`{3,}|~{3,})", line)
            if marker and not fence:
                fence = marker[1]
            elif fence and re.fullmatch(re.escape(fence) + re.escape(fence[0]) + "*", line.strip()):
                fence = ""
            match = re.fullmatch(r" {0,3}@([^/\s].*\.md)[ \t]*", line.rstrip("\r\n"))
            if match and not fence:
                output.append(expand(file.parent / match[1], base, depth + 1))
            elif depth:
                output.append(line)
        text = "".join(output)
        if depth and text:
            return f"\n<!-- {file.relative_to(base)} -->\n{text}\n"
        return text

    parts = []
    for index, folder in enumerate(folders):
        for name in ("AGENTS.override.md", "AGENTS.md"):
            path = folder / name
            if path.is_file() and path.stat().st_size:
                parts.append(expand(path, root if index else home))
                break
    result = {}
    if context := "".join(parts).strip():
        result["hookSpecificOutput"] = {"hookEventName": "SessionStart", "additionalContext": context}
    if warnings:
        result["systemMessage"] = "Lint imports skipped. " + " | ".join(warnings[:5])
    return result


def main() -> None:
    """Use the repository containing the session's working directory."""
    cwd = Path(json.load(sys.stdin).get("cwd") or os.getcwd()).resolve()
    git = subprocess.run(["git", "rev-parse", "--show-toplevel"], cwd=cwd, text=True, capture_output=True)
    root = cwd if git.returncode else Path(git.stdout.strip()).resolve()
    json.dump(instructions(root, cwd), sys.stdout)


if __name__ == "__main__":
    main()
