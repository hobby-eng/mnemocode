//! The reference of the binding, docs/WASM_API.md: every function and class that a page's
//! WebAssembly file gives, by module, with its TypeScript signature and what its documentation
//! says. `wasm reference` writes it from the declarations that `wasm build` made; `wasm verify`
//! fails where it differs from them, so that it never falls behind the code.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::Failure;

/// The page whose declarations the reference is written from: it takes every module but the probe.
pub(super) const PROFILE: &str = "multi-chain/key-derivation";
/// The reference, from the repository's root.
pub(super) const REFERENCE: &str = "docs/WASM_API.md";
/// Each module a page may take, in the reference's order, and what it is for.
const MODULES: [(&str, &str); 10] = [
    (
        "phrase",
        "Encode a phrase into a backup, read a backup back, and look up seed words.",
    ),
    (
        "wallet",
        "Check that a phrase gives a wallet: a fingerprint, an address or a key.",
    ),
    (
        "coin-bitcoin",
        "The Bitcoin address types and paths that a wallet check takes.",
    ),
    (
        "qr",
        "Write and read QR images, plain or with a hidden record.",
    ),
    (
        "sskr",
        "Split a phrase into Shamir shares, restore it, and rewrite or check a share.",
    ),
    (
        "candidates",
        "Encrypted lists of candidate phrases for the Discovery Scanner.",
    ),
    (
        "recovery",
        "Decode a backup, and search for forgotten words, dates or share codes.",
    ),
    (
        "cards",
        "Printable cards of a backup or of shares, and the sheet for heirs.",
    ),
    (
        "embroidery",
        "Cross-stitch patterns that hide a phrase, and their legends.",
    ),
    (
        "files",
        "Read the backups and shares that a page is given as files or folders.",
    ),
];

/// One member of a class or one function: its signature as declared and its documentation.
struct Item {
    signature: String,
    doc: Vec<String>,
}

/// What the declarations give: each function and each class with its members, by name.
#[derive(Default)]
struct Declared {
    functions: BTreeMap<String, Item>,
    classes: BTreeMap<String, (Vec<String>, Vec<Item>)>,
}

/// The name an exported line declares: `foo` of `export function foo(` or `export class Foo {`.
fn declared_name(line: &str, kind: &str) -> Option<String> {
    let rest = line.strip_prefix(kind)?;
    let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    Some(rest[..end].to_owned())
}

/// The functions and classes of `declarations`, wasm-bindgen's mnemocode.d.ts, before the types
/// of the instance that only the glue reads.
fn declared(declarations: &str) -> Declared {
    let mut found = Declared::default();
    let mut doc: Vec<String> = Vec::new();
    let mut in_doc = false;
    let mut class: Option<String> = None;
    for line in declarations.lines() {
        if line.starts_with("export type InitInput")
            || line.starts_with("export interface InitOutput")
        {
            break;
        }
        let trimmed = line.trim();
        if trimmed == "/**" {
            in_doc = true;
            doc.clear();
            continue;
        }
        if in_doc {
            if trimmed == "*/" {
                in_doc = false;
            } else {
                let text = trimmed.strip_prefix('*').unwrap_or(trimmed);
                doc.push(text.strip_prefix(' ').unwrap_or(text).to_owned());
            }
            continue;
        }
        if let Some(name) = declared_name(line, "export class ") {
            found
                .classes
                .insert(name.clone(), (std::mem::take(&mut doc), Vec::new()));
            class = Some(name);
        } else if let Some(name) = declared_name(line, "export function ") {
            let signature = trimmed.trim_start_matches("export function ").to_owned();
            let item = Item {
                signature,
                doc: std::mem::take(&mut doc),
            };
            found.functions.insert(name, item);
        } else if line == "}" {
            class = None;
        } else if let Some(name) = &class {
            let skipped = [
                "private constructor();",
                "free(): void;",
                "[Symbol.dispose](): void;",
            ];
            if !trimmed.is_empty() && !skipped.contains(&trimmed) {
                let item = Item {
                    signature: trimmed.to_owned(),
                    doc: std::mem::take(&mut doc),
                };
                if let Some((_, members)) = found.classes.get_mut(name) {
                    members.push(item);
                }
            }
        }
    }
    found
}

/// What `doc` says first: the first sentence of its first paragraph, which the reference keeps
/// short; the code's own documentation holds the rest.
fn summary(doc: &[String]) -> String {
    let text = paragraphs(doc);
    let first = text.split("\n\n").next().unwrap_or_default();
    // A sentence ends at a full stop and a space outside code.
    let mut in_code = false;
    let chars: Vec<char> = first.chars().collect();
    for (at, &c) in chars.iter().enumerate() {
        if c == '`' {
            in_code = !in_code;
        } else if c == '.' && !in_code && chars.get(at + 1) == Some(&' ') {
            return chars[..=at].iter().collect();
        }
    }
    first.to_owned()
}

/// `doc` as paragraphs: its lines joined, a blank line between paragraphs.
fn paragraphs(doc: &[String]) -> String {
    let mut text = String::new();
    for line in doc {
        if line.is_empty() {
            text.push_str("\n\n");
        } else {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push(' ');
            }
            text.push_str(line);
        }
    }
    text.trim().to_owned()
}

/// The reference of `declarations` with the modules of `exports` (wasm-profiles.json).
fn reference_of(declarations: &str, exports: &Value) -> Result<String, Failure> {
    let mut found = declared(declarations);
    let mut out = String::from(
        "# WebAssembly API reference\n\n\
         What a page can call in MnemoCode's WebAssembly files, by module, each with its \
         signature and what it does. A refusal is thrown as an error with a read-only `code`. \
         The key-derivation pages take every module, the discovery-scanner page only \
         `candidates`. How a page uses them: [the library guide](LIBRARY.md#browser-modules-and-features).\n\n\
         Written by `cargo xtask wasm reference` from the built files, and checked by \
         `cargo xtask wasm verify`: do not edit it by hand.\n",
    );
    for (module, purpose) in MODULES {
        let names = exports[module]
            .as_array()
            .ok_or_else(|| Failure(format!("wasm-profiles.json: no exports of {module}")))?;
        let _ = write!(out, "\n## {module}\n\n{purpose}\n");
        for name in names.iter().filter_map(Value::as_str) {
            if let Some(item) = found.functions.remove(name) {
                let _ = write!(
                    out,
                    "\n### `{name}`\n\n```ts\nfunction {}\n```\n\n{}\n",
                    item.signature,
                    summary(&item.doc)
                );
            } else if let Some((doc, members)) = found.classes.remove(name) {
                let _ = write!(out, "\n### `{name}`\n\n{}\n", summary(&doc));
                for member in members {
                    let _ = write!(
                        out,
                        "\n```ts\n{}\n```\n\n{}\n",
                        member.signature,
                        summary(&member.doc)
                    );
                }
            } else {
                return Err(Failure(format!(
                    "{PROFILE}: wasm-profiles.json names {name} of {module}, which its declarations do not give"
                )));
            }
        }
    }
    // Every item declared belongs to a module that the reference lists.
    let left: Vec<&String> = found.functions.keys().chain(found.classes.keys()).collect();
    if !left.is_empty() {
        return Err(Failure(format!(
            "{PROFILE}: no module of wasm-profiles.json names {left:?}"
        )));
    }
    Ok(out)
}

/// The reference that the built declarations give.
fn built(root: &Path) -> Result<String, Failure> {
    let path = root.join("dist/wasm").join(PROFILE).join("mnemocode.d.ts");
    let declarations = std::fs::read_to_string(&path)
        .map_err(|error| Failure(format!("{}: {error}", path.display())))?;
    let exports = crate::repository::json(root, "wasm-profiles.json")?["exports"].clone();
    reference_of(&declarations, &exports)
}

/// Writes the reference from the built declarations.
pub(crate) fn write(root: &Path) -> Result<(), Failure> {
    std::fs::write(root.join(REFERENCE), built(root)?)?;
    println!("wasm reference: {REFERENCE} written from {PROFILE}");
    Ok(())
}

/// Where the reference differs from the built declarations, or cannot be made from them: one
/// problem, or none.
pub(super) fn problems(root: &Path) -> Vec<String> {
    let written = std::fs::read_to_string(root.join(REFERENCE)).unwrap_or_default();
    match built(root) {
        Ok(made) if made == written => Vec::new(),
        Ok(_) => vec![format!(
            "{REFERENCE} is not the reference of the files built: run cargo xtask wasm reference"
        )],
        Err(failure) => vec![failure.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A function and a class are read with their documentation, the glue's own members and the
    /// instance's types left out, and listed under their module.
    #[test]
    fn the_declarations_give_each_item_with_its_documentation() {
        let declarations = "/**\n * Writes it.\n *\n * Then more.\n */\nexport class Pen {\n    private constructor();\n    free(): void;\n    [Symbol.dispose](): void;\n    /**\n     * How long it is.\n     */\n    readonly length: number;\n}\n/**\n * Reads it.\n */\nexport function read(text: string): string;\nexport interface InitOutput {\n    readonly memory: WebAssembly.Memory;\n}\n";
        let found = declared(declarations);
        assert_eq!(
            found.functions["read"].signature,
            "read(text: string): string;"
        );
        assert_eq!(paragraphs(&found.functions["read"].doc), "Reads it.");
        let (doc, members) = &found.classes["Pen"];
        assert_eq!(paragraphs(doc), "Writes it.\n\nThen more.");
        assert_eq!(summary(doc), "Writes it.");
        let long = vec!["Reads `a. b` first. Then the rest.".to_owned()];
        assert_eq!(summary(&long), "Reads `a. b` first.");
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].signature, "readonly length: number;");
    }
}
