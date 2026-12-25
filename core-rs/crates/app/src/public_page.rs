//! The pages subscribers see.

use axum::http::{HeaderValue, header};
use axum::response::Response;
use ferropost_domain::web::PUBLIC_PAGE_POLICY;

/// The page runs Ferropost's own scripts only, whatever is written into it.
pub fn public_page(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(PUBLIC_PAGE_POLICY),
    );
    response
}
