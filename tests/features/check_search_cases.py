"""Check the Markdown fixtures independently of the editor. Run with py -X utf8."""
import json
import re
from pathlib import Path


def units(text):
    return len(text.encode("utf-16-le")) // 2


def position(text, index):
    lines = re.split(r"\r\n?|\n", text[:index])
    return [len(lines) - 1, units(lines[-1])]


def to_byte(text, pos):
    line, col = pos
    # Keep exact terminators when computing the start of the requested line.
    starts = [0] + [m.end() for m in re.finditer(r"\r\n?|\n", text)]
    start = starts[line]
    body = re.split(r"\r\n?|\n", text[start:], maxsplit=1)[0]
    encoded = body.encode("utf-16-le")
    if not 0 <= col * 2 <= len(encoded):
        raise ValueError(pos)
    prefix = encoded[:col * 2].decode("utf-16-le")
    return len((text[:start] + prefix).encode())


def check():
    cases = matches = 0
    path = Path(__file__).with_name("search-cases.md")
    for number, row in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not row.startswith('| `"'):
            continue
        text, query, expected, ranges, positions = map(json.loads, row[3:-3].split("` | `"))
        actual = []
        for match in re.finditer(re.escape(query), text):
            span = match.span()
            offsets = [len(text[:i].encode()) for i in span]
            coords = [position(text, i) for i in span]
            if [to_byte(text, p) for p in coords] != offsets:
                raise ValueError(f"Round trip failed at row {number}")
            if text.encode()[slice(*offsets)].decode() != query:
                raise ValueError(f"Byte range failed at row {number}")
            actual.append(([units(text[:i]) for i in span], offsets, coords))
        columns = [list(x) for x in zip(*actual)] if actual else [[], [], []]
        if columns != [expected, ranges, positions]:
            raise ValueError(f"Mismatch at row {number}")
        cases += 1
        matches += len(actual)
    if cases < 14:
        raise ValueError("Missing search cases")
    print(f"{cases} cases, {matches} matches, {matches * 2} endpoints verified")


if __name__ == "__main__":
    check()
