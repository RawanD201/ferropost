//! Both senders when things go wrong: the mail server is down, refuses a
//! recipient for now or drops the session after taking a message, the
//! database refuses a write, and recipients leave while their mail waits.

mod common;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use ferropost_api::AppState;
use ferropost_api::access_log::AccessLog;
use ferropost_domain::clock;
use ferropost_store::campaigns::{self as store, TaskChanges, UpdateRefused};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

const SENDER: &str = "news@example.test";

/// Stands between the senders and the sink. While down it closes every
/// session at once. A recipient containing `defer` is refused with a 450
/// the first time, and after a message to one containing `lost` the
/// session ends without an answer.
#[derive(Clone, Default)]
struct Gate {
    up: Arc<AtomicBool>,
    /// Everyone is refused with a 451, as while Rspamd restarts.
    busy: Arc<AtomicBool>,
    deferred: Arc<Mutex<HashSet<String>>>,
}

impl Gate {
    async fn start(&self, sink: u16) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind gate");
        let port = listener.local_addr().expect("addr").port();
        let gate = self.clone();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                if gate.up.load(Ordering::SeqCst) {
                    let gate = gate.clone();
                    tokio::spawn(async move {
                        let _ = gate.session(client, sink).await;
                    });
                }
            }
        });
        port
    }

    async fn session(&self, client: TcpStream, sink: u16) -> std::io::Result<()> {
        let server = TcpStream::connect(("127.0.0.1", sink)).await?;
        let (read, mut to_client) = client.into_split();
        let (answers, mut to_server) = server.into_split();
        let (mut commands, mut answers) = (BufReader::new(read), BufReader::new(answers));
        let (mut line, mut lost, mut data) = (String::new(), false, false);
        relay_answer(&mut answers, &mut to_client).await?;
        loop {
            line.clear();
            if commands.read_line(&mut line).await? == 0 {
                return Ok(());
            }
            if data && line != ".\r\n" {
                to_server.write_all(line.as_bytes()).await?;
                continue;
            }
            let upper = line.to_ascii_uppercase();
            if !data && upper.starts_with("RCPT TO:") {
                if self.busy.load(Ordering::SeqCst) {
                    to_client.write_all(b"451 4.7.1 try later\r\n").await?;
                    continue;
                }
                lost |= upper.contains("LOST");
                if upper.contains("DEFER")
                    && self
                        .deferred
                        .lock()
                        .expect("deferred")
                        .insert(upper.clone())
                {
                    to_client.write_all(b"450 4.7.1 try later\r\n").await?;
                    continue;
                }
            }
            to_server.write_all(line.as_bytes()).await?;
            if data && lost {
                // The sink has stored the message once it answers.
                let mut answer = String::new();
                answers.read_line(&mut answer).await?;
                return Ok(());
            }
            relay_answer(&mut answers, &mut to_client).await?;
            data = !data && upper == "DATA\r\n";
        }
    }
}

/// Copies one answer, all its lines.
async fn relay_answer(
    from: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
    to: &mut tokio::net::tcp::OwnedWriteHalf,
) -> std::io::Result<()> {
    loop {
        let mut line = String::new();
        if from.read_line(&mut line).await? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        to.write_all(line.as_bytes()).await?;
        if line.as_bytes().get(3) != Some(&b'-') {
            return Ok(());
        }
    }
}

fn mails_to(h: &Harness, to: &str) -> usize {
    h.smtp
        .mails()
        .iter()
        .filter(|m| m.to.iter().any(|t| t == to))
        .count()
}

async fn scalar(h: &Harness, sql: &str) -> i64 {
    sqlx::query_scalar(own_sql(sql))
        .fetch_one(&h.store.pg)
        .await
        .expect(sql)
}

async fn execute(h: &Harness, sql: &str) {
    sqlx::query(own_sql(sql))
        .execute(&h.store.pg)
        .await
        .expect(sql);
}

/// Waits until the count is `want`. The sender of API mail waits up to a
/// minute when the mail server was down for long, as on a busy computer.
async fn until(h: &Harness, sql: &str, want: i64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(120) {
        if scalar(h, sql).await == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{sql} never became {want}: {}", scalar(h, sql).await);
}

#[tokio::test]
async fn delivery_problems() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let gate = Gate::default();
    let port = gate.start(h.smtp.port).await.to_string();
    let config = config(
        &h.core_dir(),
        &std::env::var("FERROPOST_TEST_DATABASE_URL").expect("db url"),
        &std::env::var("FERROPOST_TEST_REDIS_URL").expect("redis url"),
        &[
            ("FERROPOST_RUST_JOBS", "campaigns,api_mail"),
            ("FERROPOST_SMTP_PORT", &port),
        ],
    );
    let state =
        AppState::with_access_log(config, h.store.clone(), AccessLog::disabled()).expect("state");
    let app = ferropost_api::app(state.clone());
    let admin = bearer(&token(1, "access_token", "admin-delivery"));
    let auth = admin.as_str();
    let (_, encoded) = ferropost_sender::smtp::mailbox_credentials("pw").expect("credentials");
    let now = clock::now();

    for sql in [
        "INSERT INTO domain (domain, create_time, active) VALUES ('example.test', 100, 1)",
        "INSERT INTO bm_options (name, value) VALUES
            ('reverse_proxy_domain', 'https://news.example.test'),
            ('ferropost_token_secret', 'test-secret')",
        "INSERT INTO email_templates (id, temp_name, content) VALUES (1, 'News', '<body><p>Hi</p></body>')",
        "INSERT INTO bm_contacts (email, group_id, active, status) VALUES
            ('ok@x.test', 1, 1, 1), ('defer@x.test', 1, 1, 1), ('lost@x.test', 1, 1, 1),
            ('left@x.test', 1, 1, 1), ('removed@x.test', 1, 1, 1), ('Later@X.test', 1, 1, 1),
            ('Blocked@X.test', 1, 1, 1), ('Twice@x.test', 1, 1, 1), ('twice@x.test', 1, 0, 1)",
        "INSERT INTO abnormal_recipient (recipient, count, description) VALUES ('blocked@x.test', 3, 'x')",
        "INSERT INTO api_templates (id, api_key, api_name, template_id, subject, addresser, group_id)
            VALUES (1, 'key', 'Shop', 1, 'Order', 'news@example.test', 2)",
    ] {
        execute(&h, sql).await;
    }
    for (user, password) in [(SENDER, encoded.as_str()), ("broken@example.test", "zz")] {
        sqlx::query(
            "INSERT INTO mailbox (username, password, password_encode, full_name, maildir, local_part, domain)
             VALUES ($1, 'x', $2, '', '', split_part($1, '@', 1), 'example.test')",
        )
        .bind(user)
        .bind(password)
        .execute(&h.store.pg)
        .await
        .expect("mailbox");
    }
    sync_sequences(&h.store).await;

    let create = |start: i64| {
        json!({
            "addresser": SENDER, "subject": "News", "template_id": 1, "group_id": 1,
            "start_time": start, "threads": 2, "unsubscribe": 1,
        })
    };
    let r = post(&app, "/api/batch_mail/task/create", auth, create(now)).await;
    let id = r.body["data"]["id"].as_i64().expect("id");
    let recipients = format!("SELECT recipient_count::bigint FROM email_tasks WHERE id = {id}");
    assert_eq!(
        scalar(&h, &recipients).await,
        6,
        "blocked and unsubscribed in any letter case are left out"
    );

    // An edit prepared before the campaign started must not rebuild its queue.
    let r = post(
        &app,
        "/api/batch_mail/task/create",
        auth,
        create(now + 3600),
    )
    .await;
    let other = r.body["data"]["id"].as_i64().expect("id") as i32;
    let stale = store::get(&h.store.pg, other)
        .await
        .expect("get")
        .expect("task");
    execute(
        &h,
        &format!("UPDATE email_tasks SET task_process = 1 WHERE id = {other}"),
    )
    .await;
    let changes = TaskChanges {
        tag_ids: Some(vec![1]),
        ..TaskChanges::default()
    };
    let refused = store::update(&h.store.pg, &stale, &changes, |_| true, now as i32)
        .await
        .expect("update");
    assert_eq!(refused, Err(UpdateRefused::Running));
    assert_eq!(
        scalar(
            &h,
            &format!("SELECT COUNT(*) FROM recipient_info WHERE task_id = {other}")
        )
        .await,
        6
    );
    // A warmup campaign has its limits from the moment it exists.
    let mut warm = create(now + 3600);
    warm["warmup"] = json!(1);
    let r = post(&app, "/api/batch_mail/task/create", auth, warm).await;
    let warm = r.body["data"]["id"].as_i64().expect("id") as i32;
    assert_eq!(
        store::warmup_ip(&h.store.pg, warm).await.expect("ip"),
        Some("198.51.100.1".to_owned())
    );
    let r = post(
        &app,
        "/api/batch_mail/task/update",
        auth,
        json!({"task_id": warm, "warmup": 0}),
    )
    .await;
    assert_eq!(r.body["code"], 0, "{}", r.body);
    assert_eq!(store::warmup_ip(&h.store.pg, warm).await.expect("ip"), None);

    for to in ["api-ok@x.test", "api-defer@x.test", "api-left@x.test"] {
        let r = send(
            &app,
            "POST",
            "/api/batch_mail/api/send",
            &[("x-api-key", "key")],
            Some(json!({"recipient": to})),
            false,
        )
        .await;
        assert_eq!(r.body["code"], 0, "{}", r.body);
    }

    // Everything below happens while the mail waits.
    for sql in [
        "UPDATE bm_contacts SET active = 0 WHERE email IN ('left@x.test', 'api-left@x.test')",
        "DELETE FROM bm_contacts WHERE email = 'removed@x.test'",
        "INSERT INTO abnormal_recipient (recipient, count, description) VALUES ('later@x.test', 3, 'x')",
        "INSERT INTO api_mail_logs (api_id, recipient, message_id, addresser, status, send_time)
            VALUES (1, 'api-broken@x.test', 'b1@example.test', 'broken@example.test', 0, 0)",
        // The database refuses to record that a message was sent.
        "CREATE FUNCTION refuse_sent() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF NEW.is_sent = 1 THEN RAISE EXCEPTION 'disk full'; END IF;
             RETURN NEW;
         END $$",
        "CREATE TRIGGER refuse_sent BEFORE UPDATE ON recipient_info
            FOR EACH ROW EXECUTE FUNCTION refuse_sent()",
    ] {
        execute(&h, sql).await;
    }

    // --- The mail server is down: nothing is lost ------------------------------
    let spawn = || {
        let (stop, stop_rx) = tokio::sync::watch::channel(false);
        let mut jobs = ferropost_api::campaigns::spawn(&state, stop_rx.clone());
        jobs.extend(ferropost_api::api_mail::spawn(&state, stop_rx));
        (stop, jobs)
    };
    let (stop, jobs) = spawn();
    let state_of = |to: &str| {
        format!(
            "SELECT is_sent::bigint FROM recipient_info WHERE task_id = {id} AND recipient = '{to}'"
        )
    };
    for left_out in ["left@x.test", "removed@x.test", "Later@X.test"] {
        until(&h, &state_of(left_out), 4).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(h.smtp.mails().is_empty());
    assert_eq!(
        scalar(
            &h,
            "SELECT (SELECT COUNT(*) FROM recipient_info WHERE is_sent = 3)
                  + (SELECT COUNT(*) FROM api_mail_logs WHERE status = 3
                      AND recipient NOT IN ('api-left@x.test', 'api-broken@x.test'))"
        )
        .await,
        0,
        "an outage fails nobody"
    );

    // --- It is back ------------------------------------------------------------
    gate.up.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while mails_to(&h, "ok@x.test") == 0 && start.elapsed() < Duration::from_secs(120) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(mails_to(&h, "ok@x.test"), 1);
    assert_eq!(scalar(&h, &state_of("ok@x.test")).await, 2, "not recorded");
    execute(&h, "DROP TRIGGER refuse_sent ON recipient_info").await;
    until(&h, &state_of("ok@x.test"), 1).await;
    until(&h, &state_of("lost@x.test"), 3).await;
    let api_state =
        |to: &str| format!("SELECT status::bigint FROM api_mail_logs WHERE recipient = '{to}'");
    until(&h, &api_state("api-ok@x.test"), 2).await;
    until(&h, &api_state("api-left@x.test"), 3).await;
    until(&h, &api_state("api-broken@x.test"), 3).await;

    // Refused for now: waiting for the next try, not failed.
    let waiting = now + 30;
    until(
        &h,
        &format!(
            "SELECT (SELECT COUNT(*) FROM recipient_info WHERE recipient = 'defer@x.test'
                        AND task_id = {id} AND is_sent = 0 AND sent_time > {waiting})
                  + (SELECT COUNT(*) FROM api_mail_logs WHERE recipient = 'api-defer@x.test'
                        AND status = 0 AND send_time > {waiting})"
        ),
        2,
    )
    .await;
    let _ = stop.send(true);
    for job in jobs {
        job.await.expect("job");
    }
    execute(
        &h,
        "UPDATE recipient_info SET sent_time = 0 WHERE is_sent = 0",
    )
    .await;
    execute(
        &h,
        "UPDATE api_mail_logs SET send_time = 0 WHERE status = 0",
    )
    .await;
    let (stop, jobs) = spawn();
    until(
        &h,
        &format!("SELECT task_process::bigint FROM email_tasks WHERE id = {id}"),
        2,
    )
    .await;
    until(&h, &api_state("api-defer@x.test"), 2).await;
    let _ = stop.send(true);
    for job in jobs {
        job.await.expect("job");
    }

    for to in [
        "ok@x.test",
        "defer@x.test",
        "lost@x.test",
        "api-ok@x.test",
        "api-defer@x.test",
    ] {
        assert_eq!(mails_to(&h, to), 1, "{to} exactly once");
    }
    for to in [
        "left@x.test",
        "removed@x.test",
        "Later@X.test",
        "Blocked@X.test",
        "Twice@x.test",
        "api-left@x.test",
        "api-broken@x.test",
    ] {
        assert_eq!(mails_to(&h, to), 0, "{to}");
    }
    assert_eq!(
        scalar(&h, &recipients).await,
        3,
        "people left out no longer count as recipients"
    );

    // --- Everyone is refused for a moment: the campaign waits, unpaused ---------
    // The group has one address twice, in different letter case.
    execute(
        &h,
        "INSERT INTO bm_contact_groups (id, name) VALUES (3, 'Many')",
    )
    .await;
    execute(
        &h,
        "INSERT INTO bm_contacts (email, group_id, active, status)
         SELECT 'many' || i || '@x.test', 3, 1, 1 FROM generate_series(1, 40) i
         UNION ALL SELECT 'Many1@X.test', 3, 1, 1",
    )
    .await;
    gate.busy.store(true, Ordering::SeqCst);
    let mut many = create(now);
    many["group_id"] = json!(3);
    let r = post(&app, "/api/batch_mail/task/create", auth, many).await;
    let id = r.body["data"]["id"].as_i64().expect("id");
    let put_off = format!(
        "SELECT COUNT(*) FROM recipient_info WHERE task_id = {id} AND is_sent = 0 AND sent_time > 0"
    );
    let (stop, jobs) = spawn();
    let start = Instant::now();
    while scalar(&h, &put_off).await < 10 && start.elapsed() < Duration::from_secs(120) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let refused = scalar(&h, &put_off).await;
    assert!((10..20).contains(&refused), "{refused} tried");
    assert_eq!(
        scalar(
            &h,
            &format!("SELECT (task_process * 10 + pause)::bigint FROM email_tasks WHERE id = {id}")
        )
        .await,
        10,
        "sending, not paused"
    );
    gate.busy.store(false, Ordering::SeqCst);
    // Everyone not refused so far. One more may have been since the count.
    until(
        &h,
        &format!(
            "SELECT COUNT(*) FROM recipient_info WHERE task_id = {id}
                AND (is_sent = 1 OR is_sent = 0 AND sent_time > 0)"
        ),
        40,
    )
    .await;
    assert!(scalar(&h, &put_off).await <= refused + 1);
    let _ = stop.send(true);
    for job in jobs {
        job.await.expect("job");
    }

    // --- An hourly limit spreads the messages -----------------------------------
    execute(
        &h,
        "INSERT INTO bm_contact_groups (id, name) VALUES (4, 'Slow')",
    )
    .await;
    execute(
        &h,
        "INSERT INTO bm_contacts (email, group_id, active, status)
         SELECT 'slow' || i || '@x.test', 4, 1, 1 FROM generate_series(1, 4) i",
    )
    .await;
    let mut slow = create(now);
    slow["group_id"] = json!(4);
    slow["emails_per_hour"] = json!(3600);
    let r = post(&app, "/api/batch_mail/task/create", auth, slow).await;
    let id = r.body["data"]["id"].as_i64().expect("id");
    let start = Instant::now();
    let (stop, jobs) = spawn();
    let sent = format!("SELECT COUNT(*) FROM recipient_info WHERE task_id = {id} AND is_sent = 1");
    until(&h, &sent, 4).await;
    let took = start.elapsed();
    assert!(took > Duration::from_secs(3), "4 in {took:?}");
    let _ = stop.send(true);
    for job in jobs {
        job.await.expect("job");
    }
}
