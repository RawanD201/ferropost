//! `/api/batch_mail/task/send_test`: one mail of a template to one address,
//! rendered even when the address is not a contact.

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::audit::LogType;
use ferropost_domain::campaigns::{add_unsubscribe_button, unsubscribe_page_url};
use ferropost_domain::contacts::is_valid_email;
use ferropost_sender::smtp::{Mailer, Outgoing, SmtpConfig, decode_mailbox_password, message_id};
use ferropost_sender::template::{RenderData, Subscriber};
use ferropost_sender::tokens::{UnsubscribeClaims, issue_unsubscribe};
use serde::{Deserialize, Serialize};

use crate::audit::Audit;
use crate::body::ApiBody;
use crate::campaigns::compose::personalise;
use crate::de::{opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/batch_mail/task/send_test", post(send_test))
}

#[derive(Debug, Deserialize, Serialize)]
struct TestBody {
    #[serde(default, deserialize_with = "opt_string")]
    addresser: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    subject: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    recipient: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    template_id: Option<i64>,
}

async fn send_test(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<TestBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let addresser = validate::required("addresser", &body.addresser)?;
    let subject = validate::required("subject", &body.subject)?;
    let recipient = validate::required("recipient", &body.recipient)?;
    let template_id = validate::id("template_id", body.template_id)?;
    if !is_valid_email(recipient) {
        return Err(ApiError::Validation(format!(
            "The recipient value `{recipient}` is not a valid email address"
        )));
    }
    let pg = &state.store.pg;
    let sender_failed = |why: String| {
        ApiError::Rejected(
            state
                .i18n
                .tr(&lang, "create email sender failed: : {}", &[&why]),
        )
    };
    let encoded = ferropost_store::mailboxes::encoded_password(pg, addresser)
        .await?
        .ok_or_else(|| {
            sender_failed(format!(
                "password not found for {addresser}, set a new password for this mailbox"
            ))
        })?;
    let password = decode_mailbox_password(&encoded).map_err(|e| sender_failed(e.to_string()))?;
    let template = ferropost_store::templates::get(pg, template_id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(&lang, "Template not found", &[])))?;

    let content = add_unsubscribe_button(&template.content)
        .replace("__UNSUBSCRIBE_URL__", "{{ UnsubscribeURL . }}");
    let base = crate::base_url::global(&state).await;
    let keys = state.token_keys().await?;
    let jwt = issue_unsubscribe(
        &keys,
        UnsubscribeClaims {
            email: recipient.to_owned(),
            template_id: template_id.into(),
            task_id: 0,
            group_id: 0,
        },
        chrono::Utc::now().timestamp(),
    );
    let subscriber = match ferropost_store::subscriptions::first_contact(pg, recipient).await? {
        Some((attribs, active, status)) => {
            Subscriber::from_contact(recipient, &attribs, active, status)
        }
        None => Subscriber {
            email: recipient.to_owned(),
            ..Subscriber::default()
        },
    };
    let data = RenderData {
        subscriber: Some(subscriber),
        unsubscribe_url: unsubscribe_page_url(&base, &jwt, recipient, 0),
        ..RenderData::default()
    };
    let mut rng = rand::make_rng::<rand::rngs::StdRng>();
    let html = personalise(&content, &data, &mut rng);
    let rendered_subject = personalise(subject, &data, &mut rng);

    let mailer = Mailer::new(&SmtpConfig {
        host: state.config.smtp_host.clone(),
        port: state.config.smtp_port,
        username: addresser.to_owned(),
        password,
    })
    .map_err(|e| sender_failed(format!("{e:#}")))?;
    mailer
        .send(&Outgoing {
            message_id: message_id(addresser),
            from_email: addresser.to_owned(),
            from_name: None,
            to: vec![recipient.to_owned()],
            subject: rendered_subject.clone(),
            html,
            headers: Vec::new(),
            attachments: std::sync::Arc::default(),
        })
        .await
        .map_err(|e| {
            ApiError::Rejected(state.i18n.tr(
                &lang,
                "send email to {} failed: {}",
                &[&recipient, &format!("{e:#}")],
            ))
        })?;
    audit
        .record(
            LogType::Task,
            &format!("Send test email :{rendered_subject}to{recipient} successfully"),
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "send email successfully", &[]),
        (),
    ))
}
