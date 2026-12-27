//! What a web page says about its brand: title, description, pictures,
//! links, texts, colours and fonts, read from the HTML. A page is somebody
//! else's: how much of it is read, and for how long, is bounded.

mod links;
mod look;
mod pictures;

use anyhow::{Context, Result};
use ferropost_domain::askai::{ImageInfo, SitemapNode};
use reqwest::Url;
use scraper::{ElementRef, Html, Selector};
use tokio::sync::Semaphore;

pub(super) use look::{is_dark, is_vivid, normalize_color};

const MAX_MARKDOWN: usize = 20_000;
const MAX_URL: usize = 4096;
/// Text read of one element. Each of thousands of nested elements holds all
/// the text inside it, so reading it whole every time could take minutes.
const MAX_ELEMENT_TEXT: usize = 64 * 1024;
/// Tags (opening and closing) read of a page; the rest is cut off. The
/// parser's work grows with the square of the nesting depth, so megabytes
/// of unclosed `<div>` would keep a CPU busy for minutes.
const MAX_TAGS: usize = 30_000;
/// Elements an HTML parser opens again in every later block when they are
/// left unclosed (`a` is not here: a new one closes the last).
const FORMATTING: [&str; 13] = [
    "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

/// Pages parsed at once.
static PARSERS: Semaphore = Semaphore::const_new(2);

/// What a page says about its brand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrandPage {
    pub url: String,
    pub title: String,
    pub site_name: String,
    pub description: String,
    pub icon: String,
    pub logos: Vec<String>,
    pub images: Vec<ImageInfo>,
    pub sitemap: Vec<SitemapNode>,
    pub markdown: String,
    pub footer: String,
    pub copyright: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub support_url: String,
    /// Most used first.
    pub colors: Vec<String>,
    pub theme_color: String,
    pub fonts: Vec<String>,
}

pub(in crate::askai) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

fn text_of(element: ElementRef<'_>) -> String {
    let mut text = String::new();
    for part in element.text() {
        let room = MAX_ELEMENT_TEXT - text.len();
        if part.len() > room {
            text.extend(
                part.char_indices()
                    .take_while(|(at, c)| at + c.len_utf8() <= room)
                    .map(|(_, c)| c),
            );
            break;
        }
        text.push_str(part);
    }
    collapse(&text)
}

/// The first `max` characters.
fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn absolute(base: &Url, href: &str) -> Option<Url> {
    let href = href.trim();
    if href.is_empty() || href.starts_with("data:") || href.starts_with('#') {
        return None;
    }
    base.join(href)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.as_str().len() <= MAX_URL)
}

fn inside(element: ElementRef<'_>, names: &[&str]) -> bool {
    element.ancestors().any(|node| {
        node.value()
            .as_element()
            .is_some_and(|e| names.contains(&e.name()))
    })
}

fn meta(doc: &Html, attr: &str, value: &str) -> String {
    doc.select(&selector("meta"))
        .find(|m| {
            m.value()
                .attr(attr)
                .is_some_and(|v| v.eq_ignore_ascii_case(value))
        })
        .and_then(|m| m.value().attr("content"))
        .map(collapse)
        .unwrap_or_default()
}

/// The page made cheap to parse: at most `MAX_TAGS` tags, and formatting
/// elements renamed to plain ones (`<b>` to `<x-b>`), which changes nothing
/// that is read from it.
fn bounded(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut tags = 0;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at + 1..];
        let (open, tag) = match tag.strip_prefix('/') {
            Some(tag) => ("</", tag),
            None => ("<", tag),
        };
        let len = tag.bytes().take_while(u8::is_ascii_alphanumeric).count();
        let name = &tag[..len];
        if !name.is_empty() {
            tags += 1;
            if tags > MAX_TAGS {
                return out;
            }
        }
        out.push_str(open);
        if FORMATTING.iter().any(|f| name.eq_ignore_ascii_case(f)) {
            out.push_str("x-");
        }
        out.push_str(name);
        rest = &tag[len..];
    }
    out.push_str(rest);
    out
}

/// Reads a page away from the async threads, a few at a time.
pub async fn read_page(html: String, base: Url) -> Result<BrandPage> {
    let permit = PARSERS.acquire().await.context("page reader")?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        extract(&html, &base)
    })
    .await
    .context("the page could not be read")
}

/// Reads a page.
fn extract(html: &str, base: &Url) -> BrandPage {
    let doc = Html::parse_document(&bounded(html));
    let (logos, images) = pictures::read(&doc, base);
    let links = links::Links::read(&doc, base);
    let css = look::css(&doc);
    BrandPage {
        url: base.to_string(),
        title: doc
            .select(&selector("title"))
            .next()
            .map(|t| cut(&text_of(t), 300))
            .unwrap_or_default(),
        site_name: cut(&meta(&doc, "property", "og:site_name"), 300),
        description: description(&doc),
        icon: pictures::icon(&doc, base),
        logos,
        images,
        sitemap: links.sitemap,
        markdown: markdown(&doc),
        footer: doc
            .select(&selector("footer"))
            .next()
            .map(|f| cut(&text_of(f), 1000))
            .unwrap_or_default(),
        copyright: copyright(&doc),
        emails: links.emails,
        phones: links.phones,
        support_url: links.support_url,
        colors: look::colors(&css),
        theme_color: normalize_color(&meta(&doc, "name", "theme-color")).unwrap_or_default(),
        fonts: look::fonts(&doc, base, &css),
    }
}

fn description(doc: &Html) -> String {
    let described = meta(doc, "name", "description");
    if described.is_empty() {
        cut(&meta(doc, "property", "og:description"), 2000)
    } else {
        cut(&described, 2000)
    }
}

/// The line with the copyright, from a footer when there is one.
fn copyright(doc: &Html) -> String {
    let lines = |css: &str, max: usize| -> Vec<String> {
        doc.select(&selector(css))
            .take(max)
            .flat_map(|e| e.text().map(collapse).collect::<Vec<_>>())
            .collect()
    };
    lines("footer", 20)
        .into_iter()
        .chain(lines("body", 1))
        .find(|l| l.contains('©') || l.to_ascii_lowercase().contains("copyright"))
        .map(|l| cut(&l, 200))
        .unwrap_or_default()
}

/// Headings, paragraphs and lists, without menus and footers.
fn markdown(doc: &Html) -> String {
    let mut markdown = String::new();
    for block in doc.select(&selector("h1, h2, h3, h4, h5, h6, p, li")) {
        if inside(block, &["nav", "footer", "script", "style", "noscript"]) {
            continue;
        }
        let text = text_of(block);
        if text.is_empty() {
            continue;
        }
        let line = match block.value().name() {
            "li" => format!("- {text}"),
            "p" => text,
            heading => {
                let level = heading[1..].parse::<usize>().unwrap_or(2);
                format!("{} {text}", "#".repeat(level))
            }
        };
        if markdown.len() + line.len() > MAX_MARKDOWN {
            break;
        }
        markdown.push_str(&line);
        markdown.push_str("\n\n");
    }
    markdown.trim_end().to_owned()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const PAGE: &str = r##"<!DOCTYPE html><html><head>
<title>Acme Rockets | Fast delivery</title>
<meta name="description" content="Rockets for   everyone.">
<meta property="og:site_name" content="Acme Rockets">
<meta name="theme-color" content="#E33">
<link rel="shortcut icon" href="/static/fav.png">
<link href="https://fonts.googleapis.com/css2?family=Open+Sans:wght@400&display=swap" rel="stylesheet">
<style>body{color:#222222;font-family: Helvetica, Arial;} .btn{background:#ee3333} a{color:#ee3333}</style>
</head><body>
<header><img class="site-logo" src="/img/logo.svg" alt="Acme"><nav>
<a href="/about">About us</a><a href="https://elsewhere.test/x">Out</a><a href="/pricing?plan=pro">Pricing</a>
<a href="#top">Top</a></nav></header>
<main><h1>Rockets</h1><p>We build   rockets.</p><ul><li>Fast</li><li>Cheap</li></ul>
<img src="data:image/png;base64,AAAA"><img src="/track.gif" width="1" height="1">
<img src="hero.jpg" alt="Launch"></main>
<footer><p>© 2026 Acme Rockets Ltd.</p><a href="mailto:hello@acme.test?subject=hi">Mail</a>
<a href="tel:+1 555 0100">Call</a><a href="/support">Support</a></footer>
</body></html>"##;

    pub(super) fn base() -> Url {
        Url::parse("https://acme.test/home/").expect("url")
    }

    /// The whole page above.
    pub(in crate::askai) fn acme() -> BrandPage {
        extract(PAGE, &base())
    }

    #[test]
    fn hostile_pages_are_bounded() {
        assert_eq!(
            bounded("a < b <B class=x>y</b><br><style>i{}</style></"),
            "a < b <x-B class=x>y</x-b><br><style>i{}</style></"
        );
        let deep = bounded(&"<div>".repeat(400_000));
        assert_eq!(deep.matches("<div>").count(), MAX_TAGS);
        let closing = bounded(&"é</p>".repeat(400_000));
        assert_eq!(closing.matches("</p>").count(), MAX_TAGS);

        // Every paragraph would otherwise get its own copy of each <font>.
        let base = Url::parse("https://acme.test/").expect("url");
        let mut html = (0..300)
            .map(|i| format!("<font id=f{i}>"))
            .collect::<String>();
        html.push_str(&"<p>x</p>".repeat(300));
        let doc = Html::parse_document(&bounded(&html));
        assert!(doc.select(&selector("*")).count() < 1000);
        assert!(extract(&html, &base).markdown.starts_with("x\n\nx"));

        let long = "é".repeat(MAX_ELEMENT_TEXT);
        let page = extract(
            &format!(
                "<title>{long}</title><a href='mailto:{long}@x.test'>a</a>\
                 <img src='/{long}.png'><img src='/ok.png' alt='{long}'>\
                 <style>b{{font-family:{long}}}</style>"
            ),
            &base,
        );
        assert_eq!(page.title.chars().count(), 300);
        assert!(page.emails.is_empty() && page.fonts.is_empty());
        assert_eq!(page.images.len(), 1);
        assert_eq!(page.images[0].alt_text.chars().count(), 300);
    }

    #[test]
    fn reads_a_page() {
        let base = Url::parse("https://acme.test/home/").expect("url");
        let page = extract(PAGE, &base);
        assert_eq!(page.title, "Acme Rockets | Fast delivery");
        assert_eq!(page.site_name, "Acme Rockets");
        assert_eq!(page.description, "Rockets for everyone.");
        assert_eq!(page.theme_color, "#ee3333");
        assert_eq!(page.icon, "https://acme.test/static/fav.png");
        assert_eq!(page.logos, ["https://acme.test/img/logo.svg"]);
        let images: Vec<&str> = page.images.iter().map(|i| i.image_url.as_str()).collect();
        assert_eq!(
            images,
            [
                "https://acme.test/img/logo.svg",
                "https://acme.test/home/hero.jpg"
            ],
            "no data: URIs or tracking pixels"
        );
        let paths: Vec<&str> = page.sitemap.iter().map(|n| n.uri_path.as_str()).collect();
        assert_eq!(paths, ["/about", "/pricing?plan=pro", "/support"]);
        assert_eq!(page.emails, ["hello@acme.test"]);
        assert_eq!(page.phones, ["+1 555 0100"]);
        assert_eq!(page.support_url, "https://acme.test/support");
        assert_eq!(page.copyright, "© 2026 Acme Rockets Ltd.");
        assert_eq!(
            page.markdown,
            "# Rockets\n\nWe build rockets.\n\n- Fast\n\n- Cheap"
        );
        assert_eq!(page.colors.first().map(String::as_str), Some("#ee3333"));
        assert_eq!(page.fonts[0], "'Open Sans', sans-serif");
        assert!(page.fonts.contains(&"Helvetica, Arial".to_owned()));
    }

    #[test]
    fn texts() {
        let doc = Html::parse_document(
            "<meta property='og:description' content='From  the preview.'>\
             <nav><p>Menu</p></nav><h3>News</h3><p>Hello</p><li></li>\
             <p>copyright 2020 Body Ltd.</p><footer><p>COPYRIGHT 2026 Foot Ltd.</p></footer>",
        );
        assert_eq!(description(&doc), "From the preview.");
        assert_eq!(copyright(&doc), "COPYRIGHT 2026 Foot Ltd.");
        assert_eq!(
            markdown(&doc),
            "### News\n\nHello\n\ncopyright 2020 Body Ltd."
        );
        let doc = Html::parse_document("<p>All rights.</p><p>© Body</p>");
        assert_eq!(copyright(&doc), "© Body");
        assert_eq!(description(&doc), "");
    }
}
