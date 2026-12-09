//! AUD-015's snapshot, immutable command receipts and V2 report assembly; no product mutation.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const E: &str = "docs/audits/AUD-015-evidence";
const BASE: &str = "55e8e8e28dae9b3278bbebedfff9b6277d352053";
const PREVIOUS: &str = "135b26593b8577364a671c7b0a0ffae02b5b95c4";
const GUIDE: &str = "../.github/audits/FULL_AUDIT_GUIDE_V2.md";

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn output(program: &str, args: &[&str]) -> Result<Vec<u8>> {
    let result = Command::new(program).args(args).output()?;
    if !result.status.success() {
        return Err(format!(
            "{program} failed: {}",
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(result.stdout)
}

fn text(program: &str, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(output(program, args)?)?.trim().to_owned())
}

fn read(path: impl AsRef<Path>) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn save(path: impl AsRef<Path>, value: &Value) -> Result<()> {
    let mut file = OpenOptions::new().create_new(true).write(true).open(path)?;
    writeln!(file, "{}", serde_json::to_string_pretty(value)?)?;
    Ok(())
}

fn time() -> Result<String> {
    text("date", &["-u", "+%FT%TZ"])
}

fn resources() -> Result<Value> {
    let memory = fs::read_to_string("/proc/meminfo")?;
    let field = |key: &str| -> u64 {
        memory
            .lines()
            .find(|line| line.starts_with(key))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|number| number.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let mut hottest = 0_u64;
    for entry in fs::read_dir("/sys/class/thermal")? {
        let path = entry?.path();
        let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
        if matches!(kind.trim(), "acpitz" | "TCPU" | "x86_pkg_temp") {
            let temperature = fs::read_to_string(path.join("temp"))?
                .trim()
                .parse::<u64>()?;
            hottest = hottest.max(temperature);
        }
    }
    Ok(
        json!({"totalBytes":field("MemTotal:"),"availableBytes":field("MemAvailable:"),
        "swapFreeBytes":field("SwapFree:"),"hottestMilliCelsius":hottest}),
    )
}

/// Each file of `revision`, its path and the SHA-256 of its blob, read from Git's objects: the
/// commit's bytes, whatever the working tree held as they were read (AUD-017-BLD005).
fn tracked_at(revision: &str) -> Result<Vec<Value>> {
    let tree = output("git", &["ls-tree", "-rz", "--full-tree", revision])?;
    let mut blobs = Vec::new();
    for row in tree.split(|byte| *byte == 0).filter(|row| !row.is_empty()) {
        let (meta, path) = std::str::from_utf8(row)?
            .split_once('\t')
            .ok_or("an ls-tree row without a path")?;
        if let [_, "blob", object] = meta.split(' ').collect::<Vec<_>>()[..] {
            blobs.push((path.to_owned(), object.to_owned()));
        }
    }
    let mut child = Command::new("git")
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("cat-file's input")?;
    let names: String = blobs
        .iter()
        .map(|(_, object)| format!("{object}\n"))
        .collect();
    // Written on a thread of its own, so that a full output pipe cannot hold both sides.
    let writer = thread::spawn(move || input.write_all(names.as_bytes()));
    let out = child.wait_with_output()?;
    writer.join().map_err(|_| "cat-file's writer")??;
    if !out.status.success() {
        return Err("git cat-file failed".into());
    }
    let mut rest = out.stdout.as_slice();
    let mut files = Vec::new();
    for (path, object) in blobs {
        let end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or("a cat-file header")?;
        let header = std::str::from_utf8(&rest[..end])?;
        let size: usize = match header.split(' ').collect::<Vec<_>>()[..] {
            [read, "blob", size] if read == object => size.parse()?,
            _ => return Err(format!("cat-file answered {header} for {object}").into()),
        };
        let body = rest.get(end + 1..end + 1 + size).ok_or("a short blob")?;
        files.push(json!({"path":path,"sha256":digest(body)}));
        rest = rest
            .get(end + 2 + size..)
            .ok_or("a blob without its line end")?;
    }
    Ok(files)
}

fn source_tree(revision: &str) -> Result<Vec<u8>> {
    let tree = output("git", &["ls-tree", "-rz", "--full-tree", revision])?;
    let mut selected = Vec::new();
    for row in tree.split(|byte| *byte == 0).filter(|row| !row.is_empty()) {
        if !row
            .split(|byte| *byte == b'\t')
            .nth(1)
            .is_some_and(|path| path.starts_with(b"docs/audits/"))
        {
            selected.extend_from_slice(row);
            selected.push(0);
        }
    }
    Ok(selected)
}

/// The working tree as `git status --porcelain=v1` says it: refused where a tracked file differs
/// from the commit, in the index or on disk, as the hashes would then not be the commit's;
/// otherwise the untracked paths beside it, which the report names (AUD-016-BLD003).
fn untracked_only(status: &str) -> Result<Vec<String>> {
    let mut untracked = Vec::new();
    for line in status.lines().filter(|line| !line.is_empty()) {
        match line.split_at_checked(3) {
            Some(("?? ", path)) => untracked.push(path.to_owned()),
            _ => return Err(format!("A tracked file differs from the commit: {line}").into()),
        }
    }
    Ok(untracked)
}

/// What the report says of the working tree, from the state the capture recorded.
fn working_tree(snapshot: &Value) -> Result<String> {
    let status = snapshot["workingTreeBefore"]
        .as_str()
        .ok_or("snapshot workingTreeBefore")?;
    let untracked = untracked_only(status)?;
    Ok(if untracked.is_empty() {
        "Clean baseline; only this audit's report and harness additions afterwards.".to_owned()
    } else {
        format!(
            "The commit's tracked files, with {} untracked paths beside them: {}.",
            untracked.len(),
            untracked.join(", ")
        )
    })
}

fn capture() -> Result<()> {
    fs::create_dir_all(E)?;
    if text("git", &["rev-parse", "HEAD"])? != BASE {
        return Err("The checkout is not the assigned candidate.".into());
    }
    let before = text("git", &["status", "--porcelain=v1"])?;
    untracked_only(&before)?;
    // The hashes are the commit's own, from its objects; the live checkout that the commands run
    // in must be that commit, and clean, before and after.
    let files = tracked_at(BASE)?;
    if text("git", &["rev-parse", "HEAD"])? != BASE
        || text("git", &["status", "--porcelain=v1"])? != before
    {
        return Err("The checkout changed while the commit's files were read.".into());
    }
    if source_tree(BASE)? != source_tree(PREVIOUS)? {
        return Err(
            "Prior implementation inputs changed; retained evidence needs reassessment.".into(),
        );
    }
    let record = json!({"auditId":"AUD-015","utc":time()?,"commit":BASE,
        "workingTreeBefore":before,
        "fullGitTreeFingerprint":digest(&output("git",&["ls-tree","-rz",BASE])?),
        "nonAuditGitTreeFingerprint":digest(&source_tree(BASE)?),
        "identicalImplementationRevision":PREVIOUS,"files":files,
        "resources":resources()?,"pdfGenerated":null,
        "pdfBasis":"Not measured: no list of what the commands wrote was taken (AUD-017-BLD005)."});
    save(format!("{E}/snapshot.json"), &record)?;
    let mut hashes = serde_json::Map::new();
    for path in [
        GUIDE,
        "../.github/audits/AUDIT_STANDARD.md",
        "../.github/audits/AUDIT_TEMPLATE.md",
        "../.github/audits/audit-report.schema.json",
        "../.github/audits/audit-report-rust.schema.json",
        "../.github/audits/audit-version.schema.json",
        "docs/audits/TARGETS.md",
        "../AGENTS.md",
        "AGENTS.md",
        "../.github/instructions/code-core.instructions.md",
        "../.github/instructions/code-rust.instructions.md",
        "../.github/instructions/audits.instructions.md",
    ] {
        hashes.insert(path.to_owned(), json!(digest(&fs::read(path)?)));
    }
    save(format!("{E}/procedure-hashes.json"), &Value::Object(hashes))?;
    let mut checks = Vec::new();
    for line in fs::read_to_string(GUIDE)?.lines() {
        if let Some(title) = line.strip_prefix("### CHECK-") {
            let (id, name) = title
                .split_once(" — ")
                .ok_or("Malformed procedure heading")?;
            let id = format!("CHECK-{id}");
            let source = id.starts_with("CHECK-SEC")
                || id.starts_with("CHECK-API")
                || id.starts_with("CHECK-ARC")
                || id == "CHECK-FUN-001"
                || id == "CHECK-FUN-002"
                || id == "CHECK-FUN-006";
            checks.push(json!({"checkId":id,"title":name,
                "owner":if source {"source-reviewer"} else {"coordinator"},
                "expectedEvidence":"Exact source/body/caller assessment, positive controls and qualified retained or new per-target evidence; omitted work has an allowed explicit outcome."}));
        }
    }
    if checks.len() != 40 {
        return Err("V2 must assign40checks before execution.".into());
    }
    save(format!("{E}/check-plan.json"), &json!(checks))?;
    println!(
        "AUD-015: {} tracked paths;40V2checks; implementation inputs identical.",
        record["files"].as_array().ok_or("files")?.len()
    );
    Ok(())
}

fn prepare() -> Result<()> {
    let old = read("docs/audits/0.3.0.json")?;
    if old["rounds"]
        .as_array()
        .ok_or("rounds")?
        .iter()
        .any(|row| row["auditId"] == "AUD-015")
    {
        return Err("AUD-015 already exists.".into());
    }
    save(format!("{E}/version-before.json"), &old)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(format!("{E}/markdown-before.txt"))?;
    file.write_all(&fs::read("docs/audits/0.3.0.md")?)?;
    let mut admissions = Vec::new();
    for entry in fs::read_dir("docs/audits/AUD-014-evidence")? {
        let path = entry?.path();
        if !path.to_string_lossy().ends_with(".command.json") {
            continue;
        }
        let record = read(&path)?;
        let label = path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("name")?
            .trim_end_matches(".command.json");
        let log = path.with_file_name(format!("{label}.log"));
        let actual = digest(&fs::read(&log)?);
        let recorded = record["logSha256"].as_str().ok_or("log hash")?;
        admissions.push(json!({"label":label,"receipt":path,"receiptSha256":digest(&fs::read(&path)?),
            "log":log,"logSha256":actual,"originalHashMatches":actual==recorded,
            "originalCommand":record["command"],"originalExitCode":record["exitCode"],
            "sourceContext":"Non-audit tracked inputs match135b265 exactly; original evidence has no per-command before/after source hash.",
            "admission":if label=="wipe-probe" {"refused as sound memory proof: undefined uninitialized byte reads"}
                else if label=="negative-controls" {"not replayed: mutates tracked lockfile; old observed result only"}
                else {"retained at original target/profile/filter/count and stated gaps only; no new execution credit"}}));
    }
    save(
        format!("{E}/retained-evidence.json"),
        &json!({"entries":admissions,
        "revision":PREVIOUS,"nonAuditMatches":true,"counting":"Prior test counts are not added to fresh counts."}),
    )?;
    println!("Preserved original rounds and retained receipt/log identities.");
    Ok(())
}

fn source_coverage() -> Result<()> {
    let snapshot = read(format!("{E}/snapshot.json"))?;
    let fresh = [
        "xtask/src/check.rs",
        "xtask/src/main.rs",
        "xtask/src/release.rs",
        "xtask/src/windows.rs",
        "crates/mnemocode-cli/src/os/windows.rs",
        "crates/mnemocode-cli/src/os/relay/host.rs",
        "crates/mnemocode-cli/src/os/protect.rs",
        "crates/mnemocode-cli/src/commands/self_test.rs",
        "crates/mnemocode/src/lib.rs",
        "crates/mnemocode/src/secret.rs",
        "crates/mnemocode/src/search.rs",
        "crates/mnemocode-wasm/src/lib.rs",
        "crates/mnemocode-wasm/src/host.rs",
        "docs/audits/harnesses/0.3.0/AUD-013/negative-controls.sh",
        "docs/audits/harnesses/0.3.0/AUD-014/wipe-probe/src/main.rs",
        "SECURITY.md",
        "Cargo.toml",
        "crates/mnemocode/Cargo.toml",
        "docs/audits/TARGETS.md",
        ".github/workflows/ci.yml",
        ".github/workflows/release.yml",
        "docs/audits/0.3.0.json",
        "docs/audits/0.3.0.md",
        "docs/audits/README.md",
    ];
    let mut files = Vec::new();
    let mut unsafe_sites = Vec::new();
    let mut public_sites = Vec::new();
    for row in snapshot["files"].as_array().ok_or("files")? {
        let path = row["path"].as_str().ok_or("path")?;
        let known = fresh.contains(&path);
        files.push(json!({"path":path,"sha256":row["sha256"],
            "method":if known {"Fresh selected source/contract/preflight/claim ranges; not necessarily complete body"}
                else {"Qualified unchanged-input prior report scope plus current identity/consumer inventory; no new whole-body claim"},
            "prior":"AUD-013 source assessment and AUD-014 fixes at identical135b265 non-audit tree; original gap/unsupported/unsound evidence qualifications retained.",
            "newExecution":"Only explicitly recorded commands, whose PDF output was not measured; a hash or inventory is not semantic proof."}));
        if !path.ends_with(".rs") {
            continue;
        }
        // The commit's own bytes, not the working file, which may differ under the same HEAD.
        let source = String::from_utf8(output("git", &["show", &format!("{BASE}:{path}")])?)?;
        for (index, line) in source.lines().enumerate() {
            if line.contains("unsafe {")
                || line.contains("unsafe impl ")
                || line.contains("extern \"")
            {
                unsafe_sites.push(json!({"path":path,"line":index+1,"text":line.trim(),
                    "depth":"Lexical location inventory, not proof of soundness. Target selection derives from cfg/module/CI context; only explicitly read module preconditions are fresh.",
                    "unresolved":"All-target caller/failure/test mapping is not fully newly established; CHECK-SEC-009 blocked."}));
            }
            if line.trim_start().starts_with("pub ") {
                public_sites.push(json!({"path":path,"line":index+1,"text":line.trim(),
                    "depth":"Lexical public-surface inventory, not an AST-complete callable count or body review."}));
            }
        }
    }
    save(
        format!("{E}/file-coverage.json"),
        &json!({"files":files,"baselineCount":713,
        "scope":"Whole snapshot accounted for; source/body execution incomplete, with specific retained depth, never a full proof."}),
    )?;
    save(format!("{E}/unsafe-inventory.json"), &json!(unsafe_sites))?;
    save(format!("{E}/public-surface.json"), &json!(public_sites))?;
    let mut rules = Vec::new();
    for name in [
        "code-core",
        "code-rust",
        "code-tooling",
        "docs",
        "ci",
        "terminal-ui",
    ] {
        let path = format!("../.github/instructions/{name}.instructions.md");
        for line in fs::read_to_string(&path)?.lines() {
            if let Some(title) = line.strip_prefix("### ")
                && let Some((id, name)) = title.split_once(" · ")
            {
                rules.push(json!({"ruleId":id,"title":name,
                        "outcome":if matches!(id,"CORE-28"|"CORE-43"|"CORE-53"|"CORE-56"|"DOC-06"|"DOC-07")
                            {"failed"} else {"blocked"},
                        "meaning":"Confirmed evidence/gate issues affect named rules; otherwise support is limited to the explicit fresh/retained source and target scope, not an every-function compliance assertion.",
                        "source":path}));
            }
        }
    }
    save(format!("{E}/rule-coverage.json"), &json!(rules))?;
    save(
        format!("{E}/source-review.json"),
        &json!({
            "reviewer":"coordinator defensive source/claim assessment",
            "cancelledWorker":"No source worker result was returned; none is cited as independent acceptance.",
            "freshScope":fresh,"fileLedger":"file-coverage.json","unsafeLedger":"unsafe-inventory.json",
            "publicSurface":"public-surface.json","rules":"rule-coverage.json",
            "fullBodyCoverageNew":false,"fullScopeExecution":"incomplete",
            "findingBasis":"Original exact-commit failedCI, direct Windows/xtask/unsafe-harness source and V2 claim review; no exploit or arbitrary new inputs.",
            "limits":"Not all713 bodies/public operations/unsafe cfg branches were reread; unchanged source and accepted earlier semantic scopes remain retained only at their actual depth."
        }),
    )?;
    println!("Recorded all713paths, lexical unsafe/public inventories and honest rule limits.");
    Ok(())
}

/// What a command runs on in the checkout, as one digest: HEAD, the status, and how the tracked
/// files differ from HEAD.
fn live_inputs() -> Result<String> {
    let mut seen = output("git", &["rev-parse", "HEAD"])?;
    seen.extend(output("git", &["status", "--porcelain=v1", "-z"])?);
    seen.extend(output("git", &["diff", "--binary", "HEAD"])?);
    Ok(digest(&seen))
}

fn run(label: &str, command: &[String]) -> Result<()> {
    if label.is_empty()
        || !label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        || command.is_empty()
    {
        return Err("Use run LABEL COMMAND [ARGUMENTS].".into());
    }
    let path = PathBuf::from(format!("{E}/{label}.log"));
    let log = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)?;
    // A command runs on the working files, which can differ under the same HEAD: they are taken as
    // the snapshot's only where HEAD is the commit, no tracked file differs from it, and nothing of
    // this changed while the command ran (AUD-017-BLD005).
    let inputs_before = live_inputs()?;
    let at_commit = text("git", &["rev-parse", "HEAD"])? == BASE
        && output("git", &["diff", "--binary", "HEAD"])?.is_empty();
    let before = resources()?;
    let start = time()?;
    let clock = Instant::now();
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .spawn()?;
    let mut samples = vec![before];
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        samples.push(resources()?);
        thread::sleep(Duration::from_secs(2));
    };
    let ended = time()?;
    let inputs_after = live_inputs()?;
    let receipt = json!({"command":command,"startedUtc":start,"endedUtc":ended,
        "liveInputsBefore":inputs_before,"liveInputsAfter":inputs_after,
        "boundToSnapshot":at_commit && inputs_after == inputs_before,
        "inputsBasis":"SHA-256 of HEAD, git status --porcelain=v1 -z and git diff --binary HEAD, taken just before and after the command; untracked files are named by the status, not hashed.",
        "durationSeconds":clock.elapsed().as_secs_f64(),"exitCode":status.code(),
        "logSha256":digest(&fs::read(&path)?),"resources":samples,
        "memoryMethod":"Whole-machine MemAvailable and hottest named sensors sampled every2seconds; run-capped controls its own scope. No CPU/RSS peak between samples is guaranteed.",
        "pdfGenerated":null,"pdfBasis":"Not measured: no list of what the command wrote was taken; the preflight admits commands that write no PDF (AUD-017-BLD005)."});
    save(format!("{E}/{label}.command.json"), &receipt)?;
    println!("{label}: exit={:?}", status.code());
    if !status.success() {
        return Err(format!("Recorded command failed: {label}").into());
    }
    Ok(())
}

fn anonymous(value: &Value) -> Value {
    match value {
        Value::String(text) => {
            let home = std::env::var("HOME").unwrap_or_default();
            if home.is_empty() {
                return value.clone();
            }
            Value::String(text.replace(&home, "/home/user"))
        }
        Value::Array(values) => Value::Array(values.iter().map(anonymous).collect()),
        Value::Object(values) => Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), anonymous(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// Append only new array entries; do not reserialize any historical object or root key.
fn append_raw_array(original: &str, key: &str, added: &[Value]) -> Result<String> {
    let field = format!("\"{key}\": [");
    let opening = original.find(&field).ok_or("Missing root array")? + field.len() - 1;
    let (mut depth, mut quoted, mut escaped) = (0_usize, false, false);
    for (offset, byte) in original.as_bytes()[opening..].iter().copied().enumerate() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
            continue;
        }
        match byte {
            b'"' => quoted = true,
            b'[' => depth += 1,
            b']' => {
                depth = depth.checked_sub(1).ok_or("Invalid array")?;
                if depth != 0 {
                    continue;
                }
                let closing = opening + offset;
                let end = original[..closing].trim_end().len();
                let mut result = original[..end].to_owned();
                for item in added {
                    result.push_str(",\n");
                    result.push_str(
                        &serde_json::to_string_pretty(item)?
                            .lines()
                            .map(|line| format!("    {line}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
                result.push_str(&original[end..]);
                return Ok(result);
            }
            _ => {}
        }
    }
    Err("Unclosed root array".into())
}

fn target_matrix(receipts: &[Value]) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    let targets = [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "x86_64-pc-windows-gnu",
        "x86_64-pc-windows-msvc",
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
    ];
    for target in targets {
        for package in [
            "mnemocode",
            "mnemocode-cards",
            "mnemocode-embroidery",
            "mnemocode-cli",
            "mnemocode-wasm",
            "xtask",
            "bc-crypto",
            "sskr",
            "bc-shamir",
        ] {
            for profile in ["debug", "release"] {
                let host = target == targets[0];
                let label = format!("core-{profile}");
                let fresh = host
                    && package == "mnemocode"
                    && receipts
                        .iter()
                        .any(|receipt| receipt["label"] == label && receipt["exitCode"] == 0);
                let windows = target.contains("windows");
                let macos = target.contains("apple");
                let cli_failed =
                    profile == "debug" && (windows || macos) && package == "mnemocode-cli";
                let ci_core = profile == "debug"
                    && (windows || target == "aarch64-unknown-linux-gnu")
                    && package == "mnemocode";
                rows.push(json!({"package":package,"target":target,"profile":profile,
                    "features":"default","environment":if host {"nativeLinux local; partial library execution only"} else {"required native runner; per-job CI evidence separately recorded"},
                    "required":target!="x86_64-pc-windows-msvc" && (profile=="debug" || host)
                        && package!="mnemocode-wasm",
                    "clippy":if profile=="debug" && (windows || macos || target=="aarch64-unknown-linux-gnu") {"passed"} else {"not-run"},
                    "link":if fresh || cli_failed || ci_core {"passed"} else {"not-run"},
                    "run":if cli_failed {"failed"} else if fresh || ci_core {"passed"} else {"not-run"},
                    "revision":BASE,"runner":if host {Some("nativeLinux")} else {None},
                    "evidence":if fresh {format!("localAUD-015-evidence/{label}.command.json")} else if cli_failed
                        {"Existing exactcommitCI: WindowsCLIlib2fail or macOScard_saves9fail; partial counts and source/fixture diagnosis limits explicit, not local execution.".to_owned()}
                        else if ci_core {"Existing exactcommitnativeCI log contains actual core249-unit result; no native output gallery replay by this audit.".to_owned()}
                        else {"Not newly executed; unchanged prior input results are retained only at their original limited scope. See retained-evidence.json and CI record.".to_owned()}}));
            }
        }
    }
    rows.push(json!({"package":"mnemocode-wasm native test bench","target":"x86_64-unknown-linux-gnu",
        "profile":"debug","features":"--all-features","environment":"nativeLinux host binding test bench",
        "required":false,"clippy":"not-run","link":"not-run","run":"not-run","revision":BASE,
        "evidence":"Separate explicit xtask/src/check.rs configuration. The native bench is not a shipped native binding target; required wasm32 profile rows are separate. No fresh all-features test execution is claimed."}));
    let snapshot = read(format!("{E}/snapshot.json"))?;
    for file in snapshot["files"].as_array().ok_or("snapshot files")? {
        let path = file["path"].as_str().ok_or("manifest path")?;
        if !path.starts_with("docs/audits/") || !path.ends_with("/Cargo.toml") {
            continue;
        }
        rows.push(json!({"package":format!("audit harness:{path}"),"target":"x86_64-unknown-linux-gnu",
            "profile":if path.contains("wipe-probe") {"release"} else {"debug"},
            "features":"manifest defaults; historical tool configuration, not product support",
            "environment":"localnativeRust harness; retained command metadata controls any execution credit",
            "required":false,"clippy":"not-run","link":"not-run","run":"not-run","revision":BASE,
            "evidence":"Frozen historical harness manifest included in target inventory; no new run or supported product target is inferred. Undefined allocator probe and source-mutating controls are explicitly excluded."}));
    }
    rows.push(json!({"package":"aud015-evidence and validate","target":"x86_64-unknown-linux-gnu",
        "profile":"debug","features":"default","environment":"local native audit-only tool, not product",
        "required":false,"clippy":"passed","link":"passed","run":"passed","revision":BASE,
        "evidence":"harness-gates receipt plus capture/report/schema-engine records; tool only, zero product/PDF execution credit."}));
    let profiles = read("wasm-profiles.json")?;
    for (profile, features) in profiles["profiles"].as_object().ok_or("wasm profiles")? {
        rows.push(json!({"package":format!("mnemocode-wasm/{profile}"),"target":"wasm32-unknown-unknown",
            "profile":"wasm","features":features.to_string(),"environment":"wasmi2.0.4 native host harness",
            "required":true,"clippy":"not-run","link":"not-run","run":"not-run","revision":BASE,
            "evidence":"No fresh page/probe invocation; exact prior production inputs match but render reachability excludes an uncontrolled replay."}));
    }
    for (tool, target) in [
        ("Miri-strict", "x86_64-unknown-linux-gnu"),
        ("Miri-tree-borrows", "x86_64-unknown-linux-gnu"),
        ("Miri-strict", "i686-unknown-linux-gnu"),
        ("Miri-strict", "s390x-unknown-linux-gnu"),
        ("AddressSanitizer", "x86_64-unknown-linux-gnu"),
    ] {
        rows.push(json!({"package":"portable library analysis","target":target,"profile":tool,
            "features":"original filtered tests; details retained not replayed","environment":"nightly-2026-11-13",
            "required":tool!="AddressSanitizer","clippy":"not-run","link":"not-run","run":"not-run","revision":BASE,
            "evidence":"Prior tool records retained with unsupported subtests explicit; no fresh dynamic analysis credit."}));
    }
    for target in [
        "text",
        "file",
        "candidates",
        "picture",
        "repair",
        "keys",
        "relay",
    ] {
        rows.push(json!({"package":format!("fuzz/{target}"),"target":"x86_64-unknown-linux-gnu",
            "profile":"fuzz","features":"--cfg fuzzing","environment":"nightly-2026-11-13,cargo-fuzz0.13.2",
            "required":true,"clippy":"not-run","link":"not-run","run":"not-run","revision":BASE,
            "evidence":"Prior90-second run retained at exact input identity; file target can reach PDF generation, so blanket campaign not replayed."}));
    }
    rows.push(json!({"package":"mnemocode-cli release imports","target":"x86_64-pc-windows-gnu",
        "profile":"release","features":"default","environment":"ubuntu24.04 MinGW cross-link; existingGitHub gate",
        "required":true,"clippy":"not-run","link":"passed","run":"failed","revision":BASE,
        "evidence":"Existing exact-commit CI46979871262/job143817608413 links release then windows-imports rejects3DLLs; gate run is not native Windows execution."}));
    Ok(rows)
}

fn report() -> Result<()> {
    let original = read(format!("{E}/version-before.json"))?;
    let mut version = original.clone();
    let snapshot = read(format!("{E}/snapshot.json"))?;
    let assessment = read(format!("{E}/assessment.json"))?;
    let mut receipts = Vec::new();
    for entry in fs::read_dir(E)? {
        let path = entry?.path();
        if path.to_string_lossy().ends_with(".command.json") {
            let mut receipt = read(&path)?;
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("receipt name")?;
            receipt["label"] = json!(name.trim_end_matches(".command.json"));
            receipt["outcome"] = json!(match receipt["exitCode"].as_i64() {
                Some(0) => "passed",
                Some(124 | 75 | 137) => "blocked",
                _ => "failed",
            });
            receipts.push(receipt);
        }
    }
    receipts.sort_by_key(|row| row["label"].as_str().unwrap_or("").to_owned());
    let matrix = target_matrix(&receipts)?;
    let plan = read(format!("{E}/check-plan.json"))?;
    let ledger: Vec<Value> = plan.as_array().ok_or("plan")?.iter().map(|row| {
        let id = row["checkId"].as_str().unwrap_or("");
        let decision = &assessment["checkDecisions"][id];
        json!({"checkId":id,"category":id.split('-').nth(1),"scope":row["title"],
            "owner":row["owner"],"outcome":decision["outcome"],"method":decision["reason"],
            "snapshot":BASE,"evidence":"localAUD-015-evidence; source review and explicitly retained context"})
    }).collect();
    let round = anonymous(
        &json!({"schemaVersion":1,"auditId":"AUD-015","auditNumber":15,
        "date":time()?.get(..10).ok_or("date")?,"title":"Defensive V2 whole-snapshot audit with bounded document work",
        "reviewer":{"name":"Defensive coordinator review with independent final evidence challenge",
            "model":null,"reasoningEffort":null,
            "phases":[{"phase":"initial preflight","model":"gpt-6.1-sol","reasoningEffort":null},
                {"phase":"continuation","model":null,"clientLabel":"GPT6.2","reasoningEffort":null}],
            "phaseNote":"Client model change toGPT6.2 was stated during this run; exact replacement service model/effort was not exposed to the recorder. Tool results and phases remain individually dated."},
        "snapshot":{"commit":BASE,"workingTree":working_tree(&snapshot)?,
            "sourceFingerprint":snapshot["fullGitTreeFingerprint"],"nonAuditGitTreeFingerprint":snapshot["nonAuditGitTreeFingerprint"],
            "inventoryMethod":"SHA256 of git ls-tree -rz at exact commit; separately bound working-file hashes."},
        "scope":assessment["scope"],"auditKind":"ordinary","releasePhase":null,"verdict":"FAIL",
        "verdictReason":"The existing exact-candidate Windows release-import gate failed. Required per-target and dynamic-analysis results remain missing or uncredited; PDF-generating suites were deliberately not replayed.",
        "checks":receipts,"coverageLedger":ledger,"targetMatrix":matrix,"findings":assessment["findings"],
        "observations":[],"observationsText":assessment["observations"],"remediation":[],
        "procedureHashes":read(format!("{E}/procedure-hashes.json"))?,"grants":assessment["grants"],
        "limitations":assessment["limitations"],"pdfWork":{"newPdfFiles":null,"newInMemoryPdfRenders":null,"basis":"Not measured: no list of what the commands wrote was taken (AUD-017-BLD005).",
            "preflight":"preflight.json; full workspace/feature/gallery/self-test/smoke/fuzz-file replays excluded.",
            "retained":"Prior rendering evidence is input-qualified, never credited as fresh execution."},
        "sourceReview":{"localOnly":true,"path":format!("{E}/source-review.json")},
        "finalReview":"pending"}),
    );
    version["rounds"]
        .as_array_mut()
        .ok_or("rounds")?
        .push(round.clone());
    for finding in assessment["findings"].as_array().ok_or("findings")? {
        version["register"].as_array_mut().ok_or("register")?.push(json!({
            "id":finding["id"],"severity":finding["severity"],"status":finding["status"],
            "title":finding["title"],"foundIn":{"auditId":"AUD-015","commit":BASE},
            "fixCommits":[],"verificationCommit":null,"relatedIds":[],
            "evidence":"AUD-015 exact candidate report, source and existing CI records; no remediation applied."}));
    }
    // A report draft is derived data, unlike immutable source snapshots and original receipts.
    fs::write(
        format!("{E}/round.json"),
        format!("{}\n", serde_json::to_string_pretty(&round)?),
    )?;
    let original_json = String::from_utf8(output(
        "git",
        &["show", &format!("{BASE}:docs/audits/0.3.0.json")],
    )?)?;
    let with_round = append_raw_array(&original_json, "rounds", std::slice::from_ref(&round))?;
    let previous_count = original["register"].as_array().ok_or("old register")?.len();
    let new_entries = &version["register"].as_array().ok_or("new register")?[previous_count..];
    let preserved_json = append_raw_array(&with_round, "register", new_entries)?;
    if serde_json::from_str::<Value>(&preserved_json)? != version {
        return Err("Surgical JSON insertion changed report semantics.".into());
    }
    fs::write("docs/audits/0.3.0.json", preserved_json)?;
    let mut markdown = fs::read_to_string(format!("{E}/markdown-before.txt"))?;
    let mut register = String::new();
    for f in assessment["findings"].as_array().ok_or("findings")? {
        register.push_str(&format!("| {} | {} | {} | AUD-015 at`55e8e8e` | open | — | — | Exact-commit CI/source/V2 evidence in AUD-015; no fix applied. |\n",
            f["id"].as_str().unwrap_or(""), f["severity"].as_str().unwrap_or(""),
            f["title"].as_str().unwrap_or("")));
    }
    let summary = "72 findings: 41 verified, 29 fixed, 2 deferred.";
    markdown = markdown.replacen(&format!("\n\n{summary}"),
        &format!("\n{}\n{}\n\n{}",register,
            "AUD-015 adds seven open findings; the preceding72 historical dispositions remain as originally recorded.",
            summary),1);
    markdown = markdown.replacen("\n\nThe fixes of AUD-013",
        "\n| [AUD-015](#aud-015) | 2026-12-02 | `55e8e8e` | ordinary defensive full-scope V2 audit, bounded document work | FAIL |\n\nThe fixes of AUD-013",1);
    markdown.push_str("\n<a id=\"aud-015\"></a>\n");
    markdown.push_str(&format!("\n## AUD-015 — {} — {BASE} — FAIL\n\n### Audit and release decision\n\n**FAIL**, ordinary full-scope V2 audit. The request to audit the complete commit does not itself request release-level execution. The exact-commit Windows GNU release-import gate and native suites failed; all ordinary-audit gaps remain listed. Those observed failures also block a release, but release artifacts and tagged acceptance are not claimed. Optional release-only rows are separated from ordinary required rows.\n\n### Snapshot and scope\n\n713 baseline tracked paths; source excluding audit records is byte-identical to`{PREVIOUS}`. Full tree fingerprint`{}`; non-audit tree`{}`. Prior checks are retained evidence only, not rerun. Read-only preflight excluded mass document work before execution. **New PDF files and in-memory PDF renders: not measured, as no list of what the commands wrote was taken.**\n\n",
        time()?.get(..10).ok_or("date")?, snapshot["fullGitTreeFingerprint"].as_str().unwrap_or(""),
        snapshot["nonAuditGitTreeFingerprint"].as_str().unwrap_or("")));
    markdown.push_str("### Findings\n\n");
    for f in assessment["findings"].as_array().ok_or("findings")? {
        markdown.push_str(&format!("#### {} — {} — {}\n\n- Status:{}; release blocking:{}.\n- Location:{}.\n- Expected:{}\n- Observed:{}\n- Impact:{}\n- Evidence:{}\n- Recommended correction:{}\n- Required verification:{}\n\n",
            f["id"].as_str().unwrap_or(""), f["severity"].as_str().unwrap_or(""), f["title"].as_str().unwrap_or(""),
            f["status"],f["releaseBlocking"],f["affected"],f["expected"],f["observed"],f["impact"],
            f["evidence"],f["recommendedFix"],f["requiredVerification"]));
    }
    markdown.push_str(
        "### Coverage ledger\n\n| Check | Outcome | Scope and evidence |\n| --- | --- | --- |\n",
    );
    for row in &ledger {
        markdown.push_str(&format!(
            "| {} | {} | {} |\n",
            row["checkId"].as_str().unwrap_or(""),
            row["outcome"].as_str().unwrap_or(""),
            row["method"].as_str().unwrap_or("")
        ));
    }
    markdown.push_str("\n### Exact target rows\n\nThe JSON AUD-015 targetMatrix is the authoritative expanded table: package/artifact, exact triple, profile, exact features and run environment are separate row keys. Miri models,ASan and each fuzz target are separate. Missing results are`not-run`, not a partial pass; the Windows import-gate row denotes a cross-linked gate, not a native Windows test. Prior debug/release/native/WASM/dynamic records are qualified individually in local`retained-evidence.json`.\n\n### Checks and fresh counts\n\n");
    for row in &receipts {
        markdown.push_str(&format!(
            "- `{}`: exit{}; UTC{} to{}; log SHA256`{}`; command`{}`; bound to the snapshot: {}.\n",
            row["label"].as_str().unwrap_or(""),
            row["exitCode"],
            row["startedUtc"].as_str().unwrap_or(""),
            row["endedUtc"].as_str().unwrap_or(""),
            row["logSha256"].as_str().unwrap_or(""),
            row["command"],
            row["boundToSnapshot"]
        ));
    }
    markdown.push_str("\nThe fresh core debug library run executed249tests,0failed,0ignored. The fresh release-library attempt ended124 during compilation under thermal pauses; no release-test pass is claimed. These are not added to prior or remote counts. The first audit-tool build failed on its SHA encoder and was corrected before product execution. The initial static gate stopped on this new audit manifest's lints-inheritance shape, not candidate code; the corrected audit-only manifest is checked separately. Two CI-log retrieval attempts failed on escaped output/in-progress log availability; raw existing job logs were then captured successfully to local files. All original failures remain visible. Exact phase/tool/source evidence, not duration alone, controls credit.\n\n### Grants, prior findings and assurance\n\nThe JSON grants ledger describes protection, launcher, inherited endpoint, file-output and DLL-search mechanisms with their extra authority and ordering limits. No exploitation or security-bypass reproduction was attempted. AUD-014-FUN001 remains deferred; prior fixes are not reopened without a concrete new path. Full-snapshot source coverage and its fresh versus retained depth are in local`source-review.json` and`file-coverage.json`; hashing and passing gates are not body-review proof.\n\n### Limitations and unrepeated work\n\n");
    for limit in assessment["limitations"].as_array().ok_or("limits")? {
        markdown.push_str(&format!("- {}\n", limit.as_str().unwrap_or("")));
    }
    markdown.push_str("\n### Independent final challenge\n\nPending final evidence review; no product, test, workflow, vendor, lockfile, branch, commit or release operation was changed by this audit. Times in this round are UTC. Older rounds/register dispositions retain their historical meaning.\n");
    fs::write("docs/audits/0.3.0.md", markdown)?;
    println!("AUD-015 appended; old JSON rounds unchanged semantically.");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [task] if task == "capture" => capture(),
        [task] if task == "prepare" => prepare(),
        [task] if task == "source" => source_coverage(),
        [task, label, command @ ..] if task == "run" => run(label, command),
        [task] if task == "report" => report(),
        _ => Err("Use capture, run LABEL COMMAND..., or report.".into()),
    }
}

/// The states of a working tree that a capture meets.
#[cfg(test)]
mod tests {
    use super::{digest, json, output, tracked_at, untracked_only, working_tree};

    /// A clean tree and one with untracked paths are taken, the latter named in the report; a
    /// tracked file changed on disk, staged, or both is refused, and so is a recorded state of one.
    #[test]
    fn a_capture_takes_only_the_commits_own_tracked_files() {
        assert!(untracked_only("").is_ok_and(|untracked| untracked.is_empty()));
        assert!(
            untracked_only("?? notes.txt\n?? tmp/a b\n")
                .is_ok_and(|untracked| untracked == ["notes.txt", "tmp/a b"])
        );
        for changed in [
            " M Cargo.toml\n",
            "M  Cargo.toml\n",
            "MM Cargo.toml\n",
            "A  new.rs\n",
            " D gone.rs\n",
        ] {
            assert!(untracked_only(changed).is_err(), "{changed}");
        }
        assert!(
            working_tree(&json!({"workingTreeBefore": ""}))
                .is_ok_and(|said| said.starts_with("Clean baseline"))
        );
        assert!(
            working_tree(&json!({"workingTreeBefore": "?? notes.txt\n"}))
                .is_ok_and(|said| said.contains("1 untracked paths beside them: notes.txt"))
        );
        assert!(working_tree(&json!({"workingTreeBefore": " M Cargo.toml\n"})).is_err());
        assert!(working_tree(&json!({})).is_err());
    }

    /// Each file's hash is that of the commit's blob, whatever the working tree holds: the same as
    /// git cat-file gives for it (AUD-017-BLD005).
    #[test]
    fn the_hashes_are_the_commits_own_blobs() -> super::Result<()> {
        let files = tracked_at("HEAD")?;
        let manifest = files
            .iter()
            .find(|file| file["path"] == "Cargo.toml")
            .ok_or("no Cargo.toml")?;
        let blob = output("git", &["cat-file", "blob", "HEAD:Cargo.toml"])?;
        assert_eq!(manifest["sha256"], json!(digest(&blob)));
        let listed = output(
            "git",
            &["ls-tree", "-r", "--full-tree", "--name-only", "HEAD"],
        )?;
        let count = listed
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .count();
        assert_eq!(files.len(), count);
        Ok(())
    }
}
