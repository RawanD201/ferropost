//! Return addresses of forwarded mail: which senders get one, that it stays
//! the same, and that unused ones go.

use sqlx::PgPool;

async fn return_address(pg: &PgPool, sender: &str) -> Option<String> {
    sqlx::query_scalar("SELECT forward_sender($1, 'mx.host.test')")
        .bind(sender)
        .fetch_one(pg)
        .await
        .expect("forward_sender")
}

#[tokio::test]
async fn return_addresses() {
    let Ok(url) = std::env::var("FERROPOST_TEST_DATABASE_URL") else {
        eprintln!("skipped: FERROPOST_TEST_DATABASE_URL is not set");
        return;
    };
    let pg = PgPool::connect(&url).await.expect("connect");
    for sql in ["DROP SCHEMA public CASCADE", "CREATE SCHEMA public"] {
        sqlx::query(sql).execute(&pg).await.expect(sql);
    }
    ferropost_store::migrate(&pg).await.expect("migrations");
    let run = async |sql: &'static str| {
        sqlx::query(sql).execute(&pg).await.expect(sql);
    };

    assert_eq!(
        return_address(&pg, "a@else.test").await,
        None,
        "no domain receives mail here"
    );
    run(
        "INSERT INTO domain (domain, a_record, create_time, receives_mail) VALUES
         ('sends.test', 'mail.sends.test', 1, 0), ('old.test', 'mail.old.test', 2, 1),
         ('shop.test', 'mail.shop.test', 3, 1)",
    )
    .await;
    run(
        "INSERT INTO alias_domain (alias_domain, target_domain) VALUES ('shop2.test', 'shop.test')",
    )
    .await;

    // This server's own senders keep their address, and so do bounces.
    for own in [
        "a@sends.test",
        "A@Shop.test",
        "a@mail.old.test",
        "a@shop2.test",
        "double-bounce@mx.host.test",
        "",
        "<>",
        "@else.test",
        "else.test",
    ] {
        assert_eq!(return_address(&pg, own).await, None, "{own:?}");
    }

    let first = return_address(&pg, "a@else.test").await.expect("address");
    assert!(
        first.starts_with("bounce-") && first.ends_with("@old.test"),
        "{first}"
    );
    assert_eq!(
        return_address(&pg, "a@else.test").await,
        Some(first.clone())
    );
    assert_eq!(return_address(&pg, &first).await, None, "never twice");
    assert_ne!(
        return_address(&pg, "b@else.test").await,
        Some(first.clone())
    );
    // A quoted local part may hold an `@`.
    assert!(
        return_address(&pg, r#""x@shop.test"@else.test"#)
            .await
            .is_some()
    );

    // A domain that forwards goes first.
    run("INSERT INTO alias (address, goto, domain) VALUES ('fw@shop.test', 'o@out.test', 'shop.test')")
        .await;
    let now = return_address(&pg, "a@else.test").await.expect("address");
    assert_eq!(now, first.replace("@old.test", "@shop.test"));

    run("UPDATE forwarded_senders SET used_at = now() - interval '31 days'").await;
    return_address(&pg, "a@else.test").await;
    let gone = ferropost_store::maillog::delete_old_forwards(&pg)
        .await
        .expect("delete");
    assert_eq!(gone, 2, "the one just used stays");
}
