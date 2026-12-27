//! What the model is told: how to write emails, what is known of the brand,
//! and the conversation so far.

use ferropost_domain::askai::{ChatMessage, reference_block};
use ferropost_domain::clock;
use serde_json::{Value, json};

use crate::askai::projects;
use crate::state::AppState;

/// The system prompt.
pub const SYSTEM_PROMPT: &str = include_str!("../email_prompt.txt");

/// What the model is told about the brand.
pub fn system_prompt(state: &AppState, domain: &str) -> String {
    let mut added = format!(
        "Current time: {}\n\nThe following is reference information, segmented in the format \
         of<xxx-START>...<xxx-END>, which you can use as needed:\n\n",
        clock::local(clock::now(), clock::Form::TIME)
    );
    if ferropost_domain::domains::is_domain_name(domain) {
        if let Ok(c) = projects::company(state, domain) {
            added.push_str(&reference_block(
                "Company Profile",
                &[vec![
                    ("LegalCompanyName", c.legal_company_name),
                    ("WebSite", c.web_site),
                    ("CompanyProfile", c.company_profile),
                    ("Email", c.email),
                    ("Phone", c.phone),
                    ("SupportUrl", c.support_url),
                ]],
            ));
        }
        if let Some(p) = projects::project(state, domain) {
            added.push_str(&reference_block(
                "Project Config",
                &[vec![
                    ("ProjectName", p.project_name),
                    ("Description", p.description),
                    ("Industry", p.industry),
                    ("PrimaryLogo", p.primary_logo),
                    ("SecondaryLogo", p.secondary_logo),
                    ("Favicon", p.favicon),
                ]],
            ));
        }
        if let Ok(map) = projects::sitemap(state, domain) {
            let nodes: Vec<Vec<(&str, String)>> = map
                .into_iter()
                .map(|n| vec![("Title", n.title), ("UriPath", n.uri_path)])
                .collect();
            added.push_str(&reference_block("Sitemap", &nodes));
        }
        if let Ok(s) = projects::style(state, domain) {
            added.push_str(&reference_block(
                "Style Config",
                &[vec![
                    ("AccentColor", s.accent_color),
                    ("TextColor", s.text_color),
                    ("PageBackground", s.page_background),
                    ("ContainerBackground", s.container_background),
                    ("LinkSocialColor", s.link_social_color),
                    ("LinkFooterColor", s.link_footer_color),
                    ("HeadingFont", s.heading_font),
                    ("BodyFont", s.body_font),
                ]],
            ));
        }
        if let Ok(f) = projects::footer(state, domain) {
            added.push_str(&reference_block(
                "Footer",
                &[vec![
                    ("CopyrightText", f.copyright_text),
                    ("Disclaimer", f.disclaimer),
                ]],
            ));
        }
        let docs: Vec<Vec<(&str, String)>> = projects::knowledge(state, domain)
            .into_iter()
            .rev()
            .filter(|d| d.content.len() < 10_240)
            .map(|d| vec![("Content", d.content)])
            .collect();
        added.push_str(&reference_block("Knowledge Base", &docs));
        if let Ok(images) = projects::images(state, domain) {
            let shown: Vec<Vec<(&str, String)>> = images
                .into_iter()
                .take(51)
                .map(|i| {
                    vec![
                        ("ImageUrl", i.image_url),
                        ("AltText", i.alt_text),
                        ("Size", i.size),
                    ]
                })
                .collect();
            added.push_str(&reference_block("Images", &shown));
        }
    }
    format!("{SYSTEM_PROMPT}\n\n{added}")
}

/// The conversation sent to the model: long earlier answers shortened, the
/// last one replaced by the current template.
pub fn conversation(
    system: &str,
    history: &[ChatMessage],
    html: &str,
    question: &str,
) -> Vec<Value> {
    let mut messages = vec![json!({"role": "system", "content": system})];
    for message in history {
        let mut content = message.content.as_str();
        if content.is_empty() || (message.role == "assistant" && content.len() > 512) {
            content = "...";
        }
        messages.push(json!({"role": message.role, "content": content}));
    }
    if messages.len() > 1
        && messages.last().is_some_and(|m| m["role"] == "assistant")
        && !html.is_empty()
        && let Some(last) = messages.last_mut()
    {
        last["content"] = json!(html);
    }
    if !question.trim().is_empty() {
        messages.push(json!({"role": "user", "content": question}));
    }
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_shortens_old_answers_and_uses_the_current_template() {
        let history = vec![
            ChatMessage {
                role: "user".to_owned(),
                content: "Make a newsletter".to_owned(),
                ..ChatMessage::default()
            },
            ChatMessage {
                role: "assistant".to_owned(),
                content: "x".repeat(600),
                ..ChatMessage::default()
            },
        ];
        let messages = conversation("SYS", &history, "<html>now</html>", "Make it blue");
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(
            messages[2]["content"], "<html>now</html>",
            "the current template"
        );
        assert_eq!(
            messages[3],
            json!({"role": "user", "content": "Make it blue"})
        );
        let without = conversation("SYS", &history, "", "again");
        assert_eq!(without[2]["content"], "...", "long answers are shortened");
        assert!(SYSTEM_PROMPT.starts_with("You are a seasoned marketing email expert"));
        assert!(SYSTEM_PROMPT.contains("{{ UnsubscribeURL . }}"));
    }
}
