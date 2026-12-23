//! Built-in mail templates and subscription defaults.

use crate::state::AppState;

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Welcome,
    Confirm,
    Unsubscribe,
}

impl Kind {
    fn files(self) -> (&'static str, &'static str) {
        match self {
            Self::Welcome => (
                "default_welcome_email/welcome_email",
                "<p>Welcome to subscribe!</p>",
            ),
            Self::Confirm => (
                "default_confirm_email/confirm_email",
                "<p>Please confirm your subscription.</p>",
            ),
            Self::Unsubscribe => (
                "default_unsubscribe_email/unsubscribe_email",
                "<p>You have been unsubscribed.</p>",
            ),
        }
    }
}

/// `(html, drag_data)` of a built-in mail in `lang`: `<name>.html` and
/// `<name>.txt` under the template directory, or the built-in fallback HTML.
pub fn default_mail(state: &AppState, kind: Kind, lang: &str) -> (String, String) {
    let (base, fallback) = kind.files();
    let dir = &state.config.template_dir;
    match std::fs::read_to_string(dir.join(format!("{base}.html"))) {
        Ok(html) => (
            translated(html, &texts(state, kind, lang), lang),
            std::fs::read_to_string(dir.join(format!("{base}.txt"))).unwrap_or_default(),
        ),
        Err(_) => (fallback.to_owned(), String::new()),
    }
}

pub fn default_subject(state: &AppState, kind: Kind, lang: &str) -> String {
    let tr = |text: &str| state.i18n.tr(lang, text, &[]);
    match kind {
        Kind::Welcome => tr("Welcome Aboard!"),
        Kind::Confirm => tr("Confirm Your Subscription"),
        Kind::Unsubscribe => tr("You're unsubscribed"),
    }
}

/// The texts of a built-in mail, in English and in `lang`.
fn texts(state: &AppState, kind: Kind, lang: &str) -> Vec<(&'static str, String)> {
    let tr = |text: &'static str| (text, state.i18n.tr(lang, text, &[]));
    match kind {
        Kind::Welcome => vec![tr("Welcome"), tr("Thank you for joining our mailing list.")],
        Kind::Confirm => vec![
            tr("Confirm your subscription"),
            tr("Please confirm that you want to receive our emails."),
            tr("Confirm"),
            tr("If you did not sign up, you can ignore this email."),
        ],
        Kind::Unsubscribe => vec![
            tr("You are unsubscribed"),
            tr(
                "You will no longer receive emails from this mailing list. If this was a mistake, you can join again.",
            ),
            tr("Subscribe again"),
        ],
    }
}

/// Texts the files no longer hold stay as somebody changed them.
fn translated(mut html: String, texts: &[(&str, String)], lang: &str) -> String {
    for (english, text) in texts {
        html = html.replace(&format!(">{english}<"), &format!(">{text}<"));
    }
    let tag = match lang {
        "pt" => "pt-BR",
        "zh" => "zh-CN",
        other => other,
    };
    html.replacen("<html lang=\"en\">", &format!("<html lang=\"{tag}\">"), 1)
}

/// Whether a group's subject is the built-in one. The console shows the
/// built-in texts in the settings, and saving stores them as shown.
pub fn is_default_subject(state: &AppState, kind: Kind, subject: &str) -> bool {
    subject.is_empty()
        || state
            .i18n
            .languages()
            .iter()
            .any(|lang| default_subject(state, kind, lang) == subject)
}

/// As [`is_default_subject`], for the mail itself.
pub fn is_default_mail(state: &AppState, kind: Kind, html: &str) -> bool {
    html.is_empty()
        || state
            .i18n
            .languages()
            .iter()
            .any(|lang| default_mail(state, kind, lang).0 == html)
}

/// `(subject, html)` of a group's mail to somebody who reads `lang`. When
/// only one of them is the group's own, the other is in the console's
/// language, so that a mail is not in two.
pub async fn group_mail(
    state: &AppState,
    kind: Kind,
    lang: &str,
    subject: &str,
    html: &str,
) -> (String, String) {
    let (default_subject_kept, default_html_kept) = (
        is_default_subject(state, kind, subject),
        is_default_mail(state, kind, html),
    );
    let lang = if default_subject_kept && default_html_kept {
        lang.to_owned()
    } else {
        crate::lang::console(state).await.unwrap_or_default()
    };
    (
        if default_subject_kept {
            default_subject(state, kind, &lang)
        } else {
            subject.to_owned()
        },
        if default_html_kept {
            default_mail(state, kind, &lang).0
        } else {
            html.to_owned()
        },
    )
}

/// Embeddable form HTML pointing at the group's submit URL, in `lang`.
pub fn subscribe_form_code(state: &AppState, host: &str, group_token: &str, lang: &str) -> String {
    let content =
        std::fs::read_to_string(state.config.template_dir.join("subscribe_form_code.html"))
            .unwrap_or_default();
    if !content.contains("{{ SubmitURL . }}") {
        return String::new();
    }
    let tr = |text: &'static str| (text, state.i18n.tr(lang, text, &[]));
    let fields = [
        tr("Email address"),
        tr("Name (optional)"),
        tr("Company (optional)"),
        tr("Subscribe"),
    ];
    let (hint, hint_text) = tr("You can add more fields like this one.");
    translated(content, &fields, lang)
        .replace(hint, &hint_text)
        .replace(
            "{{ SubmitURL . }}",
            &format!("{host}/api/subscribe/submit?token={group_token}"),
        )
}
