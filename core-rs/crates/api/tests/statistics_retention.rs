//! Old statistics are deleted, recent ones and the recipients kept.

mod common;

use common::*;
use ferropost_domain::clock;
use ferropost_jobs::statistics_retention::tidy;
use ferropost_store::maillog::{STATISTICS, set_retention_days};

#[tokio::test]
async fn statistics_retention() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    const DAY: i64 = 86_400_000;
    let now = clock::now_millis();
    for table in STATISTICS {
        for (n, days) in [800, 790, 780, 740, 100, 0].into_iter().enumerate() {
            sqlx::query(own_sql(format!(
                "INSERT INTO {table} (postfix_message_id, log_time_millis) VALUES ($1, $2)"
            )))
            .bind(format!("q{n}"))
            .bind(now - days * DAY)
            .execute(pg)
            .await
            .expect(table);
        }
    }
    sqlx::query(
        "INSERT INTO api_mail_logs (api_id, recipient, message_id, addresser, status, send_time)
         VALUES (1, 'a@x.test', 'm', 'b@x.test', 2, 1)",
    )
    .execute(pg)
    .await
    .expect("recipient");
    let left = |table: &'static str| async move {
        sqlx::query_scalar::<_, i64>(own_sql(format!("SELECT COUNT(*) FROM {table}")))
            .fetch_one(pg)
            .await
            .expect("count")
    };

    set_retention_days(pg, 0).await.expect("forever");
    assert_eq!(tidy(pg, now, 2).await.expect("tidy"), 0);
    sqlx::query("DELETE FROM bm_options WHERE name = 'statistics_days'")
        .execute(pg)
        .await
        .expect("unset");
    let tables = STATISTICS.len() as u64;
    assert_eq!(tidy(pg, now, 2).await.expect("tidy"), 4 * tables, "2 years");
    set_retention_days(pg, 90).await.expect("90 days");
    assert_eq!(tidy(pg, now, 2).await.expect("tidy"), tables);
    for table in STATISTICS {
        assert_eq!(left(table).await, 1, "{table}");
    }
    assert_eq!(left("api_mail_logs").await, 1, "unsubscribe links need it");
}
