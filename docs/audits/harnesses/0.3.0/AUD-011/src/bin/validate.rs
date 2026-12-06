//! Checks the AUD-011 JSON against the workspace's audit schema and its Rust profile, refuses
//! duplicate keys, checks that the Markdown names the same findings, and that neither record
//! names a machine-local path. Writes docs/audits/AUD-011-evidence/report-validation.json.
#[path = "../../../../0.2.0/AUD-008/src/bin/unique.rs"]
mod unique;
use serde_json::{Value, json};
use std::{collections::BTreeSet, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// The two schema files, by the `$id` each names and by its file name.
struct Schemas {
    shared: Value,
    rust: Value,
}

impl Schemas {
    /// The schema a `$ref` names from `base`, with the pointer inside it.
    fn resolve<'a>(&'a self, reference: &str, base: &'a Value) -> Result<(&'a Value, &'a Value)> {
        let (file, pointer) = reference.split_once('#').unwrap_or((reference, ""));
        let root = match file {
            "" => base,
            "audit-report.schema.json" => &self.shared,
            "audit-report-rust.schema.json" => &self.rust,
            other => return Err(format!("unknown schema {other}").into()),
        };
        let target = if pointer.is_empty() {
            root
        } else {
            root.pointer(pointer).ok_or("missing schema reference")?
        };
        Ok((target, root))
    }
}

fn has_type(value: &Value, kind: &str) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        _ => false,
    }
}

/// Whether `value` meets `schema`, whose root is `root`.
fn valid(schemas: &Schemas, value: &Value, schema: &Value, root: &Value) -> Result<bool> {
    Ok(check(schemas, value, schema, root, "$").is_ok())
}

/// Checks `value` against `schema`; the first keyword that fails, with where.
fn check(schemas: &Schemas, value: &Value, schema: &Value, root: &Value, at: &str) -> Result<()> {
    let object = schema.as_object().ok_or("schema is not an object")?;
    for (key, rule) in object {
        let passed = match key.as_str() {
            "$schema" | "$id" | "title" | "$defs" | "description" | "then" | "else" => true,
            "$ref" => {
                let (target, base) = schemas.resolve(rule.as_str().ok_or("bad $ref")?, root)?;
                check(schemas, value, target, base, at)?;
                true
            }
            "allOf" => {
                for part in rule.as_array().ok_or("allOf is not an array")? {
                    check(schemas, value, part, root, at)?;
                }
                true
            }
            "anyOf" => {
                let mut any = false;
                for part in rule.as_array().ok_or("anyOf is not an array")? {
                    any |= valid(schemas, value, part, root)?;
                }
                any
            }
            "if" => {
                let branch = if valid(schemas, value, rule, root)? { "then" } else { "else" };
                if let Some(part) = object.get(branch) {
                    check(schemas, value, part, root, at)?;
                }
                true
            }
            "type" => match rule {
                Value::String(kind) => has_type(value, kind),
                Value::Array(kinds) => kinds
                    .iter()
                    .any(|kind| kind.as_str().is_some_and(|kind| has_type(value, kind))),
                _ => false,
            },
            "required" => rule
                .as_array()
                .ok_or("bad required")?
                .iter()
                .all(|key| key.as_str().is_some_and(|key| value.get(key).is_some())),
            "properties" => {
                if value.is_object() {
                    for (key, part) in rule.as_object().ok_or("bad properties")? {
                        if let Some(child) = value.get(key) {
                            check(schemas, child, part, root, &format!("{at}/{key}"))?;
                        }
                    }
                }
                true
            }
            "additionalProperties" => {
                if let Some(map) = value.as_object() {
                    let named = object.get("properties").and_then(Value::as_object);
                    for (key, child) in map {
                        if named.is_none_or(|named| !named.contains_key(key)) {
                            check(schemas, child, rule, root, &format!("{at}/{key}"))?;
                        }
                    }
                }
                true
            }
            "items" => {
                if let Some(items) = value.as_array() {
                    for (index, child) in items.iter().enumerate() {
                        check(schemas, child, rule, root, &format!("{at}/{index}"))?;
                    }
                }
                true
            }
            "contains" => match value.as_array() {
                Some(items) => {
                    let mut any = false;
                    for item in items {
                        any |= valid(schemas, item, rule, root)?;
                    }
                    any
                }
                None => true,
            },
            "minItems" => value
                .as_array()
                .is_none_or(|items| items.len() as u64 >= rule.as_u64().unwrap_or(u64::MAX)),
            "minProperties" => value
                .as_object()
                .is_none_or(|map| map.len() as u64 >= rule.as_u64().unwrap_or(u64::MAX)),
            "const" => value == rule,
            "enum" => rule.as_array().ok_or("bad enum")?.contains(value),
            "pattern" => match value.as_str() {
                Some(text) => {
                    regex::Regex::new(rule.as_str().ok_or("bad pattern")?)?.is_match(text)
                }
                None => true,
            },
            "minLength" => value.as_str().is_none_or(|text| {
                text.chars().count() as u64 >= rule.as_u64().unwrap_or(u64::MAX)
            }),
            "minimum" => value
                .as_f64()
                .is_none_or(|number| number >= rule.as_f64().unwrap_or(f64::INFINITY)),
            _ => return Err(format!("unsupported schema keyword {key}").into()),
        };
        if !passed {
            return Err(format!("{at}: schema keyword {key} failed").into());
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let audits = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let schemas_folder = audits.join("../../../.github/audits");
    let read = |path: &Path| -> Result<Value> { Ok(unique::read(&fs::read_to_string(path)?)?) };
    let schemas = Schemas {
        shared: read(&schemas_folder.join("audit-report.schema.json"))?,
        rust: read(&schemas_folder.join("audit-report-rust.schema.json"))?,
    };
    let json_path = audits.join("AUD-011-2026-11-26.json");
    let text = fs::read_to_string(&json_path)?;
    let report: Value = unique::read(&text)?;
    let mut problems = Vec::new();
    for (name, schema) in [("shared", &schemas.shared), ("rust", &schemas.rust)] {
        if let Err(error) = check(&schemas, &report, schema, schema, "$") {
            problems.push(format!("{name}: {error}"));
        }
    }
    let markdown = fs::read_to_string(audits.join("AUD-011-2026-11-26.md"))?;
    let heading = regex::Regex::new(r"(?m)^#### (AUD-011-(?:SEC|FUN|API|BLD|DOC|UI|ARC)[0-9]{3}) ")?;
    let in_markdown: BTreeSet<String> = heading
        .captures_iter(&markdown)
        .filter_map(|found| found.get(1).map(|id| id.as_str().to_owned()))
        .collect();
    let mut in_json = BTreeSet::new();
    for finding in report["findings"].as_array().ok_or("missing findings")? {
        let id = finding["id"].as_str().ok_or("missing id")?;
        if !in_json.insert(id.to_owned()) {
            problems.push(format!("{id} repeats"));
        }
    }
    if in_json != in_markdown {
        problems.push("Markdown and JSON finding IDs differ".to_owned());
    }
    for local in ["/home/", "/tmp/claude"] {
        if text.contains(local) || markdown.contains(local) {
            problems.push(format!("a machine-local path: {local}"));
        }
    }
    let result = json!({
        "report": "AUD-011-2026-11-26.json",
        "findings": in_json.len(),
        "valid": problems.is_empty(),
        "problems": problems,
    });
    let out = audits.join("AUD-011-evidence/report-validation.json");
    fs::write(&out, serde_json::to_string_pretty(&result)? + "\n")?;
    println!("{result}");
    if result["valid"] == true {
        Ok(())
    } else {
        Err("the report does not validate".into())
    }
}
