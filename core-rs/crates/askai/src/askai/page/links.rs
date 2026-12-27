//! Where a page links to: addresses to write to and to call, help, and the
//! pages of its own menus.

use ferropost_domain::askai::SitemapNode;
use reqwest::Url;
use scraper::{ElementRef, Html};

use super::{absolute, collapse, inside, selector, text_of};

const MAX_LINKS: usize = 30;
/// Email addresses and phone numbers kept of a page.
const MAX_CONTACTS: usize = 10;

#[derive(Default)]
pub(super) struct Links {
    pub(super) emails: Vec<String>,
    pub(super) phones: Vec<String>,
    /// The first page that looks like help.
    pub(super) support_url: String,
    /// Pages of the same host that menus, headers and footers link to.
    pub(super) sitemap: Vec<SitemapNode>,
}

impl Links {
    pub(super) fn read(doc: &Html, base: &Url) -> Self {
        let mut links = Self::default();
        for link in doc.select(&selector("a[href]")) {
            let href = link.value().attr("href").unwrap_or_default().trim();
            let lower = href.to_ascii_lowercase();
            if let Some(address) = lower.strip_prefix("mailto:") {
                let address = address.split('?').next().unwrap_or_default();
                if address.contains('@') && address.len() <= 254 {
                    add_contact(&mut links.emails, address.to_owned());
                }
            } else if lower.starts_with("tel:") {
                let number = collapse(&href[4..]);
                if !number.is_empty() && number.len() <= 100 {
                    add_contact(&mut links.phones, number);
                }
            } else if let Some(url) = absolute(base, href) {
                links.add_page(link, &url, &lower, base);
            }
        }
        links
    }

    fn add_page(&mut self, link: ElementRef<'_>, url: &Url, href: &str, base: &Url) {
        let text = text_of(link);
        let hint = format!("{text} {href}").to_ascii_lowercase();
        if self.support_url.is_empty()
            && ["support", "help", "contact"]
                .iter()
                .any(|w| hint.contains(w))
        {
            self.support_url = url.to_string();
        }
        if self.sitemap.len() >= MAX_LINKS
            || url.host_str() != base.host_str()
            || text.is_empty()
            || text.len() > 80
            || !inside(link, &["nav", "header", "footer"])
        {
            return;
        }
        let path = match url.query() {
            Some(q) => format!("{}?{q}", url.path()),
            None => url.path().to_owned(),
        };
        if !self.sitemap.iter().any(|n| n.uri_path == path) {
            self.sitemap.push(SitemapNode {
                title: text,
                uri_path: path,
                update_time: 0,
            });
        }
    }
}

fn add_contact(list: &mut Vec<String>, contact: String) {
    if list.len() < MAX_CONTACTS && !list.contains(&contact) {
        list.push(contact);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::base;
    use super::*;

    #[test]
    fn contacts_help_and_menus() {
        let doc = Html::parse_document(
            "<a href='MAILTO:Info@Acme.test?subject=x'>a</a><a href='mailto:info@acme.test'>b</a>\
             <a href='mailto:nobody'>c</a><a href='tel: +1  555'>d</a><a href='tel:'>e</a>\
             <nav><a href='/shop#new'>Shop</a><a href='/shop'>Shop again</a><a href='/x'></a>\
             <a href='https://other.test/'>Other</a></nav><a href='/deep'>Not in a menu</a>\
             <a href='https://other.test/faq'>Help</a>",
        );
        let links = Links::read(&doc, &base());
        assert_eq!(links.emails, ["info@acme.test"]);
        assert_eq!(links.phones, ["+1 555"]);
        assert_eq!(links.support_url, "https://other.test/faq");
        let menu: Vec<_> = links
            .sitemap
            .iter()
            .map(|n| (&*n.title, &*n.uri_path))
            .collect();
        assert_eq!(menu, [("Shop", "/shop")]);
    }

    #[test]
    fn not_too_many() {
        let many: String = (0..50)
            .map(|i| format!("<nav><a href='/{i}'>P</a><a href='mailto:{i}@x.test'>m</a></nav>"))
            .collect();
        let links = Links::read(&Html::parse_document(&many), &base());
        assert_eq!(links.sitemap.len(), MAX_LINKS);
        assert_eq!(links.emails.len(), MAX_CONTACTS);
    }
}
