//! Deleting the contacts a filter finds.

mod common;

use common::*;
use serde_json::json;

#[tokio::test]
async fn delete_by_filter() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let app = h.app(&[]);
    let admin = bearer(&token(1, "access_token", "admin-filter"));
    sqlx::query("INSERT INTO bm_contact_groups (id, name) VALUES (77, 'old addresses')")
        .execute(&h.store.pg)
        .await
        .expect("group");
    sqlx::query(
        "INSERT INTO bm_contacts (id, email, group_id, active, status, create_time)
         SELECT 9000 + i, 'old' || i || '@filter.test', 77, (i > 3)::int, 1, 1
           FROM generate_series(1, 5) i",
    )
    .execute(&h.store.pg)
    .await
    .expect("contacts");
    sqlx::query(
        "INSERT INTO bm_contact_tags (contact_id, tag_id, create_time) VALUES (9001, 1, 1)",
    )
    .execute(&h.store.pg)
    .await
    .expect("tag");
    let left = async || -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM bm_contacts WHERE group_id = 77")
            .fetch_one(&h.store.pg)
            .await
            .expect("count")
    };
    let delete = async |body| {
        post(&app, "/api/contact/delete_filtered", &admin, body)
            .await
            .body
    };

    // No filter, or the console's words for "any": nothing is deleted.
    let r = delete(json!({"expected": 5})).await;
    assert_eq!(r["msg"], "Choose a filter first", "{r}");
    let any = json!({"group_id": 0, "keyword": "", "active": -1, "last_active_status": -1,
                     "time_interval": 0, "tags": "", "expected": 5});
    assert_eq!(delete(any).await["code"], 412);
    let r = delete(json!({"group_id": 77})).await;
    assert_eq!(r["success"], false, "without the number seen: {r}");

    // The list changed since the person looked at it.
    let r = delete(json!({"group_id": 77, "active": 0, "expected": 2})).await;
    assert_eq!(r["code"], 409, "{r}");
    assert_eq!(left().await, 5);

    let r =
        delete(json!({"group_id": 77, "active": 0, "keyword": "filter.test", "expected": 3})).await;
    assert_eq!(r["data"]["deleted_count"], 3, "{r}");
    assert_eq!(left().await, 2);
    let tags: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM bm_contact_tags WHERE contact_id = 9001")
            .fetch_one(&h.store.pg)
            .await
            .expect("tags");
    assert_eq!(tags, 0);
}
