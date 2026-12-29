//! Console users: managing them, what each role may do, changing one's own
//! password, and that changes end or narrow open sessions at once.

mod common;

use axum::Router;
use common::*;
use serde_json::{Value, json};

const PASSWORD: &str = "Corr3ct-horse";

async fn sign_in(app: &Router, username: &str, password: &str) -> Value {
    let body = json!({"username": username, "password": password});
    send(app, "POST", "/api/login", &[], Some(body), false)
        .await
        .body
}

async fn session(app: &Router, username: &str, password: &str) -> String {
    let body = sign_in(app, username, password).await;
    bearer(body["data"]["token"].as_str().expect("signed in"))
}

async fn fetch(app: &Router, uri: &str, auth: &str) -> Value {
    call(app, uri, &[("authorization", auth)], false).await.body
}

#[tokio::test]
async fn users_and_roles() {
    let Some(h) = Harness::start().await else {
        return;
    };
    let pg = &h.store.pg;
    let state = h.state(&[("ADMIN_USERNAME", "admin"), ("ADMIN_PASSWORD", PASSWORD)]);
    ferropost_api::bootstrap::admin_account(&state)
        .await
        .expect("administrator");
    let app = ferropost_api::app(state.clone());
    let admin = session(&app, "admin", PASSWORD).await;
    let admin = admin.as_str();
    let create = async |auth: &str, username: &str, password: &str, role: &str| {
        let body = json!({"username": username, "password": password, "role": role});
        post(&app, "/api/account/create", auth, body).await.body["msg"].clone()
    };

    // --- Adding ----------------------------------------------------------------
    for (username, password, role, msg) in [
        (
            "ab",
            PASSWORD,
            "viewer",
            "The username needs 4 to 32 letters, numbers or underscores",
        ),
        (
            "anna",
            "short",
            "viewer",
            "The password needs at least 8 characters",
        ),
        ("anna", PASSWORD, "owner", "Choose a role"),
        (
            "Admin",
            PASSWORD,
            "viewer",
            "The username Admin is already in use",
        ),
        ("anna", PASSWORD, "marketing", "User saved"),
        ("mike", PASSWORD, "mail_server", "User saved"),
        ("vera", PASSWORD, "viewer", "User saved"),
        ("adam", PASSWORD, "admin", "User saved"),
    ] {
        assert_eq!(create(admin, username, password, role).await, msg);
    }
    let users = fetch(&app, "/api/account/list", admin).await["data"].clone();
    let user = |name: &str| {
        let list = users.as_array().expect("list");
        list.iter()
            .find(|u| u["username"] == name)
            .expect(name)
            .clone()
    };
    let id = |name: &str| user(name)["id"].clone();
    assert_eq!(user("admin")["main"], true);
    assert_eq!(user("anna")["role"], "marketing");
    assert_eq!(user("anna")["last_login"], 0);
    assert!(!users.to_string().contains("$2"), "no password hashes");

    // --- What each may do ----------------------------------------------------------
    let anna = session(&app, "anna", PASSWORD).await;
    let mike = session(&app, "mike", PASSWORD).await;
    let vera = session(&app, "vera", PASSWORD).await;
    let me = fetch(&app, "/api/account/me", &anna).await;
    assert_eq!(me["data"]["role"], "marketing");
    assert_eq!(me["data"]["username"], "anna");
    assert_eq!(me["data"]["pages"][1], "/market");
    let me = fetch(&app, "/api/account/me", admin).await;
    assert_eq!(me["data"]["pages"], json!(["/"]));
    for (uri, allowed) in [
        ("/api/tags/list?group_id=1", [true, false, true]),
        ("/api/batch_mail/api/list", [true, false, false]),
        ("/api/domains/all", [true, true, true]),
        ("/api/mail_bcc/list", [false, true, false]),
        ("/api/settings/get_version", [true, true, true]),
        ("/api/settings/get_system_config", [false, false, false]),
        ("/api/operation_log/list", [false, false, false]),
        ("/api/webhooks/list", [false, false, false]),
        ("/api/account/list", [false, false, false]),
    ] {
        for (auth, allowed) in [&anna, &mike, &vera].into_iter().zip(allowed) {
            let body = fetch(&app, uri, auth).await;
            assert_eq!(body["code"] != 403, allowed, "{uri}: {body}");
        }
    }
    let body = json!({"name": "New"});
    let r = post(&app, "/api/contact/group/delete", &vera, body.clone()).await;
    assert_eq!(r.body["code"], 403, "a viewer changes nothing");
    let r = post(&app, "/api/contact/group/delete", &anna, body).await;
    assert_ne!(r.body["code"], 403);
    for auth in [&anna, &mike, &vera] {
        let r = post(
            &app,
            "/api/account/update",
            auth,
            json!({"id": id("anna"), "role": "admin", "active": true}),
        )
        .await;
        assert_eq!(r.body["code"], 403, "nobody promotes themselves");
    }

    // --- An API token cannot manage users ------------------------------------------
    ferropost_api::bootstrap::api_token(&state)
        .await
        .expect("token");
    let token: String = sqlx::query_scalar("SELECT value FROM bm_options WHERE name = 'API_TOKEN'")
        .fetch_one(pg)
        .await
        .expect("token");
    let token = bearer(&token);
    assert_eq!(
        fetch(&app, "/api/tags/all?group_id=1", &token).await["code"],
        0
    );
    assert_eq!(fetch(&app, "/api/account/list", &token).await["code"], 403);
    let r = post(
        &app,
        "/api/account/create",
        &token,
        json!({"username": "ghost", "password": PASSWORD, "role": "admin"}),
    )
    .await;
    assert_eq!(r.body["code"], 403);

    // --- Protected accounts --------------------------------------------------------
    let adam = session(&app, "adam", PASSWORD).await;
    for (auth, target, msg) in [
        (
            adam.as_str(),
            "admin",
            "The main administrator can only be changed in the general settings",
        ),
        (&adam, "adam", "You cannot change your own user here"),
    ] {
        for path in ["update", "delete", "two_step_off"] {
            let body = json!({"id": id(target), "role": "viewer", "active": false});
            let r = post(&app, &format!("/api/account/{path}"), auth, body).await;
            assert_eq!(r.body["msg"], msg, "{path}");
        }
    }

    // --- Changes reach open sessions --------------------------------------------------
    let update = async |name: &str, body: Value| {
        let mut body = body;
        body["id"] = id(name);
        let r = post(&app, "/api/account/update", admin, body).await;
        assert_eq!(r.body["msg"], "User saved", "{}", r.body);
    };
    update("anna", json!({"role": "viewer", "active": true})).await;
    let body = fetch(&app, "/api/batch_mail/api/list", &anna).await;
    assert_eq!(body["code"], 403, "the new role counts at once");
    update("anna", json!({"role": "marketing", "active": false})).await;
    assert_eq!(fetch(&app, "/api/account/me", &anna).await["code"], 401);
    assert_eq!(
        sign_in(&app, "anna", PASSWORD).await["msg"],
        "Invalid username or password"
    );
    ferropost_store::tokens::clear_login_failures(&h.store.redis, "0.0.0.0")
        .await
        .expect("clear");
    update(
        "mike",
        json!({"role": "mail_server", "active": true, "password": "An0ther-horse"}),
    )
    .await;
    assert_eq!(fetch(&app, "/api/account/me", &mike).await["code"], 401);

    // --- Two-step sign-in turned off for someone ------------------------------------
    ferropost_store::two_step::begin(pg, id("vera").as_i64().expect("id"), "ABC", 1)
        .await
        .expect("begin");
    sqlx::query("UPDATE account_two_step SET enabled = 1")
        .execute(pg)
        .await
        .expect("on");
    let list = fetch(&app, "/api/account/list", admin).await;
    let on: Vec<&Value> = list["data"]
        .as_array()
        .expect("list")
        .iter()
        .filter(|u| u["two_step"] == true)
        .collect();
    assert_eq!(on.len(), 1);
    assert_eq!(on[0]["username"], "vera");
    let r = post(
        &app,
        "/api/account/two_step_off",
        admin,
        json!({"id": id("vera")}),
    )
    .await;
    assert_eq!(r.body["msg"], "Two-step sign-in is off");

    // --- One's own password ------------------------------------------------------------
    let own = async |auth: &str, old: &str, new: &str| {
        let body = json!({"password": old, "new_password": new});
        post(&app, "/api/account/password", auth, body).await.body["msg"].clone()
    };
    assert_eq!(
        own(&vera, "wrong", "N3w-password").await,
        "The password is wrong"
    );
    assert_eq!(
        own(&vera, PASSWORD, "short").await,
        "The password needs at least 8 characters"
    );
    let r = post(&app, "/api/session/renew", &vera, json!({})).await;
    let renewed = bearer(r.body["data"]["token"].as_str().expect("token"));
    assert_eq!(fetch(&app, "/api/account/me", &renewed).await["code"], 0);
    assert_eq!(
        own(&vera, PASSWORD, "N3w-password").await,
        "Password changed, please sign in again"
    );
    for token in [&vera, &renewed] {
        assert_eq!(fetch(&app, "/api/account/me", token).await["code"], 401);
    }
    session(&app, "vera", "N3w-password").await;
    // The main administrator's is in `.env` too, or a restart would undo it.
    assert_eq!(
        own(admin, PASSWORD, "N3w-password").await,
        "Password changed, please sign in again"
    );
    assert_eq!(
        state.config.env.get("ADMIN_PASSWORD").as_deref(),
        Some("N3w-password")
    );
    let admin = session(&app, "admin", "N3w-password").await;

    // --- Deleting --------------------------------------------------------------------------
    let r = post(
        &app,
        "/api/account/delete",
        &admin,
        json!({"id": id("adam")}),
    )
    .await;
    assert_eq!(r.body["msg"], "User deleted", "{}", r.body);
    assert_eq!(fetch(&app, "/api/account/me", &adam).await["code"], 401);
    let r = post(
        &app,
        "/api/account/delete",
        &admin,
        json!({"id": id("adam")}),
    )
    .await;
    assert_eq!(r.body["msg"], "The user does not exist");
}
