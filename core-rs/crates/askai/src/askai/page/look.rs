//! How a page looks: the colours and fonts of its styles.

use std::collections::HashMap;

use ferropost_domain::askai::is_color;
use reqwest::Url;
use scraper::Html;

use super::{absolute, collapse, selector};

const MAX_COLORS: usize = 12;
const MAX_FONTS: usize = 6;

/// `#abc` and `#aabbcc` as lower-case `#aabbcc`.
pub(in crate::askai) fn normalize_color(raw: &str) -> Option<String> {
    let hex = raw.strip_prefix('#')?.to_ascii_lowercase();
    match hex.len() {
        3 => Some(format!(
            "#{}",
            hex.chars().flat_map(|c| [c, c]).collect::<String>()
        )),
        6 => Some(format!("#{hex}")),
        _ => None,
    }
    .filter(|c| is_color(c))
}

fn rgb(color: &str) -> (u8, u8, u8) {
    let v = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Whether a colour is a colour, not a grey.
pub(in crate::askai) fn is_vivid(color: &str) -> bool {
    let (r, g, b) = rgb(color);
    r.max(g).max(b) - r.min(g).min(b) > 40
}

pub(in crate::askai) fn is_dark(color: &str) -> bool {
    let (r, g, b) = rgb(color);
    u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 < 80_000
}

/// The styles written in the page itself.
pub(super) fn css(doc: &Html) -> String {
    let mut css = String::new();
    for style in doc.select(&selector("style")) {
        css.extend(style.text());
        css.push('\n');
    }
    for styled in doc.select(&selector("[style]")) {
        css.push_str(styled.value().attr("style").unwrap_or_default());
        css.push(';');
    }
    css
}

/// The colours used, the most used first.
pub(super) fn colors(css: &str) -> Vec<String> {
    let color = regex::Regex::new(r"#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b").expect("regex");
    let mut counts: HashMap<String, usize> = HashMap::new();
    for found in color.find_iter(css) {
        if let Some(c) = normalize_color(found.as_str()) {
            *counts.entry(c).or_default() += 1;
        }
    }
    let mut colors: Vec<(String, usize)> = counts.into_iter().collect();
    colors.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    colors
        .into_iter()
        .map(|(c, _)| c)
        .take(MAX_COLORS)
        .collect()
}

/// The fonts, those loaded from Google Fonts first: a site loads the ones
/// that are its own.
pub(super) fn fonts(doc: &Html, base: &Url, css: &str) -> Vec<String> {
    let font = regex::Regex::new(r#"font-family\s*:\s*([^;}{"]+)"#).expect("regex");
    let mut fonts: Vec<String> = Vec::new();
    for found in font.captures_iter(css) {
        if fonts.len() >= MAX_FONTS {
            break;
        }
        let family = collapse(found[1].trim().trim_end_matches("!important"));
        if !family.is_empty()
            && family.len() <= 200
            && !family.contains("inherit")
            && !fonts.contains(&family)
        {
            fonts.push(family);
        }
    }
    for family in google_fonts(doc, base) {
        if fonts.len() < 2 * MAX_FONTS && !fonts.contains(&family) {
            fonts.insert(0, family);
        }
    }
    fonts.truncate(MAX_FONTS);
    fonts
}

fn google_fonts(doc: &Html, base: &Url) -> Vec<String> {
    doc.select(&selector("link[href]"))
        .filter_map(|link| link.value().attr("href"))
        .filter(|href| href.contains("fonts.googleapis.com"))
        .filter_map(|href| absolute(base, href))
        .flat_map(|url| {
            url.query_pairs()
                .filter(|(key, _)| key == "family")
                .map(|(_, value)| {
                    let name = value.split(':').next().unwrap_or_default();
                    name.replace('+', " ")
                })
                .filter(|name| !name.is_empty())
                .map(|name| format!("'{name}', sans-serif"))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::base;
    use super::*;

    #[test]
    fn colours_by_use() {
        let doc = Html::parse_document(
            "<style>a{color:#ABC} b{color:#112233}</style><p style='color:#112233'>x</p>\
             <p style='background:#aabbcc;color:#112233'>y</p><p style='color:#12345'>z</p>",
        );
        assert_eq!(colors(&css(&doc)), ["#112233", "#aabbcc"]);
        assert!(is_vivid("#ee3333") && !is_vivid("#888888"));
        assert!(is_dark("#222222") && !is_dark("#eeeeee"));
        assert_eq!(normalize_color("#12"), None);
        assert_eq!(normalize_color("red"), None);
    }

    #[test]
    fn loaded_fonts_first() {
        let doc = Html::parse_document(
            "<link href='https://fonts.googleapis.com/css2?family=Open+Sans:wght@400&family=Lora'>\
             <link href='/own.css?family=No'><style>p{font-family: Georgia,\n serif !important}\
             b{font-family:inherit} i{font-family:Georgia, serif}</style>",
        );
        assert_eq!(
            fonts(&doc, &base(), &css(&doc)),
            [
                "'Lora', sans-serif",
                "'Open Sans', sans-serif",
                "Georgia, serif"
            ]
        );
    }
}
