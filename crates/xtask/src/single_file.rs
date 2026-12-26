//! Packs a finished build and its library into one HTML file that opens from disk (#1052).
//! It is published as Prepared Cast Iron (#1198), with a wordmark and an icon of its own in
//! `web/prepared/`.
//!
//! The page holds everything as text: the style and the script inline, and the WASM and each stored
//! library file as base64 in a data block (`<script type="application/octet-stream">`), which the
//! browser keeps and never runs. `crates/web/js/embedded.js` reads the blocks. The policy of the
//! page allows only the two styles and the one script, by hash, and no connection at all.

use crate::{Result, list_files, read_manifest, stylesheet};
use base64::{Engine, engine::general_purpose::STANDARD};
use regex::{Captures, Regex};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The app starts from the bytes in the page. The rest of the glue is above this in the script.
const BOOT: &str = "await __wbg_init({ module_or_path: embeddedBytes(\"app.wasm\") });\n";

/// The page of the build in `dist` with the library in `content` and the look in `web/prepared`.
pub(crate) fn pack(dist: &Path, content: &Path, web: &Path) -> Result<String> {
    let read = |path: &Path| fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let text = |path: &Path| {
        String::from_utf8(read(path)?).map_err(|_| format!("{} is not UTF-8", path.display()))
    };
    let only = |ending: &str| -> Result<std::path::PathBuf> {
        let mut found: Vec<_> = fs::read_dir(dist)
            .map_err(|e| format!("{}: {e}", dist.display()))?
            .filter_map(|item| Some(item.ok()?.path()))
            .filter(|path| path.to_string_lossy().ends_with(ending) && !path.ends_with("sw.js"))
            .collect();
        match (found.pop(), found.is_empty()) {
            (Some(path), true) => Ok(path),
            _ => Err(format!("expected one *{ending} in {}", dist.display())),
        }
    };

    let mut snippets = BTreeMap::new();
    let mut paths = Vec::new();
    list_files(&dist.join("snippets"), &mut paths)?;
    for path in paths {
        let name = path.strip_prefix(dist).map_err(|e| e.to_string())?;
        snippets.insert(format!("./{}", name.display()), text(&path)?);
    }
    let script = one_script(&text(&only(".js")?)?, &snippets)? + BOOT;
    let look = stylesheet::strip(&text(&web.join("prepared/prepared.css"))?)?;
    let style = format!("{}\n{look}", text(&only(".css")?)?);
    let style = inline_images(&style, |path| read(&web.join(path)))?;

    let manifest = read_manifest(content)?;
    let mut blocks = String::new();
    let mut block = |id: &str, bytes: &[u8]| {
        blocks.push_str(&format!(
            "<script type=\"application/octet-stream\" id=\"{id}\" data-embedded>{}</script>\n",
            STANDARD.encode(bytes)
        ));
    };
    block("app.wasm", &read(&only("_bg.wasm")?)?);
    for shell in [
        cast_iron_schema::APP_NOTES_FILE,
        cast_iron_schema::CRATE_LICENSES_FILE,
    ] {
        block(shell, &read(&dist.join(shell))?);
    }
    block(
        "content/manifest.json",
        &read(&content.join("manifest.json"))?,
    );
    for file in &manifest.files {
        block(
            &format!("content/{}", file.path),
            &read(&content.join(&file.path))?,
        );
    }

    let page = page(
        &text(&dist.join("index.html"))?,
        [
            &read(&web.join("prepared/icon-192.png"))?,
            &read(&web.join("prepared/icon.svg"))?,
        ],
        &style,
        &script,
        &blocks,
    )?;
    println!(
        "single file: {} bytes ({} library files, app {} bytes of script and style)",
        page.len(),
        manifest.files.len(),
        script.len() + style.len()
    );
    Ok(page)
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

/// The glue of wasm-bindgen and the snippets that it imports, as one script without an import. A
/// page from disk cannot import a module: each file is an origin of its own.
fn one_script(glue: &str, snippets: &BTreeMap<String, String>) -> Result<String> {
    let mut out = String::new();
    let mut names = BTreeMap::new();
    for (at, (path, code)) in snippets.iter().enumerate() {
        let exports: Vec<&str> = regex(r"(?m)^export (?:async )?function (\w+)")
            .captures_iter(code)
            .map(|found| found.get(1).expect("the pattern has a name").as_str())
            .collect();
        let body = regex(r"(?m)^export ((?:async )?function )").replace_all(code, "$1");
        no_module_syntax(path, &body)?;
        out.push_str(&format!(
            "const snippet{at} = (() => {{\n{body}\nreturn {{ {} }};\n}})();\n",
            exports.join(", ")
        ));
        names.insert(path.as_str(), format!("snippet{at}"));
        if exports.contains(&"embeddedBytes") {
            out.push_str(&format!("const {{ embeddedBytes }} = snippet{at};\n"));
        }
    }
    if !out.contains("const { embeddedBytes }") {
        return Err("the build has no embedded.js: it needs the feature `single-file`".into());
    }

    let mut unknown = None;
    let import = regex(r#"(?m)^import (?:\{(.*?)\}|\* as (\w+)) from ['"]([^'"]+)['"];?$"#);
    let glue = import.replace_all(glue, |found: &Captures| {
        let Some(snippet) = names.get(&found[3]) else {
            unknown = Some(found[3].to_string());
            return String::new();
        };
        match (found.get(1), found.get(2)) {
            (Some(list), _) => format!(
                "const {{{}}} = {snippet};",
                list.as_str().replace(" as ", ": ")
            ),
            (_, name) => format!("const {} = {snippet};", name.map_or("_", |n| n.as_str())),
        }
    });
    if let Some(path) = unknown {
        return Err(format!("the glue imports {path}, which is not a snippet"));
    }
    let glue = regex(r"(?m)^export (class |function |async function )").replace_all(&glue, "$1");
    let glue = regex(r"(?m)^export \{.*\};?$").replace_all(&glue, "");
    no_module_syntax("the glue", &glue)?;
    out.push_str(&glue);
    out.push('\n');
    Ok(out)
}

/// Fails when a line still imports or exports: wasm-bindgen then writes something new.
fn no_module_syntax(name: &str, code: &str) -> Result {
    match code
        .lines()
        .find(|line| line.starts_with("import ") || line.starts_with("export "))
    {
        Some(line) => Err(format!(
            "{name}: cannot put this line in one script: {line}"
        )),
        None => Ok(()),
    }
}

/// `css` with each image of `icons/` and `prepared/` as a data address.
fn inline_images(css: &str, read: impl Fn(&str) -> Result<Vec<u8>>) -> Result<String> {
    let mut failed = None;
    let css = regex(r#"url\("((?:icons|prepared)/[^"?]+\.svg)[^"]*"\)"#).replace_all(
        css,
        |found: &Captures| match read(&found[1]) {
            Ok(bytes) => format!("url(\"{}\")", svg(&bytes)),
            Err(error) => {
                failed = Some(error);
                String::new()
            }
        },
    );
    if let Some(error) = failed {
        return Err(error);
    }
    if let Some(left) = regex(r#"url\(["']?[^"')]*"#)
        .find_iter(&css)
        .find(|found| !found.as_str().contains("data:"))
    {
        return Err(format!("the stylesheet loads {}", left.as_str()));
    }
    Ok(css.into_owned())
}

fn svg(bytes: &[u8]) -> String {
    format!("data:image/svg+xml;base64,{}", STANDARD.encode(bytes))
}

/// The page: `index` of the build without its links, its base and its policy, with the parts in
/// their place, and with a name and an icon (PNG, SVG) of its own. The script comes before the
/// blocks, so that a file that was cut off can say so.
fn page(index: &str, icon: [&[u8]; 2], style: &str, script: &str, blocks: &str) -> Result<String> {
    for (name, code) in [("script", script), ("style", style)] {
        let lower = code.to_ascii_lowercase();
        if lower.contains(&format!("</{name}")) || lower.contains("<!--") || code.contains('\r') {
            return Err(format!("the {name} holds text that would end or change it"));
        }
    }
    let html = regex(r"(?s)<script[ >].*?</script>").replace_all(index, "");
    let html = regex(r"\s*<(?:link|base)\b[^>]*>").replace_all(&html, "");
    let title = "<title>Cast Iron</title>";
    if !html.contains(title) {
        return Err(format!("index.html has no {title}"));
    }
    let html = html.replace(title, "<title>Prepared Cast Iron</title>");
    let first_paint = regex(r"(?s)<style>(.*?)</style>")
        .captures(&html)
        .ok_or("index.html has no first-paint style")?[1]
        .to_string();
    let hash = |code: &str| {
        format!(
            "'sha256-{}'",
            STANDARD.encode(Sha256::digest(code.as_bytes()))
        )
    };
    let policy = format!(
        "default-src 'none'; script-src 'wasm-unsafe-eval' {}; style-src {} {}; img-src data:; base-uri 'none'; form-action 'none'",
        hash(script),
        hash(&first_paint),
        hash(style)
    );
    let old_policy = regex(r#"(http-equiv="Content-Security-Policy" content=")[^"]*"#);
    if !old_policy.is_match(&html) {
        return Err("index.html has no Content-Security-Policy".into());
    }
    let html = old_policy.replace(&html, |found: &Captures| format!("{}{policy}", &found[1]));
    let (head, body) = html
        .split_once("</head>")
        .ok_or("index.html has no </head>")?;
    let (body, end) = body
        .split_once("</body>")
        .ok_or("index.html has no </body>")?;
    Ok(format!(
        "{}\n<link rel=\"icon\" type=\"image/png\" sizes=\"192x192\" href=\"data:image/png;base64,{}\">\n<link rel=\"icon\" type=\"image/svg+xml\" sizes=\"any\" href=\"{}\">\n<style>{style}</style>\n</head>{body}<script type=\"module\">{script}</script>\n{blocks}</body>{end}",
        head.trim_end(),
        STANDARD.encode(icon[0]),
        svg(icon[1])
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippets() -> BTreeMap<String, String> {
        let bridge = "let kept = 1;\nexport function one() { return kept; }\nexport async function two() {}\n";
        let embedded = "export function embeddedBytes(path) {}\n";
        [("./s/bridge.js", bridge), ("./s/embedded.js", embedded)]
            .map(|(path, code)| (path.to_string(), code.to_string()))
            .into()
    }

    #[test]
    fn the_glue_and_its_snippets_become_one_script() {
        let glue = "import { one, two as other } from './s/bridge.js';\nimport * as import1 from \"./s/bridge.js\"\n\nexport class A {}\nconst keys = { \"./s/bridge.js\": import1 };\nexport { initSync, __wbg_init as default };\n";
        let script = one_script(glue, &snippets()).unwrap();
        assert!(script.contains("const { one, two: other } = snippet0;"));
        assert!(script.contains("const import1 = snippet0;"));
        assert!(script.contains("return { one, two };"));
        assert!(script.contains("\nclass A {}"));
        assert!(!script.contains("export "), "{script}");
    }

    #[test]
    fn an_import_that_the_packer_does_not_know_is_an_error() {
        for line in [
            "import x from './s/bridge.js';",
            "import { a } from './other.js';",
            "export default 1;",
        ] {
            assert!(one_script(line, &snippets()).is_err(), "{line}");
        }
        assert!(one_script("", &BTreeMap::new()).is_err(), "no embedded.js");
    }

    #[test]
    fn the_page_loads_nothing() {
        let index = "<!doctype html>\n<html><head>\n<title>Cast Iron</title>\n<base href=\"./\"/>\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'\" />\n<link rel=\"manifest\" href=\"m\" />\n<style>a{}</style>\n<script type=\"module\">import x from './x.js';</script>\n</head><body><p>Loading</p></body></html>";
        let page = page(
            index,
            [b"PNG", b"<svg/>"],
            "b{}",
            "run();",
            "<script>data</script>\n",
        )
        .unwrap();
        assert!(page.contains("<title>Prepared Cast Iron</title>"));
        assert!(page.contains("data:image/png;base64,UE5H"));
        assert!(!page.contains("<base") && !page.contains("manifest") && !page.contains("x.js"));
        assert!(!page.contains("'self'"));
        let hash = STANDARD.encode(Sha256::digest("run();"));
        assert!(page.contains(&format!("script-src 'wasm-unsafe-eval' 'sha256-{hash}';")));
        assert!(page.contains(
            "<p>Loading</p><script type=\"module\">run();</script>\n<script>data</script>"
        ));
        assert!(super::page(index, [b"", b""], "b{}", "'</script>'", "").is_err());
    }

    #[test]
    fn the_word_above_the_wordmark_has_a_line_for_older_browsers() {
        let css = stylesheet::strip(include_str!("../../../web/prepared/prepared.css")).unwrap();
        assert!(css.contains("content: \"Prepared\";\ncontent: \"Prepared\" / \"\";\n"));
    }

    #[test]
    fn the_stylesheet_carries_its_images() {
        let read = |path: &str| {
            assert_eq!(path, "icons/a.svg");
            Ok(b"<svg/>".to_vec())
        };
        let css = inline_images("a{mask: url(\"icons/a.svg?v=1\") left}", read).unwrap();
        assert_eq!(
            css,
            "a{mask: url(\"data:image/svg+xml;base64,PHN2Zy8+\") left}"
        );
        assert!(inline_images("a{mask: url(b.png)}", read).is_err());
    }
}
