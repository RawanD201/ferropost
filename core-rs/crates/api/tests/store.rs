//! Queries whose rules only show against a real database.

mod common;

use common::*;
use ferropost_store::{abnormal, domains, mailboxes, options, subscriptions};

async fn count(pg: &sqlx::PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(own_sql(sql))
        .fetch_one(pg)
        .await
        .unwrap_or_else(|err| panic!("{sql}: {err}"))
}

async fn run(pg: &sqlx::PgPool, sql: &str) {
    sqlx::raw_sql(own_sql(sql))
        .execute(pg)
        .await
        .unwrap_or_else(|err| panic!("{sql}: {err}"));
}

#[tokio::test]
async fn store() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;

    // --- Secrets: one value for everyone, never an empty one ------------
    let (a, b) = tokio::join!(
        options::get_or_init(pg, "secret_x", "one"),
        options::get_or_init(pg, "secret_x", "two"),
    );
    let first = a.expect("first");
    assert_eq!(first, b.expect("second"));
    let again = options::get_or_init(pg, "secret_x", "three").await;
    assert_eq!(again.expect("again"), first);
    options::set(pg, "secret_x", "").await.expect("empty");
    let filled = options::get_or_init(pg, "secret_x", "four").await;
    assert_eq!(filled.expect("filled"), "four");

    // --- The default sending domain, which older installs hold as JSON ---
    options::set(pg, options::DEFAULT_SENDER_DOMAIN, "\"old.test\"")
        .await
        .expect("default");
    let default = subscriptions::default_sender_domain(pg).await;
    assert_eq!(default.expect("read").as_deref(), Some("old.test"));
    run(pg, "INSERT INTO domain (domain) VALUES ('old.test')").await;
    let removed = domains::delete(pg, "old.test").await.expect("delete");
    assert!(removed.expect("existed").was_default);

    // --- Mailboxes --------------------------------------------------------
    run(
        pg,
        "INSERT INTO domain (domain, current_usage) VALUES ('full.test', 0), ('empty.test', 99);
         INSERT INTO mailbox (username, password, password_encode, full_name, maildir, local_part, domain)
         SELECT u, '', '', '', u || '/', split_part(u, '@', 1), 'full.test'
           FROM unnest(ARRAY['Foo@full.test', 'FOO@full.test', 'Bar@full.test', 'low@full.test', 'Low@full.test']) u",
    )
    .await;
    assert_eq!(mailboxes::normalise_case(pg).await.expect("case"), 2);
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT username FROM mailbox WHERE domain = 'full.test' AND username = LOWER(username) ORDER BY 1",
    )
    .fetch_all(pg)
    .await
    .expect("names");
    assert_eq!(names, ["bar@full.test", "foo@full.test", "low@full.test"]);
    mailboxes::store_usage(pg, &[("bar@full.test".to_owned(), 7)])
        .await
        .expect("usage");
    let usage = "SELECT current_usage FROM domain WHERE domain = ";
    assert_eq!(count(pg, &format!("{usage}'full.test'")).await, 7);
    assert_eq!(count(pg, &format!("{usage}'empty.test'")).await, 0);

    // --- Contacts ---------------------------------------------------------
    run(
        pg,
        "INSERT INTO bm_contact_groups (id, name) VALUES (901, 'g901'), (902, 'g902');
         INSERT INTO bm_contacts (id, email, group_id, active) VALUES (9001, 'ann@x.test', 901, 1), (9002, 'bob@x.test', 901, 1);
         INSERT INTO bm_tags (id, group_id, name) VALUES (91, 901, 't');
         INSERT INTO bm_contact_tags (contact_id, tag_id) VALUES (9001, 91), (9002, 91)",
    )
    .await;
    // Only groups the address is in are recorded, and each once.
    for _ in 0..2 {
        subscriptions::unsubscribe(pg, "ann@x.test", &[901, 902, 777], 0, 0, 5)
            .await
            .expect("unsubscribe");
    }
    let records = "SELECT COUNT(*) FROM unsubscribe_records WHERE email = 'ann@x.test'";
    assert_eq!(count(pg, records).await, 1);

    let gone = ["ann@x.test".to_owned(), "nobody@x.test".to_owned()];
    let removed = abnormal::remove_from_group(pg, 901, &gone).await;
    assert_eq!(removed.expect("remove"), 1);
    let tags = "SELECT COUNT(*) FROM bm_contact_tags WHERE tag_id = 91";
    assert_eq!(count(pg, tags).await, 1, "only the other contact's");

    // --- Bounces ----------------------------------------------------------
    run(
        pg,
        "INSERT INTO mailstat_send_mails (postfix_message_id, recipient, status, description, log_time_millis)
         VALUES ('A1', 'gone@x.test', 'bounced', 'no such user', 2000),
                ('A2', repeat('a', 400) || '@x.test', 'bounced', 'too long', 2000)",
    )
    .await;
    assert_eq!(
        abnormal::bounced_between(pg, 1, 3).await.expect("bounces"),
        [("gone@x.test".to_owned(), "no such user".to_owned())]
    );

    // --- Letter case --------------------------------------------------------
    subscriptions::upsert_subscriber(pg, "Case@x.test", 902, &serde_json::json!({}), 1, 1)
        .await
        .expect("subscribe");
    subscriptions::unsubscribe(pg, "case@X.test", &[902], 0, 0, 2)
        .await
        .expect("leave");
    let membership = |email: &'static str| async move {
        subscriptions::membership(pg, email, 902)
            .await
            .expect("membership")
    };
    assert_eq!(membership("case@x.test").await, Some((0, 1)));
    subscriptions::upsert_subscriber(pg, "case@x.test", 902, &serde_json::json!({}), 1, 3)
        .await
        .expect("subscribe again");
    subscriptions::confirm(pg, "case@x.test", 902, 3)
        .await
        .expect("confirm");
    assert_eq!(membership("CASE@x.test").await, Some((1, 1)));
    assert_eq!(membership("other@x.test").await, None);
    assert_eq!(
        count(pg, "SELECT COUNT(*) FROM bm_contacts WHERE group_id = 902").await,
        1,
        "one contact whatever the letter case"
    );
}
