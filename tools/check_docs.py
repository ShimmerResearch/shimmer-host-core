"""Check the repository's Markdown: links, heading anchors, and how the docs pages read.

usage: python tools/check_docs.py [--strict] [file.md ...]

With no files, checks every Markdown file git knows of (tracked or new), except the records in
bindings/test-runs/.

Errors (exit status 1):
  - a relative link to a file that does not exist
  - a link to a heading anchor that the target page does not have

Warnings, for README.md and the pages in docs/ other than the design records (exit status 1
with --strict):
  - a sentence over 40 words
  - a heading that names a change rather than a subject ("What C ABI 40 adds")
  - change-log phrasing in the prose ("until now")

AGENTS.md ("Keep the docs in step") gives the rules the warnings stand for.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LONG_SENTENCE = 40
# Design records keep the words a decision was made in, so their prose is not checked (links are).
RECORDS = {"docs/SD_NAMES_AND_DOCK.md"}
CHANGE_LOG_HEADING = re.compile(r"^(what\b.*\badds?|.*\bc abi \d+ adds)\b", re.I)
CHANGE_LOG_PHRASE = re.compile(r"\buntil now\b", re.I)


def markdown_files(args):
    if args:
        return [Path(a).resolve() for a in args]
    out = subprocess.run(
        ["git", "-C", str(ROOT), "ls-files", "--cached", "--others", "--exclude-standard", "*.md"],
        capture_output=True, text=True, check=True).stdout.split("\n")
    return sorted({(ROOT / p).resolve() for p in out
                   if p and not p.startswith("bindings/test-runs/")})


def strip_code(text):
    """Blank fenced code blocks (keeping their lines, so line numbers hold)."""
    lines, in_code = [], False
    for line in text.split("\n"):
        if line.lstrip().startswith("```"):
            in_code = not in_code
            lines.append("")
            continue
        lines.append("" if in_code else line)
    return lines


def slug(heading):
    s = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)  # a link in a heading keeps its text
    s = s.strip().lower()
    s = re.sub(r"[^\w\- ]", "", s)
    return s.replace(" ", "-")


_anchor_cache = {}


def anchors(path):
    if path not in _anchor_cache:
        found, seen = set(), {}
        for line in strip_code(path.read_text(encoding="utf-8")):
            m = re.match(r"#{1,6} (.*)", line)
            if m:
                s = slug(m.group(1))
                n = seen.get(s, 0)
                found.add(s if n == 0 else f"{s}-{n}")
                seen[s] = n + 1
            for a in re.findall(r"<a (?:name|id)=\"([^\"]+)\"", line):
                found.add(a)
        _anchor_cache[path] = found
    return _anchor_cache[path]


def check_links(path, lines, errors):
    for no, line in enumerate(lines, 1):
        line = re.sub(r"`[^`]*`", "", line)
        for target in re.findall(r"\]\(([^)\s]+)\)", line):
            if re.match(r"[a-z][a-z0-9+.-]*:", target):
                continue
            file_part, _, anchor = target.partition("#")
            dest = (path.parent / file_part).resolve() if file_part else path
            if not dest.exists():
                errors.append(f"{rel(path)}:{no}: no such file: {target}")
            elif anchor and dest.suffix == ".md" and anchor not in anchors(dest):
                errors.append(f"{rel(path)}:{no}: {rel(dest)} has no heading #{anchor}")


def sentences(paragraph):
    # a code span counts as one word, and keeps its dots from ending a sentence
    text = re.sub(r"`([^`]*)`", lambda m: "`" + m.group(1).replace(" ", "_") + "`", paragraph)
    # a sentence ends at . ! or ? before a capital, a digit, a bracket, emphasis, code or a link
    out = []
    for s in re.split(r"(?<=[.!?])\s+(?=[A-Z0-9(*`\[])", text):
        out.append(re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", s))  # a link counts as its text
    return out


def check_prose(path, lines, warnings):
    para, start = [], 0

    def flush():
        if not para:
            return
        for s in sentences(" ".join(para)):
            words = len(s.split())
            if words > LONG_SENTENCE:
                warnings.append(f"{rel(path)}:{start}: a {words}-word sentence: "
                                f"\"{' '.join(s.split()[:8])} ...\"")
        para.clear()

    for no, line in enumerate(lines, 1):
        stripped = line.strip()
        m = re.match(r"#{1,6} (.*)", stripped)
        if m and CHANGE_LOG_HEADING.match(m.group(1)):
            warnings.append(f"{rel(path)}:{no}: a heading names a change, not a subject: "
                            f"\"{m.group(1)}\"")
        if CHANGE_LOG_PHRASE.search(line):
            warnings.append(f"{rel(path)}:{no}: change-log phrasing (\"until now\"): "
                            "say what the library does")
        # a paragraph is a run of prose lines; headings, tables, quotes and blanks end one,
        # and a list item starts a new one
        if not stripped or m or stripped.startswith(("|", ">", "<")):
            flush()
            continue
        if re.match(r"([-*+]|\d+\.) ", stripped):
            flush()
            stripped = re.sub(r"^([-*+]|\d+\.) ", "", stripped)
        if not para:
            start = no
        para.append(stripped)
    flush()


def rel(path):
    try:
        return path.relative_to(ROOT).as_posix()
    except ValueError:
        return str(path)


def main(argv):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    strict = "--strict" in argv
    files = markdown_files([a for a in argv if a != "--strict"])
    errors, warnings = [], []
    for path in files:
        lines = strip_code(path.read_text(encoding="utf-8"))
        check_links(path, lines, errors)
        r = rel(path)
        if r == "README.md" or (r.startswith("docs/") and r.count("/") == 1 and r not in RECORDS):
            check_prose(path, lines, warnings)
    for e in errors:
        print("error:", e)
    for w in warnings:
        print("warning:", w)
    print(f"{len(files)} files: {len(errors)} errors, {len(warnings)} warnings")
    return 1 if errors or (strict and warnings) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
