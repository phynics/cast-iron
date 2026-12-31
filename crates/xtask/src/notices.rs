//! The license notices of the Rust code in the WASM, as one text file of the site.
//!
//! The crates are the normal dependencies of `cast-iron-web` for `wasm32-unknown-unknown`,
//! without proc macros and what only they use: a proc macro runs in the compiler and its code
//! is not in the WASM. Build and dev dependencies are left out for the same reason. The list
//! comes from `cargo tree`, and the license files from the crate sources, so `Cargo.lock`
//! alone decides the text. It has no paths and no times.

use super::{Result, root};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

/// The licenses that may be in the app. All of them allow the compiled code to ship with a copy
/// of their notices. To add one, read it first.
const ALLOWED: [&str; 9] = [
    "0BSD",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "MIT",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
];

/// The checked-in answers for what the crate sources do not hold.
const ANSWERS: &str = "sources/license-answers.json";

const MIT_TERMS: &str = "\
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the \"Software\"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.";

struct Crate {
    name: String,
    version: String,
    /// The `license` expression of its manifest.
    license: Option<String>,
    /// The texts of its license and notice files, in the order of their paths.
    texts: Vec<String>,
}

/// The notices of the app, or why they cannot be made.
pub fn generate() -> Result<String> {
    let answers = fs::read_to_string(root().join(ANSWERS))
        .map_err(|e| format!("cannot read {ANSWERS}: {e}"))?;
    let answers: Value = serde_json::from_str(&answers).map_err(|e| format!("{ANSWERS}: {e}"))?;
    render(&wasm_crates()?, &answers)
}

fn cargo(args: &[&str]) -> Result<String> {
    let output = Command::new("cargo")
        .args(args)
        .current_dir(root())
        .output()
        .map_err(|e| format!("cannot start cargo: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

fn wasm_crates() -> Result<Vec<Crate>> {
    const TARGET: &str = "wasm32-unknown-unknown";
    let tree = cargo(&[
        "tree",
        "--locked",
        "--package",
        "cast-iron-web",
        "--target",
        TARGET,
        "--edges",
        "normal,no-proc-macro",
        "--prefix",
        "none",
        "--format",
        "{p}",
    ])?;
    // Each line is `name vVersion`, then `(*)` or the folder of a workspace crate.
    let wanted: BTreeSet<(&str, &str)> = tree
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?, words.next()?.strip_prefix('v')?))
        })
        .collect();
    let metadata = cargo(&[
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        TARGET,
    ])?;
    let metadata: Value = serde_json::from_str(&metadata).map_err(|e| e.to_string())?;
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata: no packages")?;
    let mut found = Vec::new();
    let mut seen = 0;
    for package in packages {
        let text = |key: &str| package[key].as_str();
        let (Some(name), Some(version)) = (text("name"), text("version")) else {
            return Err("cargo metadata: a package without a name or version".into());
        };
        if !wanted.contains(&(name, version)) {
            continue;
        }
        seen += 1;
        // A crate of this repository has no source; `LICENSE` covers it.
        if package["source"].is_null() {
            continue;
        }
        let folder = text("manifest_path")
            .and_then(|path| Path::new(path).parent())
            .ok_or("cargo metadata: no manifest path")?;
        let mut files = Vec::new();
        license_files(folder, &mut files)?;
        if let Some(file) = text("license_file") {
            files.push(folder.join(file));
        }
        files.sort();
        files.dedup();
        let texts = files
            .iter()
            .map(|path| {
                fs::read_to_string(path)
                    .map_err(|e| format!("{name} {version}: cannot read a license file: {e}"))
            })
            .collect::<Result<_>>()?;
        found.push(Crate {
            name: name.into(),
            version: version.into(),
            license: text("license").map(Into::into),
            texts,
        });
    }
    if seen != wanted.len() {
        return Err(format!(
            "cargo tree names {} crates, but cargo metadata has only {seen} of them",
            wanted.len()
        ));
    }
    Ok(found)
}

/// Some crates hold a license of their data in a subfolder, so the search is not only the top.
fn license_files(folder: &Path, found: &mut Vec<std::path::PathBuf>) -> Result {
    for item in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            license_files(&path, found)?;
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.to_ascii_uppercase();
        let named = ["LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"]
            .iter()
            .any(|start| name.starts_with(start));
        if named && !name.ends_with(".RS") {
            found.push(path);
        }
    }
    Ok(())
}

/// True when the SPDX expression lets the crate ship under licenses that all pass `ok`:
/// one side of `OR` (also written `/`), both sides of `AND`.
fn satisfied(expression: &str, ok: &dyn Fn(&str) -> bool) -> Result<bool> {
    let spaced = expression
        .replace('/', " OR ")
        .replace('(', " ( ")
        .replace(')', " ) ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    let value = any_of(&words, &mut at, ok);
    match value {
        Some(value) if at == words.len() => Ok(value),
        _ => Err(format!("cannot read the license expression {expression:?}")),
    }
}

fn any_of(words: &[&str], at: &mut usize, ok: &dyn Fn(&str) -> bool) -> Option<bool> {
    let mut value = all_of(words, at, ok)?;
    while words.get(*at) == Some(&"OR") {
        *at += 1;
        value |= all_of(words, at, ok)?;
    }
    Some(value)
}

fn all_of(words: &[&str], at: &mut usize, ok: &dyn Fn(&str) -> bool) -> Option<bool> {
    let mut value = one(words, at, ok)?;
    while words.get(*at) == Some(&"AND") {
        *at += 1;
        value &= one(words, at, ok)?;
    }
    Some(value)
}

fn one(words: &[&str], at: &mut usize, ok: &dyn Fn(&str) -> bool) -> Option<bool> {
    let word = *words.get(*at)?;
    *at += 1;
    match word {
        "(" => {
            let value = any_of(words, at, ok)?;
            (words.get(*at) == Some(&")")).then(|| {
                *at += 1;
                value
            })
        }
        ")" | "OR" | "AND" | "WITH" => None,
        // No exception is on the list, so a license with one does not pass.
        _ if words.get(*at) == Some(&"WITH") => {
            *at += 2;
            (*at <= words.len()).then_some(false)
        }
        _ => Some(ok(word)),
    }
}

/// The texts of an answer: a license that the crate offers, with the copyright lines of the answer.
///
/// An answer with `authors` is for a crate whose sources have no copyright line. Its texts are a
/// statement of what upstream publishes, and the license. The license is MIT, or the `used_under`
/// license of the answer with its text from the file `license_text`.
fn answer_texts(answer: &Value, what: &str) -> Result<Vec<String>> {
    // A key of another form is an error, so that no copyright line is dropped in silence.
    let names = |key: &str| -> Result<Option<Vec<&str>>> {
        let Some(value) = answer.get(key) else {
            return Ok(None);
        };
        let names: Option<Vec<&str>> = value
            .as_array()
            .and_then(|list| list.iter().map(Value::as_str).collect());
        match names {
            Some(names) => Ok(Some(names)),
            None => Err(format!(
                "{ANSWERS}: `{key}` for {what} must be a list of texts"
            )),
        }
    };
    let declared = answer["declared"].as_str().unwrap_or_default();
    let used = answer["used_under"].as_str().unwrap_or("MIT");
    if !satisfied(declared, &|license| license == used)? {
        return Err(format!(
            "{ANSWERS}: the answer for {what} must be for a license that offers {used}, not {declared:?}"
        ));
    }
    let license = match answer["license_text"].as_str() {
        Some(path) => Some(tidy(
            &fs::read_to_string(root().join(path))
                .map_err(|e| format!("cannot read {path}: {e}"))?,
        )),
        None if used == "MIT" => None,
        None => return Err(format!("{ANSWERS}: no license_text for {what}")),
    };
    match (names("copyright")?, names("authors")?) {
        (Some(lines), None) if !lines.is_empty() && license.is_none() => Ok(vec![format!(
            "MIT License\n\n{}\n\n{MIT_TERMS}",
            lines.join("\n")
        )]),
        (None, Some(authors)) => {
            let authors = if authors.is_empty() {
                "The package names no authors.".to_string()
            } else {
                format!("The package names these authors: {}.", authors.join(", "))
            };
            Ok(vec![
                format!(
                    "{what} declares the license {declared}. Its sources have no copyright line.\n\
                     {authors}\n\
                     Cast Iron uses it under the {used} license, whose text is in this file."
                ),
                license.unwrap_or_else(|| format!("MIT License\n\n{MIT_TERMS}")),
            ])
        }
        _ => Err(format!(
            "{ANSWERS}: the answer for {what} needs either copyright lines or authors"
        )),
    }
}

/// Line ends and spaces at the end of a line do not make two texts different.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_string()
}

fn render(crates: &[Crate], answers: &Value) -> Result<String> {
    let mut answered: BTreeMap<&str, &Value> = BTreeMap::new();
    for answer in answers["without_license_file"]
        .as_array()
        .into_iter()
        .flatten()
    {
        for name in answer["crates"].as_array().into_iter().flatten() {
            let name = name.as_str().unwrap_or_default();
            answered.insert(name, answer);
        }
    }
    let mut crates: Vec<&Crate> = crates.iter().collect();
    crates.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));

    let mut problems = Vec::new();
    let mut list = String::new();
    // Text without its spacing, to the text as printed and the crates under it.
    let mut groups: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let mut used = BTreeSet::new();
    let mut add = |user: &str, text: String| {
        let key = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let group = groups.entry(key).or_insert_with(|| (text, Vec::new()));
        if group.1.last().map(String::as_str) != Some(user) {
            group.1.push(user.to_string());
        }
    };
    for item in &crates {
        let label = format!("{} {}", item.name, item.version);
        let Some(license) = item.license.as_deref() else {
            problems.push(format!(
                "{label} declares no `license`; read its license file, then change the dependency or \
                 the rule in crates/xtask/src/notices.rs"
            ));
            continue;
        };
        if !satisfied(license, &|one| ALLOWED.contains(&one))? {
            problems.push(format!(
                "{label} is under {license:?}, which is not on the allowed list; change the \
                 dependency, or read the license and add it to ALLOWED in crates/xtask/src/notices.rs"
            ));
        }
        list.push_str(&format!("{label}: {license}\n"));
        if !item.texts.is_empty() {
            for text in &item.texts {
                add(&label, tidy(text));
            }
            continue;
        }
        match answered.get(item.name.as_str()) {
            Some(answer) if answer["declared"].as_str() == Some(license) => {
                used.insert(item.name.as_str());
                for text in answer_texts(answer, &item.name)? {
                    add(&label, text);
                }
            }
            _ => problems.push(format!(
                "{label} ({license}) has no license file in its package; add its declared \
                 license, and its copyright line or its authors, to {ANSWERS}"
            )),
        }
    }
    for name in answered.keys().filter(|name| !used.contains(*name)) {
        problems.push(format!(
            "{ANSWERS} answers for {name}, which is not in the app or now has a license file or \
             another license; correct or remove the entry"
        ));
    }
    let library = "Rust standard library";
    for text in answer_texts(&answers["standard_library"], library)? {
        add(library, text);
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }

    let mut out = format!(
        "Cast Iron: license notices of the Rust code in the app\n\n\
         The app holds compiled code of the Rust standard library and of the crates below.\n\
         Each crate is used under a license that it offers. The license texts are after the\n\
         list. Where a crate publishes no copyright line, the text there says so. Cast Iron's\n\
         own code is under the MIT license.\n\n\
         {list}"
    );
    let mut groups: Vec<(Vec<String>, String)> = groups
        .into_values()
        .map(|(text, users)| (users, text))
        .collect();
    groups.sort();
    for (users, text) in groups {
        let rule = "=".repeat(72);
        out.push_str(&format!(
            "\n{rule}\nFor: {}\n{rule}\n\n{text}\n",
            users.join(", ")
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn allowed(expression: &str) -> bool {
        satisfied(expression, &|one| ALLOWED.contains(&one)).unwrap()
    }

    fn item(name: &str, license: &str, texts: &[&str]) -> Crate {
        Crate {
            name: name.into(),
            version: "1.0.0".into(),
            license: Some(license.into()),
            texts: texts.iter().map(|text| text.to_string()).collect(),
        }
    }

    fn answers(crates: &[&str]) -> Value {
        let without: Vec<Value> = if crates.is_empty() {
            Vec::new()
        } else {
            vec![json!({"declared": "MIT", "copyright": ["Copyright Ann"], "crates": crates})]
        };
        json!({
            "without_license_file": without,
            "standard_library": {"declared": "MIT OR Apache-2.0", "copyright": ["Copyright Rust"]},
        })
    }

    #[test]
    fn a_license_expression_needs_one_side_of_or_and_both_sides_of_and() {
        for good in [
            "MIT",
            "GPL-3.0 OR MIT",
            "MIT/Apache-2.0",
            "Unlicense/GPL-2.0",
            "(MIT OR GPL-3.0) AND Unicode-3.0",
            "GPL-3.0 AND MIT OR Zlib",
        ] {
            assert!(allowed(good), "{good}");
        }
        for bad in [
            "GPL-3.0",
            "MIT AND GPL-3.0",
            "(MIT OR Apache-2.0) AND MPL-2.0",
            "Apache-2.0 WITH LLVM-exception",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
        for broken in ["", "MIT OR", "(MIT", "MIT Apache-2.0"] {
            assert!(satisfied(broken, &|_| true).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn a_license_that_is_not_allowed_names_the_crate() {
        let error = render(&[item("bad", "GPL-3.0", &["text"])], &answers(&[])).unwrap_err();
        assert!(
            error.contains("bad 1.0.0") && error.contains("GPL-3.0"),
            "{error}"
        );
    }

    #[test]
    fn equal_texts_are_printed_once_with_every_crate() {
        let crates = [
            item("b", "MIT", &["Same  text\r\nline \n"]),
            item("a", "MIT", &["\nSame text\nline", "Other"]),
        ];
        let out = render(&crates, &answers(&[])).unwrap();
        assert_eq!(out.matches("Same").count(), 1, "{out}");
        assert!(out.contains("For: a 1.0.0, b 1.0.0\n"), "{out}");
        let turned = [
            item("a", "MIT", &["\nSame text\nline", "Other"]),
            item("b", "MIT", &["Same  text\r\nline \n"]),
        ];
        assert_eq!(out, render(&turned, &answers(&[])).unwrap());
    }

    #[test]
    fn a_crate_without_a_license_file_needs_an_answer() {
        let crates = [item("bare", "MIT", &[])];
        let error = render(&crates, &answers(&[])).unwrap_err();
        assert!(error.contains("bare 1.0.0"), "{error}");
        let out = render(&crates, &answers(&["bare"])).unwrap();
        assert!(out.contains("Copyright Ann") && out.contains("Permission is hereby granted"));
        // An answer for another license, or for a crate that needs none, does not stay.
        let other = [item("bare", "MIT OR Apache-2.0", &[])];
        assert!(render(&other, &answers(&["bare"])).is_err());
        let full = [item("bare", "MIT", &["text"])];
        assert!(render(&full, &answers(&["bare"])).is_err());
    }

    #[test]
    fn a_crate_without_a_copyright_line_gets_a_statement_and_the_license() {
        let render_with = |answer: Value, declared: &str| {
            let answers = json!({
                "without_license_file": [answer],
                "standard_library": {"declared": "MIT", "copyright": ["Copyright Rust"]},
            });
            render(&[item("bare", declared, &[])], &answers)
        };
        let named = json!({"declared": "MIT", "authors": ["Ann", "Bob"], "crates": ["bare"]});
        let out = render_with(named, "MIT").unwrap();
        assert!(out.contains("bare declares the license MIT. Its sources have no copyright line."));
        assert!(out.contains("names these authors: Ann, Bob."), "{out}");
        assert!(
            out.contains("MIT License\n\nPermission is hereby granted"),
            "{out}"
        );
        let nobody = json!({"declared": "MIT", "authors": [], "crates": ["bare"]});
        assert!(
            render_with(nobody, "MIT")
                .unwrap()
                .contains("names no authors")
        );

        let both = "MIT OR Apache-2.0";
        let other = json!({
            "declared": both, "used_under": "Apache-2.0", "authors": ["Ann"], "crates": ["bare"],
            "license_text": "LICENSE",
        });
        let out = render_with(other, both).unwrap();
        assert!(
            out.contains("uses it under the Apache-2.0 license"),
            "{out}"
        );
        for bad in [
            json!({"declared": both, "used_under": "Apache-2.0", "authors": [], "crates": ["bare"]}),
            json!({"declared": both, "used_under": "Zlib", "authors": [], "crates": ["bare"]}),
            json!({"declared": both, "crates": ["bare"]}),
            json!({"declared": both, "authors": [], "copyright": ["C"], "crates": ["bare"]}),
            json!({"declared": both, "authors": [], "copyright": "C", "crates": ["bare"]}),
            json!({"declared": both, "authors": ["Ann", 1], "crates": ["bare"]}),
        ] {
            assert!(render_with(bad.clone(), both).is_err(), "{bad}");
        }
    }
}
