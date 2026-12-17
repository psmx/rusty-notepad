#!/usr/bin/env python3
"""Deterministic synthetic test & benchmark fixture generator for Rusty Notepad.

Generates isolated synthetic files outside the repo (default: %TEMP%\\neon-notepad-fixtures)
so Astra 1, Astra 2, Astra 3, and Neon share identical, reproducible test data without ever
touching user files or Windows Notepad sessions.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import stat
import sys
import tempfile
from pathlib import Path


ARABIC_PARAGRAPH = (
    "بِسْمِ اللَّهِ — يَخْتَبِرُ هَذَا النَّصُّ تَشْكِيلَ الْعَرَبِيَّةِ وَاتِّصَالَ الْحُرُوفِ "
    "وَمُزَاوَجَةَ (Windows 11 / UTF-8 / DirectWrite 2026) مَعَ الأَرْقَامِ ١٢٣٤٥٦٧٨٩٠ و 0123456789 "
    "وَعَلَامَاتِ التَّرْقِيمِ: «اقتباس»،؛؟! وَالرُّمُوزِ الْمُرَكَّبَةِ 👨‍👩‍👧‍👦 👩‍💻 🇯🇴 🇸🇦.\r\n"
)

MIXED_RTL_LTR = (
    "Arabic start: مَرْحَبًا بِكُمْ فِي مُحَرِّرِ النُّصُوصِ — Path C:\\Users\\test\\ملف عربي\\notes.txt\r\n"
    "English start with عَرَبِيّ مُخْتَلَط (v1.2.3) and עברית + 日本語 + 한국어 + हिन्दी + emoji 👍🏽!\r\n"
    "Search target needle: NEON_NEEDLE_2026 | البحث_عن_كلمة_مفتاحية\r\n"
)

CODE_SNIPPET = (
    "use std::collections::HashMap;\n"
    "// Sample Rust & JSON snippet for syntax & search benchmarks\n"
    "pub fn compute_checksum(input: &[u8]) -> u64 {\n"
    "    let mut acc: u64 = 0xcbf29ce484222325;\n"
    "    for &b in input {\n"
    "        acc = (acc ^ (b as u64)).wrapping_mul(0x100000001b3);\n"
    "    }\n"
    "    acc\n"
    "}\n"
)

MARKDOWN_SAMPLE = (
    "# مستند تجريبي — Markdown Sample\r\n\r\n"
    "فقرة عربية مع **نص عريض** و*مائل* و`inline_code` و[رابط تجريبي](https://example.invalid).\r\n\r\n"
    "## قائمة مهام\r\n"
    "- بند أول بالعربية\r\n"
    "- Second item in English\r\n"
    "- عنصر ثالث مع رمز تعبيري 👨‍👩‍👧‍👦\r\n\r\n"
    "```json\r\n"
    "{\"name\": \"neon-notepad\", \"version\": 1, \"rtl\": true}\r\n"
    "```\r\n"
)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def write_repeated(path: Path, unit: bytes, target_bytes: int, trailer: bytes = b"") -> None:
    remaining = max(0, target_bytes - len(trailer))
    block_repeats = max(1, (1024 * 1024) // max(1, len(unit)))
    block = unit * block_repeats
    with path.open("wb") as f:
        while remaining >= len(block):
            f.write(block)
            remaining -= len(block)
        if remaining > 0:
            full = remaining // len(unit)
            if full > 0:
                f.write(unit * full)
            rem = remaining - full * len(unit)
            if rem > 0:
                # Pad safely with ASCII 'x' so UTF-8 boundaries remain valid
                f.write(b"x" * rem)
        if trailer:
            f.write(trailer)


def generate(out_dir: Path, include_100mb: bool, include_1gb: bool) -> dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    manifest: dict[str, dict] = {}

    def record(rel_name: str, desc: str) -> None:
        p = out_dir / rel_name
        manifest[rel_name] = {
            "description": desc,
            "bytes": p.stat().st_size,
            "sha256": sha256_file(p) if p.stat().st_size <= 150 * 1024 * 1024 else "skipped_gt_150mb",
        }

    # 1. Empty file
    (out_dir / "empty.txt").write_bytes(b"")
    record("empty.txt", "0-byte empty file")

    # 2. Encoding & line-ending roundtrip matrix
    base_text = ARABIC_PARAGRAPH + MIXED_RTL_LTR
    (out_dir / "utf8_nobom_crlf.txt").write_bytes(base_text.encode("utf-8"))
    record("utf8_nobom_crlf.txt", "UTF-8 without BOM, CRLF")

    (out_dir / "utf8_bom_lf.txt").write_bytes(b"\xef\xbb\xbf" + base_text.replace("\r\n", "\n").encode("utf-8"))
    record("utf8_bom_lf.txt", "UTF-8 with BOM, LF")

    (out_dir / "utf16_le_bom.txt").write_bytes(b"\xff\xfe" + base_text.encode("utf-16-le"))
    record("utf16_le_bom.txt", "UTF-16 LE with BOM")

    (out_dir / "utf16_be_bom.txt").write_bytes(b"\xfe\xff" + base_text.encode("utf-16-be"))
    record("utf16_be_bom.txt", "UTF-16 BE with BOM")

    win1256_text = "مرحبا بكم في اختبار ترميز ويندوز 1256 العربي - Windows-1256 Test\r\nالسطر الثاني بدون محارف مفقودة.\r\n"
    (out_dir / "win1256_arabic.txt").write_bytes(win1256_text.encode("cp1256"))
    record("win1256_arabic.txt", "Windows-1256 Arabic code page without BOM")

    mixed_eol = b"line1_crlf\r\nline2_lf\nline3_cr\rline4_no_final_eol"
    (out_dir / "mixed_eol_notrailing.txt").write_bytes(mixed_eol)
    record("mixed_eol_notrailing.txt", "Mixed CRLF/LF/CR without trailing newline")

    # 3. Special behaviors: .LOG, Markdown, Arabic path with spaces, Read-only
    (out_dir / "journal_log.txt").write_bytes(b".LOG\r\nInitial synthetic log entry.\r\n")
    record("journal_log.txt", ".LOG auto-timestamp test file")

    (out_dir / "sample_doc.md").write_bytes(MARKDOWN_SAMPLE.encode("utf-8"))
    record("sample_doc.md", "Mixed Arabic/English Markdown sample")

    arabic_dir = out_dir / "مجلد تجريبي عربي"
    arabic_dir.mkdir(exist_ok=True)
    arabic_file = arabic_dir / "ملف اختبار بمسافات.txt"
    arabic_file.write_bytes(base_text.encode("utf-8"))
    record("مجلد تجريبي عربي/ملف اختبار بمسافات.txt", "Arabic path with spaces")

    ro_path = out_dir / "readonly_sample.txt"
    if ro_path.exists():
        os.chmod(ro_path, stat.S_IWRITE | stat.S_IREAD)
    ro_path.write_bytes(b"Read-only synthetic file for A1-03 testing.\r\n")
    os.chmod(ro_path, stat.S_IREAD)
    record("readonly_sample.txt", "Read-only file attribute test")

    # 4. Benchmark size tiers (10 KB, 1 MB, 10 MB, 100 MB, optional 1 GB)
    mixed_unit = (ARABIC_PARAGRAPH + MIXED_RTL_LTR).encode("utf-8")
    code_unit = CODE_SNIPPET.encode("utf-8")
    needle_trailer = b"\r\nFINAL_UNIQUE_NEEDLE_END_2026\r\n"

    write_repeated(out_dir / "bench_10kb_mixed.txt", mixed_unit, 10 * 1024, needle_trailer)
    record("bench_10kb_mixed.txt", "10 KB mixed Arabic/English/emoji")

    write_repeated(out_dir / "bench_1mb_mixed.txt", mixed_unit, 1 * 1024 * 1024, needle_trailer)
    record("bench_1mb_mixed.txt", "1 MB mixed Arabic/English/emoji")

    write_repeated(out_dir / "bench_10mb_mixed.txt", mixed_unit, 10 * 1024 * 1024, needle_trailer)
    record("bench_10mb_mixed.txt", "10 MB mixed Arabic/English/emoji (keystroke latency tier)")

    write_repeated(out_dir / "bench_10mb_code.rs", code_unit, 10 * 1024 * 1024, b"\n// END_CODE_NEEDLE\n")
    record("bench_10mb_code.rs", "10 MB Rust code file")

    # Single ultra-long line (10 MB, zero newlines)
    long_line_unit = "مرحبا12345_hello_world_".encode("utf-8")
    write_repeated(out_dir / "bench_10mb_single_line.txt", long_line_unit, 10 * 1024 * 1024, b"_END_LONG_LINE")
    record("bench_10mb_single_line.txt", "10 MB single-line file with mixed Arabic/ASCII and zero line breaks")

    if include_100mb:
        write_repeated(out_dir / "bench_100mb_mixed.txt", mixed_unit, 100 * 1024 * 1024, needle_trailer)
        record("bench_100mb_mixed.txt", "100 MB mixed Arabic/English/emoji (primary open/search/memory benchmark)")

    if include_1gb:
        write_repeated(out_dir / "stress_1gb_mixed.txt", mixed_unit, 1024 * 1024 * 1024, needle_trailer)
        record("stress_1gb_mixed.txt", "1 GB mixed stress test file")

    manifest_path = out_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    return manifest


def main() -> int:
    default_out = Path(tempfile.gettempdir()) / "neon-notepad-fixtures"
    parser = argparse.ArgumentParser(description="Generate synthetic fixtures for Rusty Notepad.")
    parser.add_argument("--out", type=Path, default=default_out, help="Target output directory (must be outside repo).")
    parser.add_argument("--skip-100mb", action="store_true", help="Skip 100 MB fixture generation.")
    parser.add_argument("--include-1gb", action="store_true", help="Also generate 1 GB stress fixture.")
    args = parser.parse_args()

    manifest = generate(args.out, include_100mb=not args.skip_100mb, include_1gb=args.include_1gb)
    print(f"Generated {len(manifest)} fixtures in: {args.out}")
    for name, info in manifest.items():
        print(f"  - {name}: {info['bytes']} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
