//! The exports of the browser binding (AUD-017-SEC005): each `pub` function or method under
//! `#[wasm_bindgen]` either calls `after_secret`, whose every call the probe must reach (`cargo
//! xtask wasm verify`), or is named in module-map.json's `unscrubbedExports` as one that runs no
//! library code on a secret: it gives back a value made before, or reads or makes public data. A
//! new export that reads a secret without the scrub then stops the gate, as one listed that scrubs.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ExprCall, ImplItem, ItemFn, ItemImpl, Type, Visibility};

use super::Problems;
use super::layers::names;
use crate::Failure;
use crate::repository::read;

/// The binding's own files, the probe's left out: it is the scan, not an export of a page.
const SOURCE: &str = "crates/mnemocode-wasm/src/";

fn exported(attributes: &[Attribute]) -> bool {
    attributes
        .iter()
        .any(|attribute| attribute.path().is_ident("wasm_bindgen"))
}

/// Whether a body calls `after_secret`.
#[derive(Default)]
struct Scrubbed(bool);

impl Visit<'_> for Scrubbed {
    fn visit_expr_call(&mut self, call: &ExprCall) {
        if let Expr::Path(path) = &*call.func
            && path
                .path
                .segments
                .last()
                .is_some_and(|segment| segment.ident == "after_secret")
        {
            self.0 = true;
        }
        visit::visit_expr_call(self, call);
    }
}

fn scrubbed(block: &syn::Block) -> bool {
    let mut found = Scrubbed::default();
    found.visit_block(block);
    found.0
}

/// Each export of a file: its name as a page calls it (`Type.method` or `function`), its line,
/// and whether it calls `after_secret`.
#[derive(Default)]
struct Exports(Vec<(String, usize, bool)>);

impl Visit<'_> for Exports {
    fn visit_item_fn(&mut self, item: &ItemFn) {
        if exported(&item.attrs) && matches!(item.vis, Visibility::Public(_)) {
            let line = item.sig.ident.span().start().line;
            self.0
                .push((item.sig.ident.to_string(), line, scrubbed(&item.block)));
        }
        visit::visit_item_fn(self, item);
    }

    fn visit_item_impl(&mut self, item: &ItemImpl) {
        let owner = match &*item.self_ty {
            Type::Path(path) => path
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string()),
            _ => None,
        };
        if let Some(owner) = owner.filter(|_| exported(&item.attrs)) {
            for inner in &item.items {
                if let ImplItem::Fn(method) = inner
                    && matches!(method.vis, Visibility::Public(_))
                {
                    let line = method.sig.ident.span().start().line;
                    let name = format!("{owner}.{}", method.sig.ident);
                    self.0.push((name, line, scrubbed(&method.block)));
                }
            }
        }
        visit::visit_item_impl(self, item);
    }
}

/// The exports of `text`, by name, with their line and whether they scrub.
fn exports_of(text: &str) -> Result<Vec<(String, usize, bool)>, String> {
    let file = syn::parse_file(text).map_err(|error| error.to_string())?;
    let mut found = Exports::default();
    found.visit_file(&file);
    Ok(found.0)
}

/// What is wrong with `exports` (path, line, name, scrubbed) against the `unscrubbed` list.
fn misclassified(
    exports: &[(String, usize, String, bool)],
    unscrubbed: &[String],
) -> Vec<(String, usize, String)> {
    let mut found = Vec::new();
    let mut seen = BTreeMap::new();
    for (path, line, name, scrub) in exports {
        seen.insert(name.as_str(), *scrub);
        let listed = unscrubbed.contains(name);
        if !scrub && !listed {
            let message = format!("{name}: calls no after_secret and is not in unscrubbedExports");
            found.push((path.clone(), *line, message));
        }
        if *scrub && listed {
            let message = format!("{name}: in unscrubbedExports, yet calls after_secret");
            found.push((path.clone(), *line, message));
        }
    }
    for name in unscrubbed {
        if !seen.contains_key(name.as_str()) {
            let message =
                format!("unscrubbedExports names {name}, which the binding does not export");
            found.push(("module-map.json".to_owned(), 1, message));
        }
    }
    found
}

pub(super) fn check(
    problems: &mut Problems,
    root: &Path,
    files: &[String],
    map: &Value,
) -> Result<(), Failure> {
    let unscrubbed = names(map["crates"]["mnemocode-wasm"].get("unscrubbedExports"));
    let mut exports = Vec::new();
    for path in files.iter().filter(|path| {
        path.starts_with(SOURCE)
            && path.ends_with(".rs")
            && !path.starts_with(&format!("{SOURCE}probe"))
    }) {
        let found =
            exports_of(&read(root, path)?).map_err(|error| Failure(format!("{path}: {error}")))?;
        for (name, line, scrub) in found {
            exports.push((path.clone(), line, name, scrub));
        }
    }
    for (path, line, message) in misclassified(&exports, &unscrubbed) {
        problems.report(&path, line, "CORE-24", &message);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An export that reads a secret without the scrub is caught, as is a listed one that scrubs
    /// and a name listed that is not exported.
    #[test]
    fn each_export_scrubs_or_is_listed_as_reading_no_secret() {
        let text = "#[wasm_bindgen]\npub fn limit() -> u32 { 1 }\n\
                    #[wasm_bindgen]\nimpl File {\n\
                    pub fn codes(&self) -> String { after_secret(|| self.read()) }\n\
                    pub fn kind(&self) -> String { self.read() }\n\
                    fn helper(&self) {}\n}\n\
                    pub fn not_exported() {}\n";
        let found = exports_of(text).unwrap();
        let names: Vec<(&str, bool)> = found
            .iter()
            .map(|(name, _, scrub)| (name.as_str(), *scrub))
            .collect();
        assert_eq!(
            names,
            [("limit", false), ("File.codes", true), ("File.kind", false)]
        );
        let exports: Vec<(String, usize, String, bool)> = found
            .into_iter()
            .map(|(name, line, scrub)| ("lib.rs".to_owned(), line, name, scrub))
            .collect();
        let public = ["limit".to_owned(), "File.kind".to_owned()];
        assert!(misclassified(&exports, &public).is_empty());
        assert_eq!(misclassified(&exports, &public[..1]).len(), 1);
        let wrong = [
            "limit".to_owned(),
            "File.kind".to_owned(),
            "File.codes".to_owned(),
            "gone".to_owned(),
        ];
        assert_eq!(misclassified(&exports, &wrong).len(), 2);
    }
}
