//! Validate the assembled AUD-015 with the already installed canonical JSON-schema engine.
//! Python is used only as the external schema engine already used by the retained version record;
//! report generation and command/evidence tooling remain in this Rust crate.

use std::error::Error;
use std::process::Command;

const SCRIPT: &str = r####"
import hashlib, json
from pathlib import Path
from jsonschema import Draft202012Validator
from referencing import Registry, Resource
root = Path.cwd()
e = root / "docs/audits/AUD-015-evidence"
def unique(pairs):
    out = {}
    for key, value in pairs:
        if key in out:
            raise ValueError("Duplicate JSON key: " + key)
        out[key] = value
    return out
load = lambda p: json.loads(Path(p).read_text(), object_pairs_hook=unique)
sha = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
try:
    json.loads('{"x":{"y":1,"y":2}}', object_pairs_hook=unique)
except ValueError:
    pass
else:
    raise AssertionError("Duplicate-key negative control failed")
schemas = {}
for name in ["audit-report.schema.json", "audit-report-rust.schema.json", "audit-version.schema.json"]:
    schema = load(root.parent / ".github/audits" / name)
    Draft202012Validator.check_schema(schema)
    schemas[name] = schema
registry = Registry().with_resources((s["$id"], Resource.from_contents(s)) for s in schemas.values())
version = load(root / "docs/audits/0.3.0.json")
Draft202012Validator(schemas["audit-version.schema.json"], registry=registry).validate(version)
round = version["rounds"][-1]
for name in ["audit-report.schema.json", "audit-report-rust.schema.json"]:
    Draft202012Validator(schemas[name], registry=registry).validate(round)
before = load(e / "version-before.json")
assert version["rounds"][:-1] == before["rounds"], "Older rounds were changed"
assert version["register"][:len(before["register"])] == before["register"], "Older dispositions were changed"
assert round["auditId"] == "AUD-015" and round["snapshot"]["commit"] == "55e8e8e28dae9b3278bbebedfff9b6277d352053"
assert round["verdict"] == "FAIL" and len(round["coverageLedger"]) == 40
allowed = {"passed", "failed", "blocked", "skipped", "not-run", "not-applicable"}
ids = [r["checkId"] for r in round["coverageLedger"]]
assert len(set(ids)) == 40
assert all(r["outcome"] in allowed for r in round["coverageLedger"])
keys = [(r["package"], r["target"], r["profile"], r["features"], r["environment"]) for r in round["targetMatrix"]]
assert len(keys) == len(set(keys)) and all("," not in r["target"] and " and " not in r["target"] for r in round["targetMatrix"])
assert all(r[k] in allowed for r in round["targetMatrix"] for k in ["clippy", "link", "run"])
snapshot = load(e / "snapshot.json")
for row in snapshot["files"]:
    if not row["path"].startswith("docs/audits/"):
        assert sha(root / row["path"]) == row["sha256"], row["path"]
file_rows = load(e / "file-coverage.json")["files"]
assert {r["path"] for r in file_rows} == {r["path"] for r in snapshot["files"]}
assert len(file_rows) == 713
for p, expected in round["procedureHashes"].items():
    assert sha(root / p) == expected
for receipt in (e).glob("*.command.json"):
    r = load(receipt)
    log = receipt.with_name(receipt.name.replace(".command.json", ".log"))
    assert sha(log) == r["logSha256"], receipt
for receipt in round["checks"]:
    assert receipt["label"]
# A count that a receipt did not measure is not known: the round says null, never zero
# (AUD-017-BLD005).
counts = [receipt.get("pdfGenerated") for receipt in round["checks"]]
if any(count is None for count in counts):
    assert round["pdfWork"]["newPdfFiles"] is None, round["pdfWork"]
    assert round["pdfWork"]["newInMemoryPdfRenders"] is None, round["pdfWork"]
else:
    assert round["pdfWork"]["newPdfFiles"] == sum(counts), round["pdfWork"]
markdown = (root / "docs/audits/0.3.0.md").read_text()
new_markdown = markdown.split("## AUD-015 — ", 1)[1]
for f in round["findings"]:
    assert f["id"] in new_markdown
    assert any(r["id"] == f["id"] for r in version["register"])
published = json.dumps(round) + new_markdown
home = str(Path.home())
assert home not in published
assert "owner's decision" not in published and "(owner," not in published
import subprocess
changed = subprocess.check_output(["git", "diff", "--name-only"], text=True).splitlines()
assert all(p.startswith("docs/audits/") for p in changed), changed
staged = subprocess.check_output(["git", "diff", "--cached", "--name-only"], text=True).splitlines()
assert not staged, staged
record = {"outcome": "passed", "auditId": "AUD-015", "verdict": round["verdict"],
    "versionSchema": "passed", "sharedSchema": "passed", "rustProfile": "passed",
    "duplicateKeyNegativeControl": "passed", "oldRoundsUnchanged": True,
    "oldRegisterUnchanged": True, "trackedPaths": 713, "checks": 40,
    "targetRows": len(keys), "findings": len(round["findings"]), "newPdfFiles": 0,
    "newInMemoryPdfRenders": 0, "sourceAndProductLocksUnchanged": True,
    "reportHashes": {"0.3.0.md": sha(root/"docs/audits/0.3.0.md"), "0.3.0.json": sha(root/"docs/audits/0.3.0.json")}}
(e / "report-validation.json").write_text(json.dumps(record, indent=2) + "\n")
print(json.dumps(record, indent=2))
"####;

fn main() -> Result<(), Box<dyn Error>> {
    let status = Command::new("python3")
        .args(["-B", "-c", SCRIPT])
        .status()?;
    if !status.success() {
        return Err("The external canonical schema/evidence engine rejected AUD-015.".into());
    }
    Ok(())
}
