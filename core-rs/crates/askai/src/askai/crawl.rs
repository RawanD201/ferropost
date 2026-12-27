//! Reading a brand's site into its project.
//!
//! The page is fetched from this server (public addresses only, see
//! `fetch`) and read by `page`; the configured AI model, when there is one,
//! fills in what the markup does not say plainly (industry, company name,
//! brand colours). A site that cannot be read is tried three times, then
//! the project is marked read anyway, so the console stops waiting and the
//! details can be entered by hand. The `askai` job picks up projects not
//! read yet (for instance after a restart).

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Result, bail};
use ferropost_domain::askai::{CompanyProfile, FooterConfig, ImageInfo, SitemapNode, StyleConfig};
use md5::{Digest, Md5};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::page::{BrandPage, collapse, is_dark, is_vivid, normalize_color, read_page};
use super::projects::{self, now};
use crate::state::AppState;

/// Job name, as `FERROPOST_RUST_JOBS` takes it.
pub const JOB: &str = "askai";
const RECHECK_EVERY: Duration = Duration::from_secs(600);
const MAX_PAGE_BYTES: usize = 3 * 1024 * 1024;
const ATTEMPTS: u32 = 3;

static IN_FLIGHT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// What the AI model adds to a page's details.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refined {
    pub fields: HashMap<String, String>,
}

impl Refined {
    fn get(&self, key: &str) -> &str {
        self.fields.get(key).map(String::as_str).unwrap_or_default()
    }

    fn color(&self, key: &str) -> Option<String> {
        normalize_color(self.get(key))
    }
}

const REFINE_KEYS: [&str; 17] = [
    "project_name",
    "description",
    "industry",
    "legal_company_name",
    "email",
    "phone",
    "support_url",
    "copyright_text",
    "disclaimer",
    "accent_color",
    "text_color",
    "page_background",
    "container_background",
    "link_social_color",
    "link_footer_color",
    "heading_font",
    "body_font",
];

/// Asks the configured AI model to fill in the brand details.
async fn refine(state: &AppState, page: &BrandPage) -> Option<Refined> {
    let model = super::openai::ChatModel::any(state).await?;
    let system = format!(
        "You read a company's web page and describe its brand for an email designer. \
         Reply with one JSON object and nothing else, with these keys (an empty string \
         when unknown): {}. Colours are #rrggbb; fonts are CSS font-family values; the \
         description is one or two sentences.",
        REFINE_KEYS.join(", ")
    );
    let user = format!(
        "URL: {}\nTitle: {}\nSite name: {}\nDescription: {}\nFooter: {}\nColours used, most \
         used first: {}\nFonts used: {}\nEmail links: {}\nPhone links: {}\n\nPage text:\n{}",
        page.url,
        page.title,
        page.site_name,
        page.description,
        page.footer,
        page.colors.join(", "),
        page.fonts.join(" | "),
        page.emails.join(", "),
        page.phones.join(", "),
        page.markdown.chars().take(6000).collect::<String>()
    );
    let messages = [
        json!({"role": "system", "content": system}),
        json!({"role": "user", "content": user}),
    ];
    match super::openai::complete(&model, &messages, 1024).await {
        Ok(answer) => {
            let Some(Value::Object(map)) = super::openai::json_in(&answer) else {
                tracing::info!("the AI model's brand details were not JSON");
                return None;
            };
            let fields = map
                .into_iter()
                .filter(|(k, _)| REFINE_KEYS.contains(&k.as_str()))
                .filter_map(|(k, v)| {
                    let text = collapse(v.as_str()?);
                    (!text.is_empty()).then(|| (k, text.chars().take(1000).collect()))
                })
                .collect();
            Some(Refined { fields })
        }
        Err(err) => {
            tracing::info!(error = %format!("{err:#}"), "brand details not refined by AI");
            None
        }
    }
}

fn first_nonempty(values: &[&str]) -> String {
    values
        .iter()
        .find(|v| !v.trim().is_empty())
        .map(|v| v.trim().to_owned())
        .unwrap_or_default()
}

/// The style the page suggests, the AI model's colours first.
fn style_of(page: &BrandPage, refined: &Refined, current: &StyleConfig) -> StyleConfig {
    let vivid: Vec<&String> = page.colors.iter().filter(|c| is_vivid(c)).collect();
    let dark = page.colors.iter().find(|c| is_dark(c) && !is_vivid(c));
    let pick = |key: &str, guess: Option<String>, keep: &str| {
        refined
            .color(key)
            .or(guess)
            .unwrap_or_else(|| keep.to_owned())
    };
    let accent = pick(
        "accent_color",
        Some(page.theme_color.clone())
            .filter(|c| !c.is_empty())
            .or_else(|| vivid.first().map(|c| (*c).clone())),
        &current.accent_color,
    );
    let font = |key: &str, guess: Option<&String>, keep: &str| {
        let value = first_nonempty(&[
            refined.get(key),
            guess.map(String::as_str).unwrap_or_default(),
        ]);
        if value.is_empty() || value.len() > 200 || value.contains(['{', '}', ';', '<']) {
            keep.to_owned()
        } else {
            value
        }
    };
    StyleConfig {
        accent_color: accent.clone(),
        text_color: pick("text_color", dark.cloned(), &current.text_color),
        page_background: pick("page_background", None, &current.page_background),
        container_background: pick("container_background", None, &current.container_background),
        link_social_color: pick(
            "link_social_color",
            Some(accent.clone()),
            &current.link_social_color,
        ),
        link_footer_color: pick("link_footer_color", None, &current.link_footer_color),
        heading_font: font("heading_font", page.fonts.first(), &current.heading_font),
        body_font: font(
            "body_font",
            page.fonts.get(1).or(page.fonts.first()),
            &current.body_font,
        ),
        update_time: now(),
    }
}

/// Fills an empty field, with at most `max` characters.
fn fill(field: &mut String, value: &str, max: usize) {
    if field.is_empty() {
        *field = value.chars().take(max).collect();
    }
}

fn first(list: &[String]) -> &str {
    list.first().map(String::as_str).unwrap_or_default()
}

/// Puts what was read into the project's files, filling what is empty.
pub async fn apply(
    state: &AppState,
    domain: &str,
    page: &BrandPage,
    refined: &Refined,
) -> Result<()> {
    let name = first_nonempty(&[refined.get("project_name"), &page.site_name, &page.title]);
    let description = first_nonempty(&[refined.get("description"), &page.description]);
    projects::edit_project(state, domain, |p| {
        const ALL: usize = usize::MAX;
        fill(&mut p.project_name, &name, ALL);
        fill(&mut p.description, &description, ALL);
        fill(&mut p.industry, refined.get("industry"), ALL);
        fill(&mut p.favicon, &page.icon, ALL);
        fill(&mut p.primary_logo, first(&page.logos), ALL);
        fill(
            &mut p.secondary_logo,
            first(page.logos.get(1..).unwrap_or_default()),
            ALL,
        );
    })
    .await?;
    projects::update(state, domain, projects::COMPANY, |c| {
        fill_company(c, page, refined, &description)
    })
    .await?;
    let style = style_of(page, refined, &projects::style(state, domain)?);
    projects::update(state, domain, projects::STYLE, |s| *s = style).await?;
    projects::update(state, domain, projects::FOOTER, |f| {
        fill_footer(f, page, refined)
    })
    .await?;
    projects::update(state, domain, projects::SITEMAP, |map| {
        add_pages(map, &page.sitemap)
    })
    .await?;
    projects::update(state, domain, projects::IMAGES, |list| {
        add_images(list, &page.images)
    })
    .await?;
    if !page.markdown.is_empty() {
        let kid = hex::encode(Md5::digest(page.url.as_bytes()));
        let title = first_nonempty(&[&page.title, &name, domain]);
        projects::save_knowledge(state, domain, Some(&kid), &title, &page.markdown).await?;
    }
    Ok(())
}

fn fill_company(c: &mut CompanyProfile, page: &BrandPage, refined: &Refined, description: &str) {
    let legal = first_nonempty(&[
        refined.get("legal_company_name"),
        &page.site_name,
        &page.title,
    ]);
    let email = first_nonempty(&[refined.get("email"), first(&page.emails)]);
    let phone = first_nonempty(&[refined.get("phone"), first(&page.phones)]);
    let support = first_nonempty(&[refined.get("support_url"), &page.support_url]);
    fill(&mut c.legal_company_name, &legal, 500);
    fill(&mut c.web_site, &page.url, 500);
    fill(&mut c.company_profile, description, 500);
    fill(&mut c.email, &email, 500);
    fill(&mut c.phone, &phone, 500);
    fill(&mut c.support_url, &support, 500);
    c.update_time = now();
}

/// The footer is what the page says now, not what was read before.
fn fill_footer(f: &mut FooterConfig, page: &BrandPage, refined: &Refined) {
    let copyright = first_nonempty(&[refined.get("copyright_text"), &page.copyright]);
    for (field, value) in [
        (&mut f.copyright_text, copyright.as_str()),
        (&mut f.disclaimer, refined.get("disclaimer")),
        (&mut f.text, &page.footer),
    ] {
        if !value.is_empty() {
            *field = value.to_owned();
        }
    }
    f.update_time = now();
}

fn add_pages(map: &mut Vec<SitemapNode>, found: &[SitemapNode]) {
    for node in found {
        if !map.iter().any(|n| n.uri_path == node.uri_path) {
            map.push(SitemapNode {
                update_time: now(),
                ..node.clone()
            });
        }
    }
}

fn add_images(list: &mut Vec<ImageInfo>, found: &[ImageInfo]) {
    for image in found {
        if !list.iter().any(|i| i.image_url == image.image_url) {
            list.push(ImageInfo {
                image_id: uuid::Uuid::now_v7().to_string(),
                update_time: now(),
                ..image.clone()
            });
        }
    }
}

/// Reads one URL into the project.
async fn read_url(state: &AppState, domain: &str, url: &str) -> Result<()> {
    let fetched = super::fetch::get(state, url, MAX_PAGE_BYTES).await?;
    if !fetched.content_type.is_empty() && !fetched.content_type.contains("html") {
        bail!("{url} is not a web page ({})", fetched.content_type);
    }
    let page = read_page(fetched.text(), fetched.url).await?;
    let refined = refine(state, &page).await.unwrap_or_default();
    apply(state, domain, &page, &refined).await
}

/// Reads the project's first readable URL, then marks it read.
pub async fn crawl(state: &AppState, domain: &str) -> Result<()> {
    let Some(project) = projects::project(state, domain) else {
        bail!("no project for {domain}");
    };
    let mut last_error = None;
    'urls: for url in &project.urls {
        for attempt in 1..=ATTEMPTS {
            match read_url(state, domain, url).await {
                Ok(()) => {
                    last_error = None;
                    break 'urls;
                }
                Err(err) => {
                    tracing::info!(%domain, %url, attempt, error = %format!("{err:#}"), "brand site not read");
                    let refused = super::fetch::is_refused(&err);
                    last_error = Some(err);
                    if refused {
                        break;
                    }
                    if attempt < ATTEMPTS {
                        tokio::time::sleep(Duration::from_secs(u64::from(attempt) * 5)).await;
                    }
                }
            }
        }
    }
    // A project started again meanwhile with other URLs is still to be read.
    projects::edit_project(state, domain, |p| {
        if p.urls == project.urls {
            p.update_time = now();
        }
    })
    .await?;
    match last_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

/// Reads a project's site in the background, once at a time per domain.
pub fn crawl_soon(state: &AppState, domain: &str) {
    {
        let mut busy = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if busy.iter().any(|d| d == domain) {
            return;
        }
        busy.push(domain.to_owned());
    }
    let (state, domain) = (state.clone(), domain.to_owned());
    tokio::spawn(async move {
        if let Err(err) = crawl(&state, &domain).await {
            tracing::warn!(%domain, error = %format!("{err:#}"), "brand site could not be read");
        }
        IN_FLIGHT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|d| d != &domain);
    });
}

fn pending(state: &AppState) -> Vec<String> {
    projects::domains(state)
        .into_iter()
        .filter(|d| {
            projects::project(state, d).is_some_and(|p| p.update_time == 0 && !p.urls.is_empty())
        })
        .collect()
}

pub fn spawn(state: &AppState, mut shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("askai job started");
    let state = state.clone();
    vec![tokio::spawn(async move {
        let mut wait = Duration::from_secs(30);
        loop {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => return,
            }
            wait = RECHECK_EVERY;
            for domain in pending(&state) {
                crawl_soon(&state, &domain);
            }
        }
    })]
}

#[cfg(test)]
mod tests {
    use super::super::page::tests::acme;
    use super::*;

    #[test]
    fn style_from_the_page_and_the_model() {
        let page = acme();
        let style = style_of(&page, &Refined::default(), &StyleConfig::default());
        assert_eq!(style.accent_color, "#ee3333");
        assert_eq!(style.text_color, "#222222");
        assert_eq!(style.heading_font, "'Open Sans', sans-serif");
        let refined = Refined {
            fields: HashMap::from([
                ("accent_color".to_owned(), "#123ABC".to_owned()),
                ("text_color".to_owned(), "red".to_owned()),
            ]),
        };
        let style = style_of(&page, &refined, &StyleConfig::default());
        assert_eq!(style.accent_color, "#123abc", "the AI model's colour wins");
        assert_eq!(style.text_color, "#222222", "unless it is not a colour");
    }

    #[test]
    fn keeps_what_is_there() {
        let page = acme();
        let mut company = CompanyProfile {
            email: "sales@acme.test".to_owned(),
            ..CompanyProfile::default()
        };
        fill_company(&mut company, &page, &Refined::default(), "Rockets");
        assert_eq!(company.email, "sales@acme.test");
        assert_eq!(company.phone, "+1 555 0100");
        assert_eq!(company.legal_company_name, "Acme Rockets");

        let mut footer = FooterConfig {
            copyright_text: "old".to_owned(),
            disclaimer: "kept".to_owned(),
            ..FooterConfig::default()
        };
        fill_footer(&mut footer, &page, &Refined::default());
        assert_eq!(footer.copyright_text, "© 2026 Acme Rockets Ltd.");
        assert_eq!(footer.disclaimer, "kept");

        let mut map = vec![SitemapNode {
            title: "Mine".to_owned(),
            uri_path: "/about".to_owned(),
            update_time: 1,
        }];
        add_pages(&mut map, &page.sitemap);
        assert_eq!(map.len(), 3);
        assert_eq!(map[0].title, "Mine");
        let mut images = Vec::new();
        add_images(&mut images, &page.images);
        add_images(&mut images, &page.images);
        assert_eq!(images.len(), 2);
        assert!(images.iter().all(|i| !i.image_id.is_empty()));
    }
}
