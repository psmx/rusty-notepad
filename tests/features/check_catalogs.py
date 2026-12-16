"""Validate the checked-in Phase 0 inventory. Does not install language packs."""
from pathlib import Path
import csv
import json
import re

ROOT = Path(__file__).resolve().parents[2]
LOCALES = ROOT / 'locales'


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key {key}")
        result[key] = value
    return result


def read(name):
    return json.loads((LOCALES / (name+'.json')).read_text(encoding='utf-8'), object_pairs_hook=unique)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fields(text):
    require(isinstance(text, str) and text.strip(), f"blank or invalid {text!r}")
    stripped = re.sub(r'\{[a-z_]+\}', '', text)
    require('{' not in stripped and '}' not in stripped, f"malformed argument {text}")
    return set(re.findall(r'\{([a-z_]+)\}', text))


def check_keys(reference, data, tag):
    extra = data.keys() - reference.keys()
    require(not extra, f"{tag} unknown {extra}")
    for key, value in data.items():
        require(re.fullmatch(r'[a-z][a-z0-9_]*(?:\.[a-z][a-z0-9_]*)+', key), key)
        source = reference[key]
        if isinstance(source, dict):
            plural = tag.startswith('ar-')
            forms = {'one','other','zero','two','few','many'} if plural else {'one','other'}
            require(isinstance(value, dict) and value.keys() == forms, f"{tag} {key} forms")
            for form, text in value.items():
                expected = fields(source['other'])
                if plural and form in {'zero','one','two'}:
                    expected.discard('count')
                require(fields(text) == expected, f"{tag} {key}/{form} arguments")
        else:
            require(fields(value) == fields(source), f"{tag} {key} arguments")


def main():
    rows = read("manifest")["locales"]
    reference = read("en-US")
    commands = read("commands")
    contract = (ROOT / "contracts/src/commands.rs").read_text(encoding="utf-8")
    variants = contract.split("pub enum CommandId {", 1)[1].split("\n}", 1)[0]
    command_ids = set(re.findall(r"^    ([A-Z]\w*)\b", variants, re.M))
    errors = (ROOT / "contracts/src/async_diag.rs").read_text(encoding="utf-8")
    error_keys = set(re.findall(r'"(error\.[a-z_.]+)"', errors))
    require(error_keys and error_keys <= reference.keys(), error_keys - reference.keys())
    require(command_ids == commands.keys(), f"check command IDs {command_ids ^ commands.keys()}")
    require(set(commands.values()) <= reference.keys(), "untranslated command")
    tags = {row['tag'].lower() for row in rows}
    require(len(tags) == len(rows) == 86, "language inventory changed")
    partial = read("partial")
    require(set(partial) == {r["tag"] for r in rows} - {"ar-SA","en-US","en-GB"}, "partial locales")
    for row in rows:
        tag = row['tag']
        require(row['native_name'] and row['direction'] in ('rtl','ltr'), tag)
        require(type(row['human_reviewed']) is bool, tag)
        data = read(tag) if (LOCALES / (tag+'.json')).exists() else partial.get(tag,{})
        check_keys(reference, data, tag)
        if tag in ('en-US','ar-SA'):
            require(data.keys() == reference.keys(), f"{tag} missing {reference.keys()-data.keys()}")
        expected = (len(reference), len(data), round(100*len(data)/len(reference)))
        require(tuple(row[k] for k in ('keys_total','keys_translated','coverage_percent')) == expected, tag)
    print(f"{len(rows)} locales, {len(commands)} commands, {len(reference)} keys in each starter catalog")
    matrix = (ROOT/'docs/parity.md').read_text(encoding='utf-8')
    ids = re.findall(r'^\| ([A-Z]+-[\w-]+) \|', matrix, re.M)
    require(len(set(ids)) == len(ids), "duplicate parity ID")
    require({s[3:] for s in ids if s.startswith('UI-')} == tags, "parity locale mismatch")
    shortcuts = set()
    for line in matrix.splitlines():
        if re.match(r'^\| [A-Z]+-', line):
            cells = line.strip('| ').split(' | ')
            require(len(cells) == (13 if cells[0].startswith('UI-') else 10), line)
            if cells[0].startswith('KEY-'):
                shortcuts.add(cells[2])
    with (ROOT/'design/observations.csv').open(encoding='utf-8-sig') as stream:
        for observation in csv.DictReader(stream):
            if observation['result'] == 'blocked':
                require('O · ' + observation['command'] + ' | محجوب' in matrix, observation)
    with (ROOT/'design/shortcuts.csv').open(encoding='utf-8-sig') as stream:
        for entry in csv.DictReader(stream):
            key = entry['keys'].replace('Plus','+').replace('Minus','-')
            if key == 'Del':
                key = 'Delete'
            require(key in shortcuts, key)
    print(f"{len(ids)} unique parity IDs, all inventoried shortcuts present")


if __name__ == "__main__":
    main()
