//! Permission checks for authenticated API routes.

use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use ferropost_domain::rbac::route_info;
use ferropost_domain::roles::Role;

use crate::auth::CurrentUser;
use crate::envelope::ApiError;
use crate::state::AppState;

/// Route layer that runs after [`crate::auth::require_auth`]: a role of the
/// console says itself what it allows. Other roles, of older installs, have
/// their permissions in the database, named after the path.
pub async fn require_permission(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let user = req
        .extensions()
        .get::<CurrentUser>()
        .cloned()
        .ok_or_else(|| ApiError::Unauthorized(String::new()))?;

    if user.is_admin() {
        return Ok(next.run(req).await);
    }

    let read = matches!(*req.method(), Method::GET | Method::HEAD);
    if user
        .roles
        .iter()
        .filter_map(|name| Role::from_name(name))
        .any(|role| role.allows(read, req.uri().path()))
    {
        return Ok(next.run(req).await);
    }

    let route = route_info(req.uri().path());
    if !route.is_complete() {
        tracing::warn!(
            path = req.uri().path(),
            "no permission mapping for path; denying"
        );
        return Err(ApiError::Forbidden);
    }

    let granted = state
        .caches
        .permissions
        .try_get_with((user.account_id, route.clone()), async {
            ferropost_store::rbac::has_permission(&state.store.pg, user.account_id, &route).await
        })
        .await
        .map_err(|e| anyhow::anyhow!("permission check: {e:#}"))?;

    if granted {
        Ok(next.run(req).await)
    } else {
        Err(ApiError::Forbidden)
    }
}
