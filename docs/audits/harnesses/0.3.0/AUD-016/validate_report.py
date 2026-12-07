#!/usr/bin/env python3
import hashlib
import json
import os
from pathlib import Path
import subprocess

from jsonschema import Draft202012Validator
from referencing import Registry, Resource

WORKSPACE = Path(os.environ["BIP_TOOLS_WORKSPACE"])
OUT = WORKSPACE / "tmp/mnemocode-aud-016"
REPORTS = OUT / "reports"
EVIDENCE = OUT / "evidence"
COMMIT = "3d6a9c6091b1847e86a0c96489fda8a547377533"


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"Duplicate JSON key: {key}")
        result[key] = value
    return result


def load(path):
    return json.loads(Path(path).read_text(), object_pairs_hook=unique)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


try:
    json.loads('{"x": 1, "x": 2}', object_pairs_hook=unique)
except ValueError:
    pass
else:
    raise AssertionError("Duplicate-key negative control failed")

schemas = {}
for name in ["audit-report.schema.json", "audit-report-rust.schema.json", "audit-version.schema.json"]:
    schema = load(WORKSPACE / ".github/audits" / name)
    Draft202012Validator.check_schema(schema)
    schemas[name] = schema
registry = Registry().with_resources((s["$id"], Resource.from_contents(s)) for s in schemas.values())
round_record = load(REPORTS / "AUD-016.json")
version = load(REPORTS / "0.3.0.json")
for name in ["audit-report.schema.json", "audit-report-rust.schema.json"]:
    Draft202012Validator(schemas[name], registry=registry).validate(round_record)
Draft202012Validator(schemas["audit-version.schema.json"], registry=registry).validate(version)
assert version["rounds"][-1] == round_record
assert round_record["auditId"] == "AUD-016"
assert round_record["snapshot"]["commit"] == COMMIT
assert round_record["verdict"] == "FAIL"
assert round_record["auditKind"] == "release" and round_record["releasePhase"] == "candidate"
assert len(round_record["coverageLedger"]) == 40
allowed = {"passed", "failed", "blocked", "skipped", "not-run", "not-applicable"}
assert len({r["checkId"] for r in round_record["coverageLedger"]}) == 40
assert all(r["outcome"] in allowed for r in round_record["coverageLedger"])
rows = round_record["targetMatrix"]
keys = [(r["package"], r["target"], r["profile"], r["features"], r["environment"]) for r in rows]
assert len(keys) == len(set(keys))
assert all(r[k] in allowed for r in rows for k in ["clippy", "link", "run"])
assert any(r["required"] for r in rows)
assert len({f["id"] for f in round_record["findings"]}) == len(round_record["findings"])
assert len({r["id"] for r in round_record["remediation"]}) == len(round_record["remediation"])
assert all(any(r["id"] == f["id"] for r in version["register"]) for f in round_record["findings"])
for r in round_record["remediation"]:
    entry = next(e for e in version["register"] if e["id"] == r["id"])
    assert entry["status"] == r["status"]
    assert entry["verificationCommit"] == r["verificationCommit"]

original = json.loads(subprocess.check_output(["git", "-C", str(WORKSPACE / "mnemocode"), "show", f"{COMMIT}:docs/audits/json/0.3.0.json"], text=True))
assert version["rounds"][:-1] == original["rounds"]
for receipt in EVIDENCE.glob("*.command.json"):
    record = load(receipt)
    log = receipt.with_name(receipt.name.replace(".command.json", ".log"))
    assert sha(log) == record["logSha256"], receipt
for name, expected in round_record["procedureHashes"].items():
    candidates = [WORKSPACE / ".github/audits" / name, WORKSPACE / ".github/instructions" / name, WORKSPACE / "mnemocode/docs/audits" / name]
    path = next(p for p in candidates if p.exists())
    assert sha(path) == expected, name

for name in ["AUD-016.md", "0.3.0.md"]:
    markdown = (REPORTS / name).read_text()
    assert "AUD-016" in markdown
    for f in round_record["findings"]:
        assert f["id"] in markdown, (name, f["id"])
    new_section = markdown if name == "AUD-016.md" else markdown.split("## AUD-016 — ", 1)[1]
    published = json.dumps(round_record, ensure_ascii=False) + new_section
    assert str(Path.home()) not in published
    assert str(WORKSPACE) not in published
    assert "owner's decision" not in published and "(owner," not in published
    assert " owner's permission" not in published

for target in ["text", "file", "candidates", "picture", "repair", "keys", "relay"]:
    check = next(c for c in round_record["checks"] if c["label"] == f"fuzz-{target}")
    assert check["outcome"] == "passed" and "crash artifacts 0" in check["counts"]
    release_row = next(r for r in rows if r["package"] == f"fuzz/{target}" and r["profile"] == "fuzz release workflow (90 seconds)")
    assert release_row["link"] == release_row["run"] == "not-run"
assert next(r for r in round_record["remediation"] if r["id"] == "AUD-011-API002")["status"] == "open"
assert (EVIDENCE / "environment.log").is_file()
assert (REPORTS / "harnesses/0.3.0/AUD-016/README.md").is_file()
sums = OUT / "SHA256SUMS"
assert sums.is_file()
seen = set()
for line in sums.read_text().splitlines():
    expected, relative = line.split("  ", 1)
    path = (OUT / relative).resolve()
    assert path.is_relative_to(OUT) and relative not in seen
    seen.add(relative)
    if relative != "evidence/report-validation.json":
        assert sha(path) == expected, relative
for relative in ["reports/AUD-016.md", "reports/AUD-016.json", "reports/0.3.0.md", "reports/0.3.0.json", "reports/README.md", "evidence/environment.log", "reports/harnesses/0.3.0/AUD-016/README.md"]:
    assert relative in seen, relative

index = (REPORTS / "README.md").read_text()
assert "AUD-016" in index and "0.3.0.md#aud-016" in index
for expected in ["20 verified, 10 fixed, 1 open", "12 verified, 5 fixed, 3 open", "| INCOMPLETE | 1 verified |", "3 verified, 4 open", "19 open, 1 verified"]:
    assert expected in index, expected
validation = {
    "outcome": "passed",
    "auditId": "AUD-016",
    "verdict": round_record["verdict"],
    "versionSchema": "passed",
    "sharedSchema": "passed",
    "rustProfile": "passed",
    "duplicateKeyNegativeControl": "passed",
    "oldRoundsUnchanged": True,
    "coverageChecks": 40,
    "targetRows": len(rows),
    "findings": len(round_record["findings"]),
    "registerRows": len(version["register"]),
    "commandLogsHashed": len(list(EVIDENCE.glob("*.command.json"))),
    "reportHashes": {name: sha(REPORTS / name) for name in ["AUD-016.md", "AUD-016.json", "0.3.0.md", "0.3.0.json", "README.md"]},
}
(EVIDENCE / "report-validation.json").write_text(json.dumps(validation, indent=2) + "\n")
print(json.dumps(validation, indent=2))
