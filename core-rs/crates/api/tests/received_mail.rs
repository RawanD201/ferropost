//! Received mail of all mailboxes: the list, a message, its attachments,
//! what may not be reached, and the operation log.

mod common;

use common::*;

const MAIL: &str = "From: Zoe <zoe@y.test>\r\nTo: ann@example.test\r\nSubject: The bill\r\n\
    MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=m\r\n\r\n\
    --m\r\nContent-Type: text/html\r\n\r\n<p>Hello</p>\r\n\
    --m\r\nContent-Type: application/pdf\r\n\
    Content-Disposition: attachment; filename=\"my bill.pdf\"\r\n\
    Content-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n--m--\r\n";

#[tokio::test]
async fn received_mail() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    sqlx::query(
        "INSERT INTO mailbox (username, password, password_encode, full_name, maildir, quota,
             local_part, domain, create_time, update_time, active)
         SELECT n || '@example.test', 'x', 'x', '', '', 0, n, 'example.test', 0, 0, 1
           FROM unnest(ARRAY['ann', 'bob']) AS n",
    )
    .execute(pg)
    .await
    .expect("mailboxes");
    let vmail = h.root.path().join("vmail-data/example.test");
    let deliver = |path: &str, mail: &str| {
        let path = vmail.join(path);
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(path, mail).expect("mail");
    };
    deliver("ann/new/300.a", MAIL);
    deliver(
        "bob/cur/200.b:2,S",
        "From: c@y.test\nSubject: Hi Bob\n\nText\n",
    );
    deliver(
        "bob/.Junk/cur/400.c:2,",
        "From: spam@y.test\nSubject: Win\n\nText\n",
    );
    // Mail set aside when a mailbox was deleted.
    deliver("old#deleted-1/cur/500.d:2,", "Subject: Old\n\nText\n");
    let app = h.app(&[]);
    let admin = bearer(&token(1, "access_token", "admin-mail"));
    let get = async |uri: &str| call(&app, uri, &[("authorization", &admin)], false).await;

    let r = get("/api/received_mail/list?page=1&page_size=2").await;
    assert_eq!(r.body["data"]["total"], 3, "{}", r.body);
    let list = &r.body["data"]["list"];
    assert_eq!(list[0]["subject"], "Win");
    assert_eq!(list[0]["folder"], "junk");
    assert_eq!(list[1]["from"], "Zoe <zoe@y.test>");
    assert_eq!(list[1]["mailbox"], "ann@example.test");
    assert_eq!(list[1]["unread"], true);
    for (query, total) in [
        ("folder=inbox", 2),
        ("mailbox=Bob@example.test", 2),
        ("mailbox=nobody@example.test", 0),
        ("keyword=BILL", 1),
        ("keyword=y.test&folder=junk", 1),
    ] {
        let r = get(&format!("/api/received_mail/list?{query}")).await;
        assert_eq!(r.body["data"]["total"], total, "{query}: {}", r.body);
    }
    let r = get("/api/received_mail/list?folder=Sent").await;
    assert_eq!(r.body["code"], 412);

    let key = "mailbox=ann@example.test&folder=inbox&id=300.a";
    let r = get(&format!("/api/received_mail/detail?{key}")).await;
    let mail = &r.body["data"];
    assert_eq!(mail["html"], "<p>Hello</p>", "{}", r.body);
    assert_eq!(mail["attachments"][0]["name"], "my bill.pdf");
    assert_eq!(mail["attachments"][0]["size"], 4);
    assert!(vmail.join("ann/new/300.a").exists(), "still unread");
    let r = send(
        &app,
        "GET",
        &format!("/api/received_mail/attachment?{key}&index=0"),
        &[("authorization", &admin)],
        None,
        false,
    )
    .await;
    assert_eq!(r.headers["content-type"], "application/octet-stream");
    assert_eq!(
        r.headers["content-disposition"],
        "attachment; filename=my%20bill.pdf"
    );
    assert_eq!(r.body, "%PDF");

    let missing = "The message is not there any more: it was moved or deleted";
    for bad in [
        "mailbox=ann@example.test&folder=junk&id=300.a",
        "mailbox=bob@example.test&folder=inbox&id=../../ann/new/300.a",
        "mailbox=old%23deleted-1@example.test&folder=inbox&id=500.d",
        "mailbox=../example.test/ann@.&folder=inbox&id=300.a",
        "mailbox=ann@example.test&folder=inbox&id=300.a&index=7",
    ] {
        let path = if bad.contains("index") {
            "attachment"
        } else {
            "detail"
        };
        let r = get(&format!("/api/received_mail/{path}?{bad}")).await;
        assert_eq!(r.body["msg"], missing, "{bad}");
    }

    let logs: Vec<String> = sqlx::query_scalar("SELECT log FROM bm_operation_logs ORDER BY id")
        .fetch_all(pg)
        .await
        .expect("log");
    assert_eq!(
        logs,
        [
            "Opened a received mail of ann@example.test: The bill",
            "Downloaded an attachment of ann@example.test: my bill.pdf",
        ]
    );
    let other = bearer(&token(2, "access_token", "other-mail"));
    let r = call(
        &app,
        "/api/received_mail/list",
        &[("authorization", &other)],
        false,
    )
    .await;
    assert_eq!(r.body["code"], 403);
}
