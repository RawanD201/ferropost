//! Every message the server translates has a text in each language of the
//! console, with the same placeholders. Reads the sources; needs no database.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use md5::{Digest, Md5};

const LANGUAGES: [&str; 7] = ["en", "zh", "ja", "de", "pt", "tr", "vi"];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("source directory") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// The string literal `code` starts with, unescaped.
fn literal(code: &str) -> Option<String> {
    let mut chars = code.strip_prefix('"')?.chars().peekable();
    let mut text = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                '\n' => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                'n' => text.push('\n'),
                other => text.push(other),
            },
            c => text.push(c),
        }
    }
    None
}

/// The messages of one file: a literal right after `tr(` or after the
/// language argument, also of helpers around `tr`, or a constant there.
fn messages(code: &str) -> Vec<String> {
    let mut found = Vec::new();
    for marker in ["tr(", "lang,"] {
        for (at, _) in code.match_indices(marker) {
            let part_of_a_name = code[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            if part_of_a_name {
                continue;
            }
            let argument = code[at + marker.len()..].trim_start();
            if let Some(text) = literal(argument) {
                found.push(text);
                continue;
            }
            let name: String = argument
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || *c == '_')
                .collect();
            if name.is_empty() {
                continue;
            }
            let constant = format!("const {name}: &str =");
            if let Some((_, value)) = code.split_once(constant.as_str()) {
                found.extend(literal(value.trim_start()));
            }
        }
    }
    found
}

#[test]
fn every_message_is_translated() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory");
    let languages = crates.join("../../core/languages");
    let packs: Vec<(&str, HashMap<String, String>)> = LANGUAGES
        .iter()
        .map(|lang| {
            let raw = std::fs::read_to_string(languages.join(lang).join("server.json"))
                .expect("language pack");
            (*lang, serde_json::from_str(&raw).expect("JSON object"))
        })
        .collect();

    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).expect("crates") {
        let src = entry.expect("entry").path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    let mut all: BTreeMap<String, PathBuf> = BTreeMap::new();
    for file in files {
        let code = std::fs::read_to_string(&file).expect("source");
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        for message in messages(code) {
            all.entry(message).or_insert_with(|| file.clone());
        }
    }
    assert!(all.len() > 200, "only {} messages found", all.len());

    let mut problems = Vec::new();
    for (message, file) in &all {
        let key = hex::encode(Md5::digest(message.as_bytes()));
        for (lang, pack) in &packs {
            match pack.get(&key) {
                None => problems.push(format!(
                    "{lang}: no text for \"{key}\": {message:?} ({})",
                    file.display()
                )),
                Some(text) if text.matches("{}").count() != message.matches("{}").count() => {
                    problems.push(format!("{lang}: other placeholders in {text:?}"));
                }
                Some(_) => {}
            }
        }
    }
    assert!(
        problems.is_empty(),
        "add these to core/languages/<language>/server.json:\n{}",
        problems.join("\n")
    );
}
