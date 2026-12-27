//! The pictures of a page: its icon, logos and images.

use std::collections::HashSet;

use ferropost_domain::askai::ImageInfo;
use reqwest::Url;
use scraper::Html;
use scraper::node::Element;

use super::{absolute, collapse, cut, selector};

const MAX_IMAGES: usize = 30;

/// The icon the page names, else the usual place of one.
pub(super) fn icon(doc: &Html, base: &Url) -> String {
    doc.select(&selector("link[rel][href]"))
        .find(|l| {
            l.value().attr("rel").is_some_and(|r| {
                r.to_ascii_lowercase()
                    .split_whitespace()
                    .any(|w| w == "icon")
            })
        })
        .and_then(|l| absolute(base, l.value().attr("href").unwrap_or_default()))
        .or_else(|| base.join("/favicon.ico").ok())
        .map(|u| u.to_string())
        .unwrap_or_default()
}

/// The logos and all images, each once, without `data:` URIs and tracking
/// pixels. What is called a logo in its name, class or description is one.
pub(super) fn read(doc: &Html, base: &Url) -> (Vec<String>, Vec<ImageInfo>) {
    let (mut logos, mut images) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    for img in doc.select(&selector("img")) {
        let attr = |name| img.value().attr(name).unwrap_or_default();
        let src = img.value().attr("src").unwrap_or(attr("data-src"));
        let Some(url) = absolute(base, src).map(String::from) else {
            continue;
        };
        if is_pixel(img.value()) || !seen.insert(url.clone()) {
            continue;
        }
        let alt = collapse(attr("alt"));
        let is_logo = format!("{src} {alt} {} {}", attr("class"), attr("id"))
            .to_ascii_lowercase()
            .contains("logo");
        if is_logo {
            logos.push(url.clone());
        }
        if images.len() < MAX_IMAGES {
            images.push(ImageInfo {
                image_url: url,
                alt_text: cut(&alt, 300),
                image_tag: if is_logo { "logo" } else { "image" }.to_owned(),
                ..ImageInfo::default()
            });
        }
    }
    (logos, images)
}

fn is_pixel(img: &Element) -> bool {
    ["width", "height"].iter().any(|side| {
        img.attr(side)
            .and_then(|v| v.trim_end_matches("px").parse::<u32>().ok())
            .is_some_and(|v| v <= 2)
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::base;
    use super::*;

    #[test]
    fn logos_and_images() {
        let doc = Html::parse_document(
            "<img src='/a.png' id='main-LOGO'><img src='/a.png'><img data-src='late.jpg' alt=' A  hall '>\
             <img src='data:image/png;base64,AA'><img src='/t.gif' width='1px'><img alt='none'>",
        );
        let (logos, images) = read(&doc, &base());
        assert_eq!(logos, ["https://acme.test/a.png"]);
        let found: Vec<_> = images
            .iter()
            .map(|i| (&*i.image_url, &*i.image_tag, &*i.alt_text))
            .collect();
        assert_eq!(
            found,
            [
                ("https://acme.test/a.png", "logo", ""),
                ("https://acme.test/home/late.jpg", "image", "A hall"),
            ]
        );
        let many: String = (0..40).map(|i| format!("<img src='/{i}.png'>")).collect();
        let (_, images) = read(&Html::parse_document(&many), &base());
        assert_eq!(images.len(), MAX_IMAGES);
    }

    #[test]
    fn icons() {
        let icon = |html| icon(&Html::parse_document(html), &base());
        assert_eq!(
            icon("<link rel='stylesheet' href='/s.css'><link rel='Shortcut ICON' href='i.png'>"),
            "https://acme.test/home/i.png"
        );
        assert_eq!(icon("<p>none</p>"), "https://acme.test/favicon.ico");
    }
}
