//! Public subscribe and unsubscribe endpoints. Reached by recipients from
//! links and forms, so no login.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::http::header::LOCATION;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use ferropost_domain::clock;
use ferropost_domain::contacts::{is_valid_email, limit_attributes};
use ferropost_domain::groups::ContactGroup;
use ferropost_sender::tokens::{
    Origin, SubscribeClaims, UnsubscribeClaims, issue_subscribe, verify_subscribe,
    verify_unsubscribe,
};
use serde::{Deserialize, Deserializer, Serialize};

use super::now;
use crate::body::ApiBody;
use crate::conn::{ClientIp, client_key};
use crate::de::{i64_list, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::{Lang, VisitorLang};
use crate::public_page::public_page;
use crate::state::AppState;
use crate::system_mail::{self, SystemMail};
use crate::{base_url, templates};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/unsubscribe", post(unsubscribe))
        .route("/api/unsubscribe/user_group", post(user_groups))
        .route("/api/unsubscribe_new", post(unsubscribe_one))
        .route(
            "/api/unsubscribe/one_click",
            get(one_click_page).post(one_click),
        )
        .route("/api/subscribe/submit", post(subscribe))
        .route("/api/subscribe/confirm", get(confirm))
}

/// Shown on the unsubscribe pages.
const LINK_NOT_VALID: &str = "This link is not valid. Please use the link from the email.";
const UNSUBSCRIBED: &str = "You have been successfully unsubscribed";
/// One confirmation and one welcome mail per address and group in this
/// window; without a limit, the public form could flood any inbox.
const FORM_MAIL_WINDOW_SECS: i64 = 600;
/// Form submissions one client may make in that window. Each can mail an
/// address the client chose, from this server's domain.
const FORM_CLIENT_MAX: i64 = 100;

/// Verifies an unsubscribe token. Tokens in older links are forgeable, so
/// they also need evidence that the address received that mail.
async fn unsubscribe_claims(
    state: &AppState,
    lang: &str,
    jwt: &str,
) -> Result<UnsubscribeClaims, ApiError> {
    let invalid = || ApiError::Rejected(state.i18n.tr(lang, LINK_NOT_VALID, &[]));
    let keys = state.token_keys().await?;
    let (claims, origin) = verify_unsubscribe(&keys, jwt).ok_or_else(invalid)?;
    if origin == Origin::Legacy
        && !ferropost_store::subscriptions::legacy_token_plausible(
            &state.store.pg,
            &claims.email,
            claims.task_id,
            claims.group_id,
        )
        .await?
    {
        tracing::info!(email = ?claims.email, "legacy unsubscribe token refused: no matching delivery");
        return Err(invalid());
    }
    Ok(claims)
}

#[derive(Debug, Deserialize)]
struct UnsubscribeBody {
    #[serde(default)]
    jwt: Option<String>,
    #[serde(default, deserialize_with = "i64_list")]
    group_id: Vec<i64>,
}

/// Unsubscribes the token's address from the groups the person chose.
async fn unsubscribe(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<UnsubscribeBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let jwt = crate::validate::required("jwt", &body.jwt)?;
    let claims = unsubscribe_claims(&state, &lang, jwt).await?;
    let groups: Vec<i32> = body
        .group_id
        .iter()
        .filter_map(|g| i32::try_from(*g).ok())
        .filter(|g| *g > 0)
        .collect();
    if groups.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "No group IDs provided for unsubscribe",
            &[],
        )));
    }
    ferropost_store::subscriptions::unsubscribe(
        &state.store.pg,
        &claims.email,
        &groups,
        claims.template_id,
        claims.task_id,
        now(),
    )
    .await?;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, UNSUBSCRIBED, &[]), ()))
}

#[derive(Debug, Deserialize)]
struct UserGroupsBody {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    jwt: Option<String>,
}

#[derive(Serialize)]
struct GroupInfo {
    id: i32,
    name: String,
    description: String,
    count: i64,
}

/// Groups the address is subscribed to, for the unsubscribe page. Needs a
/// valid unsubscribe token for the same address, since answering for any
/// address would reveal anyone's list memberships.
async fn user_groups(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<UserGroupsBody>,
) -> Result<ApiResponse<Vec<GroupInfo>>, ApiError> {
    let invalid = || ApiError::Rejected(state.i18n.tr(&lang, LINK_NOT_VALID, &[]));
    let jwt = body
        .jwt
        .as_deref()
        .filter(|j| !j.is_empty())
        .ok_or_else(invalid)?;
    let claims = unsubscribe_claims(&state, &lang, jwt).await?;
    if let Some(email) = body.email.as_deref().filter(|e| !e.is_empty())
        && !email.eq_ignore_ascii_case(&claims.email)
    {
        return Err(invalid());
    }
    let groups =
        ferropost_store::subscriptions::subscribed_groups(&state.store.pg, &claims.email).await?;
    let data = groups
        .into_iter()
        .map(|(id, name)| GroupInfo {
            id,
            name,
            description: String::new(),
            count: 0,
        })
        .collect();
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), data))
}

#[derive(Debug, Deserialize)]
struct UnsubscribeOneBody {
    #[serde(default)]
    jwt: Option<String>,
}

#[derive(Serialize)]
struct Unsubscribed {
    email: String,
    group_name: String,
    redirect_url: String,
}

/// One-click unsubscribe from the token's group, with the group's optional
/// "you're unsubscribed" mail.
async fn unsubscribe_one(
    State(state): State<AppState>,
    Lang(lang): Lang,
    VisitorLang(reader): VisitorLang,
    ApiBody(body): ApiBody<UnsubscribeOneBody>,
) -> Result<ApiResponse<Unsubscribed>, ApiError> {
    let jwt = crate::validate::required("jwt", &body.jwt)?;
    let claims = unsubscribe_claims(&state, &lang, jwt).await?;
    let pg = &state.store.pg;
    let group_id = i32::try_from(claims.group_id)
        .ok()
        .filter(|g| *g > 0)
        .ok_or_else(|| ApiError::Rejected(state.i18n.tr(&lang, LINK_NOT_VALID, &[])))?;
    let group = ferropost_store::groups::get(pg, group_id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(&lang, "Group not found", &[])))?;
    // The mail goes out once: a link can be posted again and again, and an
    // older one can be forged.
    let was_subscribed = ferropost_store::subscriptions::membership(pg, &claims.email, group_id)
        .await?
        .is_some_and(|(active, _)| active == 1);

    ferropost_store::subscriptions::unsubscribe(
        pg,
        &claims.email,
        &[group_id],
        claims.template_id,
        claims.task_id,
        now(),
    )
    .await?;

    if was_subscribed && group.send_unsubscribe_email == 1 {
        let (subject, mut html) = templates::group_mail(
            &state,
            templates::Kind::Unsubscribe,
            &reader,
            &group.unsubscribe_subject,
            &group.unsubscribe_mail_html,
        )
        .await;
        if html.contains("{{ ResubscribeLink . }}") {
            let sender = ferropost_store::subscriptions::task_sender(pg, claims.task_id)
                .await?
                .unwrap_or_default();
            let host = base_url::for_sender(&state, &sender).await;
            let token = subscribe_token(&state, &claims.email, &group.token).await?;
            let link = format!(
                "{host}/api/subscribe/confirm?token={token}&email={}",
                claims.email
            );
            html = html.replace("{{ ResubscribeLink . }}", &link);
        }
        system_mail::spawn(
            &state,
            SystemMail {
                to: claims.email.clone(),
                subject,
                html,
                confirm_url: None,
            },
        );
    }

    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, UNSUBSCRIBED, &[]),
        Unsubscribed {
            email: claims.email,
            group_name: group.name,
            redirect_url: group.unsubscribe_redirect_url,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct OneClickQuery {
    #[serde(default)]
    jwt: Option<String>,
}

/// RFC 8058 one-click unsubscribe: mailbox providers POST here (body
/// `List-Unsubscribe=One-Click`, ignored) from a campaign's
/// `List-Unsubscribe` header. Unsubscribes from the campaign's group.
///
/// The provider only looks at the HTTP status, so unlike everywhere else a
/// failure is no 200: the reader would be told it worked.
async fn one_click(state: State<AppState>, lang: Lang, query: Query<OneClickQuery>) -> Response {
    let result = one_click_unsubscribe(state, lang, query).await;
    let status = match &result {
        Ok(_) => StatusCode::OK,
        Err(ApiError::Internal(_) | ApiError::Unavailable(_)) => StatusCode::SERVICE_UNAVAILABLE,
        Err(_) => StatusCode::BAD_REQUEST,
    };
    let mut response = result.into_response();
    *response.status_mut() = status;
    response
}

async fn one_click_unsubscribe(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Query(q): Query<OneClickQuery>,
) -> Result<ApiResponse<()>, ApiError> {
    let invalid = || ApiError::Rejected(state.i18n.tr(&lang, LINK_NOT_VALID, &[]));
    let jwt = q
        .jwt
        .as_deref()
        .filter(|j| !j.is_empty())
        .ok_or_else(invalid)?;
    let claims = unsubscribe_claims(&state, &lang, jwt).await?;
    let group_id = i32::try_from(claims.group_id)
        .ok()
        .filter(|g| *g > 0)
        .ok_or_else(|| ApiError::Rejected(state.i18n.tr(&lang, LINK_NOT_VALID, &[])))?;
    ferropost_store::subscriptions::unsubscribe(
        &state.store.pg,
        &claims.email,
        &[group_id],
        claims.template_id,
        claims.task_id,
        now(),
    )
    .await?;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, UNSUBSCRIBED, &[]), ()))
}

/// The header link opened in a browser: RFC 8058 forbids unsubscribing on a
/// GET, so show the usual page, which asks first.
async fn one_click_page(Query(q): Query<OneClickQuery>) -> Response {
    match q.jwt.filter(|j| {
        !j.is_empty()
            && j.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    }) {
        Some(jwt) => redirect(&format!("/unsubscribe_new.html?jwt={jwt}")),
        None => invalid_page(),
    }
}

fn non_empty(s: &str) -> Option<String> {
    (!s.trim().is_empty()).then(|| s.to_owned())
}

async fn subscribe_token(
    state: &AppState,
    email: &str,
    group_token: &str,
) -> Result<String, ApiError> {
    let keys = state.token_keys().await?;
    Ok(issue_subscribe(
        &keys,
        SubscribeClaims {
            email: email.to_owned(),
            group_token: group_token.to_owned(),
        },
        clock::now(),
    ))
}

fn redirect(to: &str) -> Response {
    (StatusCode::FOUND, [(LOCATION, to.to_owned())]).into_response()
}

fn invalid_page() -> Response {
    redirect("/invalid.html")
}

/// The group's page if configured, else the built-in one.
fn page(custom: &str, host: &str, default: &str) -> Response {
    match non_empty(custom) {
        Some(url) => redirect(&url),
        None => redirect(&format!("{host}/{default}")),
    }
}

#[derive(Debug, Default, Deserialize)]
struct SubscribeParams {
    #[serde(default, deserialize_with = "opt_string")]
    email: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    token: Option<String>,
    /// A JSON object, or a JSON string of one (what the forms post).
    #[serde(default, deserialize_with = "attributes")]
    attribs: serde_json::Map<String, serde_json::Value>,
}

fn attributes<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<serde_json::Map<String, serde_json::Value>, D::Error> {
    Ok(match Option::<serde_json::Value>::deserialize(d)? {
        Some(serde_json::Value::Object(map)) => map,
        Some(serde_json::Value::String(raw)) => serde_json::from_str(&raw).unwrap_or_default(),
        _ => serde_json::Map::new(),
    })
}

/// Refuses a client that submits subscribe forms too fast.
pub(crate) async fn limit_client(state: &AppState, ip: ClientIp) -> Result<(), ApiError> {
    let key = format!("subscribe-client:{}", client_key(ip.0));
    let count = ferropost_store::ratelimit::count_in_window(
        &state.store.redis,
        &key,
        FORM_MAIL_WINDOW_SECS,
    )
    .await
    .map_err(|e| ApiError::Unavailable(format!("redis: {e:#}")))?;
    if count > FORM_CLIENT_MAX {
        if count == FORM_CLIENT_MAX + 1 {
            tracing::warn!(ip = %ip.0, "too many subscribe forms from this client");
        }
        return Err(ApiError::Rejected(
            "Too many requests, please try again later".to_owned(),
        ));
    }
    Ok(())
}

/// Form submission from an embedded or hosted subscribe form. Values may
/// come in the query string or the body.
async fn subscribe(
    State(state): State<AppState>,
    VisitorLang(reader): VisitorLang,
    Extension(ip): Extension<ClientIp>,
    Query(query): Query<SubscribeParams>,
    ApiBody(body): ApiBody<SubscribeParams>,
) -> Result<Response, ApiError> {
    let email = body
        .email
        .or(query.email)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let token = body.token.or(query.token).unwrap_or_default();
    let attribs = if body.attribs.is_empty() {
        query.attribs
    } else {
        body.attribs
    };
    let pg = &state.store.pg;

    let Some(group) = ferropost_store::subscriptions::group_by_token(pg, &token).await? else {
        return Ok(invalid_page());
    };
    if !is_valid_email(&email) {
        return Ok(invalid_page());
    }
    limit_client(&state, ip).await?;
    // Mailbox providers ignore letter case: without this, `VICTIM@x.com`,
    // `Victim@x.com`... would each become a contact and get the group's
    // mails.
    let email = email.to_ascii_lowercase();
    let host = base_url::global(&state).await;
    let joined = join_group(&state, &group, &email, attribs, &host, &reader).await?;
    Ok(match joined {
        Joined::Already => page(&group.already_url, &host, "already_subscribed.html"),
        Joined::Pending => page(&group.confirm_url, &host, "subscribe_confirm.html"),
        Joined::Subscribed => page(&group.success_url, &host, "subscribe_success.html"),
    })
}

/// What subscribing did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Joined {
    Already,
    /// Waiting for the double opt-in confirmation.
    Pending,
    Subscribed,
}

/// Attributes from a public form, cut to size and without `<` and `>`: they
/// can be submitted for somebody else's address, and campaigns put them into
/// the HTML as they are.
fn form_attributes(attribs: serde_json::Map<String, serde_json::Value>) -> serde_json::Value {
    limit_attributes(attribs)
        .into_iter()
        .map(|(name, value)| match value {
            serde_json::Value::String(text) => (name, text.replace(['<', '>'], "").into()),
            other => (name, other),
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Subscribes a (validated) address to a group, honouring double opt-in
/// and sending the group's mails. Attributes are cut to size, and only kept
/// for an address new to the group. Shared by the subscribe form endpoint and
/// the legacy `/subscription/form` page.
pub(crate) async fn join_group(
    state: &AppState,
    group: &ContactGroup,
    email: &str,
    attribs: serde_json::Map<String, serde_json::Value>,
    host: &str,
    reader: &str,
) -> Result<Joined, ApiError> {
    let pg = &state.store.pg;
    let attribs = form_attributes(attribs);
    let membership = ferropost_store::subscriptions::membership(pg, email, group.id).await?;
    match membership {
        Some((1, 1)) => return Ok(Joined::Already),
        // People who had left take the same path as a new subscription:
        // without confirmation, anyone could put an address back on a list.
        _ if group.double_optin == 1 => {
            // A pending row (status 0) keeps the person's current
            // subscription state until they confirm.
            ferropost_store::subscriptions::upsert_subscriber(
                pg,
                email,
                group.id,
                &attribs,
                0,
                now(),
            )
            .await?;
            send_confirmation(state, group, email, host, reader).await?;
            return Ok(Joined::Pending);
        }
        _ => {}
    }
    ferropost_store::subscriptions::upsert_subscriber(pg, email, group.id, &attribs, 1, now())
        .await?;
    ferropost_store::subscriptions::confirm(pg, email, group.id, now()).await?;
    if membership.is_none()
        && group.send_welcome_email == 1
        && may_welcome(state, group, email).await
    {
        send_welcome(state, group, email, reader).await;
    }
    Ok(Joined::Subscribed)
}

/// The inbox an address most likely belongs to: without its `+tag`, and
/// for Gmail without dots, or `victim+1@`, `victim+2@`... would each get
/// the mails.
fn inbox(email: &str) -> String {
    let email = email.to_ascii_lowercase();
    let Some((local, domain)) = email.rsplit_once('@') else {
        return email;
    };
    let name = local.split('+').next().unwrap_or_default();
    // A name that is only a tag, such as `+x@`.
    let name = if name.is_empty() { local } else { name };
    if matches!(domain, "gmail.com" | "googlemail.com") {
        format!("{}@gmail.com", name.replace('.', ""))
    } else {
        format!("{name}@{domain}")
    }
}

/// Whether this kind of mail has not been sent to the address recently.
async fn may_mail(
    state: &AppState,
    kind: &str,
    group: &ContactGroup,
    email: &str,
) -> anyhow::Result<bool> {
    let key = format!("{kind}:{}:{}", group.id, inbox(email));
    ferropost_store::ratelimit::first_in_window(&state.store.redis, &key, FORM_MAIL_WINDOW_SECS)
        .await
}

async fn send_confirmation(
    state: &AppState,
    group: &ContactGroup,
    email: &str,
    host: &str,
    reader: &str,
) -> Result<(), ApiError> {
    if !may_mail(state, "confirm", group, email)
        .await
        .map_err(|e| ApiError::Unavailable(format!("redis: {e:#}")))?
    {
        tracing::info!(%email, group = group.id, "confirmation mail already sent recently");
        return Ok(());
    }
    let token = subscribe_token(state, email, &group.token).await?;
    let (subject, html) = templates::group_mail(
        state,
        templates::Kind::Confirm,
        reader,
        &group.confirm_subject,
        &group.confirm_mail_html,
    )
    .await;
    system_mail::spawn(
        state,
        SystemMail {
            to: email.to_owned(),
            subject,
            html,
            confirm_url: Some(format!("{host}/api/subscribe/confirm?token={token}")),
        },
    );
    Ok(())
}

/// The limit on welcome mails to an address nobody confirmed. The person is
/// subscribed by now, so a failed check only costs the mail.
async fn may_welcome(state: &AppState, group: &ContactGroup, email: &str) -> bool {
    may_mail(state, "welcome", group, email)
        .await
        .unwrap_or_else(|err| {
            tracing::warn!(error = %format!("{err:#}"), "welcome mail not sent");
            false
        })
}

async fn send_welcome(state: &AppState, group: &ContactGroup, email: &str, reader: &str) {
    let (subject, html) = templates::group_mail(
        state,
        templates::Kind::Welcome,
        reader,
        &group.welcome_subject,
        &group.welcome_mail_html,
    )
    .await;
    system_mail::spawn(
        state,
        SystemMail {
            to: email.to_owned(),
            subject,
            html,
            confirm_url: None,
        },
    );
}

#[derive(Debug, Deserialize)]
struct ConfirmQuery {
    #[serde(default)]
    token: Option<String>,
}

/// Confirmation link from the double opt-in mail. Links from older installs
/// are refused: they can be forged, and asking to subscribe
/// needs no proof either, so accepting them would let anyone confirm any
/// address.
async fn confirm(
    State(state): State<AppState>,
    Lang(lang): Lang,
    VisitorLang(reader): VisitorLang,
    Query(q): Query<ConfirmQuery>,
) -> Result<Response, ApiError> {
    let keys = state.token_keys().await?;
    let Some((claims, origin)) = q.token.as_deref().and_then(|t| verify_subscribe(&keys, t)) else {
        return Ok(invalid_page());
    };
    if origin == Origin::Legacy {
        let msg = state.i18n.tr(
            &lang,
            "This confirmation link is no longer valid. Please subscribe again to get a new one.",
            &[],
        );
        let html = format!("<!DOCTYPE html><meta charset=\"utf-8\"><p>{msg}</p>");
        return Ok(public_page((StatusCode::GONE, Html(html)).into_response()));
    }
    let pg = &state.store.pg;
    let Some(group) =
        ferropost_store::subscriptions::group_by_token(pg, &claims.group_token).await?
    else {
        return Ok(invalid_page());
    };
    // Only an address that asked to subscribe can be confirmed.
    let Some((active, status)) =
        ferropost_store::subscriptions::membership(pg, &claims.email, group.id).await?
    else {
        return Ok(invalid_page());
    };
    let host = base_url::global(&state).await;
    if active == 1 && status == 1 {
        return Ok(page(&group.already_url, &host, "already_subscribed.html"));
    }
    ferropost_store::subscriptions::confirm(pg, &claims.email, group.id, now()).await?;
    if group.send_welcome_email == 1 {
        send_welcome(&state, &group, &claims.email, &reader).await;
    }
    Ok(page(&group.success_url, &host, "subscribe_success.html"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tagged_addresses_share_an_inbox() {
        assert_eq!(inbox("Ann@x.test"), "ann@x.test");
        assert_eq!(inbox("ann+1@x.test"), "ann@x.test");
        assert_eq!(inbox("a.nn@x.test"), "a.nn@x.test");
        assert_eq!(inbox("a.n.n+shop@googlemail.com"), "ann@gmail.com");
        assert_eq!(inbox("+x@x.test"), "+x@x.test");
    }

    #[test]
    fn form_attributes_carry_no_markup() {
        let submitted = serde_json::Map::from_iter([
            (
                "name".to_owned(),
                json!("<a href=\"https://evil.example\">Ann</a>"),
            ),
            ("list".to_owned(), json!(["<b>"])),
            ("age".to_owned(), json!(30)),
            ("company".to_owned(), json!("Smith & O'Brien")),
        ]);
        assert_eq!(
            form_attributes(submitted),
            json!({
                "name": "a href=\"https://evil.example\"Ann/a",
                "list": "[\"b\"]",
                "age": 30,
                "company": "Smith & O'Brien",
            })
        );
    }
}
