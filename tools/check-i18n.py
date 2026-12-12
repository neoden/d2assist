#!/usr/bin/env python3
"""Checks the interface catalogs (src/i18n/*.json) against the code and each other.

- every key the code names exists in en.json;
- every catalog has exactly the keys of en.json, with the same {placeholders};
- plural messages have an "other" form.
Unused keys are reported as warnings. Exits with 1 on errors.
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parent.parent
sources = [root / "src/app.js", root / "web/static/boot.js"]
catalogs = {p.stem: json.loads(p.read_text(encoding="utf-8")) for p in sorted((root / "src/i18n").glob("*.json"))}
en = catalogs["en"]
errors, warnings = [], []

def placeholders(msg):
    texts = msg.values() if isinstance(msg, dict) else [msg]
    return set().union(*(set(re.findall(r"\{(\w+)\}", t)) for t in texts))

code = "\n".join(p.read_text(encoding="utf-8") for p in sources)
literals = set(re.findall(r'"([A-Za-z0-9_.]+)"', code))
named = set(re.findall(r'tx\("([A-Za-z0-9_.]*[A-Za-z0-9_])"', code))
# Keys put together in code: tx("kind." + k), tx(`pool.${...}`).
prefixes = set(re.findall(r'tx\("([A-Za-z0-9_.]+\.)"\s*\+', code)) | set(re.findall(r'tx\(`([A-Za-z0-9_.]*)\$\{', code))

for key in sorted(named - en.keys()):
    errors.append(f"en.json: no message for {key!r}, used in the code")
for key in sorted(en):
    if key not in literals and not any(key.startswith(p) for p in prefixes if p):
        warnings.append(f"en.json: {key!r} looks unused")

for lang, cat in catalogs.items():
    for key, msg in cat.items():
        if isinstance(msg, dict) and "other" not in msg:
            errors.append(f"{lang}.json: {key!r} has no 'other' plural form")
    if lang == "en":
        continue
    for key in sorted(en.keys() - cat.keys()):
        errors.append(f"{lang}.json: missing {key!r}")
    for key in sorted(cat.keys() - en.keys()):
        errors.append(f"{lang}.json: {key!r} is not in en.json")
    for key in sorted(en.keys() & cat.keys()):
        if placeholders(cat[key]) != placeholders(en[key]):
            errors.append(f"{lang}.json: {key!r} placeholders {sorted(placeholders(cat[key]))} differ from en {sorted(placeholders(en[key]))}")

for w in warnings:
    print("warning:", w)
for e in errors:
    print("error:", e)
print(f"{len(catalogs)} catalogs, {len(en)} messages: {len(errors)} errors, {len(warnings)} warnings")
sys.exit(1 if errors else 0)
