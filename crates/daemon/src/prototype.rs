//! The Prototype listener (ADR 0005, 0012; spec "Cross-origin"): the
//! Prototype file a room Record names, by effort, room and version, on its
//! own port, on a ticket from `media-ticket`, with `frame-ancestors` for
//! the page's origin and ADR 0005's sandbox CSP. [`handle`] is the
//! `prototype` route's one handler (API-1), mounted from `ROUTES` on the
//! Prototype listener by `crate::api`.
//!
//! It also holds the media answers the `image`, `project-icon` and
//! `media-ticket` handlers call (API-4), because an image and a Prototype
//! share them: [`mint`], a ticket for one image or one Prototype and the URL
//! that uses it; [`image`], an image with its own sandbox CSP (ADR 0012);
//! and [`project_icon`], a Project's icon from the project cache (ADR 0043).
//! Store reads the file and keeps its copy (`agent_flow_store::media`, C11)
//! or the icon's bytes (`agent_flow_store::project_cache`); here it is only
//! read on the blocking pool and answered with its headers.
//!
//! **Headers.** Every answer of the Prototype listener, served or refused,
//! the gate's and the ticket's refusals included, carries [`sandbox_policy`]
//! and `nosniff`: `crate::api` adds [`sandbox_headers`] to each. Every
//! answer of [`image`], served or refused, carries [`IMAGE_POLICY`] and
//! `nosniff`, and a served image its exact type. Neither carries ADR 0012's ETag or
//! `cache-control: no-cache`: every answer to the page is `no-store`
//! (`crate::api`, API-5). An image carries no `Cross-Origin-Resource-Policy:
//! same-origin`: the page is another site, and its `<img>` must load it; the
//! ticket, which only the page's signed request mints, keeps it the page's.
//!
//! A copy that fails to land is logged as one line naming the effort, never
//! the path (RS-11); the answer stands. The listener arms no timer (RS-8): a
//! ticket lapses by its stamp.

use std::sync::Arc;

use agent_flow_schema::model::WebLink;
use agent_flow_schema::routes::{
    ErrorCode, Media, MediaTicketResponse, RouteId, RouteParam, route,
};
use agent_flow_schema::vocab::{EffortId, PrototypeVersion, RoomNumber};
use agent_flow_store::instance::Instance;
use agent_flow_store::media::{self, ImageType, MediaError, Served};
use agent_flow_store::project_cache::{self, IconError};
use axum::response::{IntoResponse, Response};
use http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use http::{HeaderMap, HeaderValue};

use crate::api::{Refusal, Request};
use crate::session::Caller;
use crate::{Base, Daemon, StartError, tickets};

/// An image's own policy (ADR 0012): opened on its own, an SVG runs
/// nothing and has an opaque origin, and no site may frame it.
pub const IMAGE_POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox";

/// ADR 0005's sandbox policy, before its `frame-ancestors`.
const SANDBOX_POLICY: &str = "sandbox allow-scripts allow-forms; default-src 'none'; \
     script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; \
     font-src data:; form-action 'none'; base-uri 'none'";

/// The sandbox policy when the page's origins make no header value: no
/// site may frame it at all (fail closed).
const SANDBOX_FRAMED_BY_NONE: &str = "sandbox allow-scripts allow-forms; default-src 'none'; \
     script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; \
     font-src data:; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

/// The `Cross-Origin-Resource-Policy` header, which `http` names no constant for.
const CROSS_ORIGIN_RESOURCE_POLICY: &str = "cross-origin-resource-policy";

/// The longest ticket text an `AccessTicket` takes (schema: 16 to 128).
const MAX_TICKET_CHARS: usize = 128;

/// A Prototype's type: one self-contained HTML page.
const PROTOTYPE_TYPE: &str = "text/html; charset=utf-8";

/// What the Prototype listener holds.
#[derive(Debug, Default)]
pub struct Prototypes {}

/// Builds the state before anything listens; an `Err` refuses the start.
pub async fn start(base: &Base<'_>) -> Result<Prototypes, StartError> {
    let _ = base;
    Ok(Prototypes::default())
}

/// Its own long-running work, spawned once every subsystem has started:
/// none, it answers requests only.
pub async fn serve(daemon: Arc<Daemon>) {
    let _ = daemon;
}

/// `prototype`: the Prototype file, on a ticket. `crate::api` adds the
/// sandbox policy to its answer, served or refused.
pub async fn handle(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    let effort: EffortId = request.param(RouteParam::Effort)?;
    let room: RoomNumber = request.param(RouteParam::Room)?;
    let version: u32 = request.param(RouteParam::Version)?;
    let version = PrototypeVersion::try_from(version)
        .map_err(|err| Refusal::new(ErrorCode::Invalid, format!("the version: {err}")))?;
    let logged = effort.clone();
    let served = blocking(&daemon, move |instance| {
        media::read_prototype(instance, &effort, &room, version)
    })
    .await?
    .map_err(refused)?;
    Ok(([(CONTENT_TYPE, PROTOTYPE_TYPE)], kept(&logged, served)).into_response())
}

/// Adds ADR 0005's sandbox policy, framed by the page's origin alone (and a
/// test instance's dev origins), and `nosniff`: what every answer of the
/// Prototype listener carries. Should the origins make no header value, no
/// site may frame it.
pub fn sandbox_headers(instance: &Instance, headers: &mut HeaderMap) {
    let policy = HeaderValue::from_str(&sandbox_policy(instance))
        .unwrap_or_else(|_| HeaderValue::from_static(SANDBOX_FRAMED_BY_NONE));
    headers.insert(CONTENT_SECURITY_POLICY, policy);
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
}

/// ADR 0005's sandbox policy with `frame-ancestors` for the page's origin.
pub fn sandbox_policy(instance: &Instance) -> String {
    let mut ancestors = vec![instance.page_origin()];
    ancestors.extend(instance.dev_origins().iter().map(String::as_str));
    format!("{SANDBOX_POLICY}; frame-ancestors {}", ancestors.join(" "))
}

/// `image`: the image `image` names in `effort`, with its type. Served or
/// refused, the answer carries the image policy and `nosniff`.
pub async fn image(daemon: &Daemon, effort: EffortId, image: String) -> Result<Response, Refusal> {
    let logged = effort.clone();
    let read = blocking(daemon, move |instance| {
        media::read_image(instance, &effort, &image)
    })
    .await
    .and_then(|read| read.map_err(refused));
    Ok(image_answer(
        read.map(|image| (image.kind, kept(&logged, image.served))),
    ))
}

/// `project-icon`: the icon the path's `project` and `hash` name, read from
/// the project cache now. Served or refused, the answer carries the image
/// policy and `nosniff`, and `Cross-Origin-Resource-Policy: same-origin`.
pub async fn project_icon(
    daemon: &Daemon,
    project: String,
    hash: String,
) -> Result<Response, Refusal> {
    let read = blocking(daemon, move |instance| {
        project_cache::read_icon(instance, &project, &hash)
    })
    .await
    .and_then(|read| read.map_err(icon_refused));
    let mut response = image_answer(read);
    response.headers_mut().insert(
        CROSS_ORIGIN_RESOURCE_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    Ok(response)
}

/// The one image header policy (ADR 0012), which both image routes answer
/// with: a served image's exact type, and on every answer, served or
/// refused, [`IMAGE_POLICY`] and `nosniff`. [`project_icon`] adds
/// `Cross-Origin-Resource-Policy: same-origin` on top (ADR 0043), which an
/// effort's image must not carry (the module doc).
fn image_answer(read: Result<(ImageType, Vec<u8>), Refusal>) -> Response {
    let mut response = match read {
        Ok((kind, bytes)) => ([(CONTENT_TYPE, kind.media_type())], bytes).into_response(),
        Err(refusal) => refusal.into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(IMAGE_POLICY),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// An icon refusal, with its kind's code and its line, which names no path.
fn icon_refused(err: IconError) -> Refusal {
    Refusal::of_kind(err.kind(), err)
}

/// The served bytes, after logging a copy that failed to land (RS-11: the
/// effort and why, never the path).
fn kept(effort: &EffortId, served: Served) -> Vec<u8> {
    if let Some(reason) = &served.copy_failed {
        tracing::warn!(effort = %effort, reason = %reason, "a media copy failed");
    }
    served.bytes
}

/// `media-ticket`: a ticket for `media` of `effort`, for the device whose
/// signed request `caller` is, and the URL it opens: the `image` route on
/// the API, or the `prototype` route on the Prototype listener's origin.
pub fn mint(
    daemon: &Daemon,
    caller: &Caller,
    effort: &EffortId,
    media: &Media,
) -> Result<MediaTicketResponse, Refusal> {
    let instance = &daemon.instance;
    let (id, origin, values) = match media {
        Media::Image { image } => (
            RouteId::Image,
            instance.serve_url().map(str::to_owned),
            vec![
                (RouteParam::Effort, effort.to_string()),
                (RouteParam::Image, image.to_string()),
            ],
        ),
        Media::Prototype { room, version } => (
            RouteId::Prototype,
            instance.prototype_url(),
            vec![
                (RouteParam::Effort, effort.to_string()),
                (RouteParam::Room, room.to_string()),
                (RouteParam::Version, version.to_string()),
            ],
        ),
    };
    let origin = origin.map_err(|err| Refusal::new(ErrorCode::Unavailable, err.to_string()))?;
    let path = values
        .iter()
        .fold(route(id).path.to_owned(), |path, (param, value)| {
            path.replace(&format!(":{param}"), value)
        });
    // Every parameter of the route is filled: a `ROUTES` path and `Media`
    // that disagree are agent-flow's own fault, never a URL with a hole.
    if path.contains(':') {
        return Err(Refusal::internal());
    }
    let too_long = || {
        Refusal::new(
            ErrorCode::Invalid,
            "the media's URL is longer than a link may be",
        )
    };
    // Checked with the longest ticket first, so a refused call mints nothing.
    let longest = "A".repeat(MAX_TICKET_CHARS);
    WebLink::try_from(format!("{origin}{path}?ticket={longest}")).map_err(|_| too_long())?;
    let minted = tickets::mint(daemon, caller, tickets::Scope::new(id, path.as_str()))?;
    let url = WebLink::try_from(format!("{origin}{path}?ticket={}", minted.ticket))
        .map_err(|_| too_long())?;
    Ok(MediaTicketResponse {
        ticket: minted.ticket,
        expires_at: minted.expires_at,
        url,
    })
}

/// A media refusal, with its kind's code and its line, which names no path.
fn refused(err: MediaError) -> Refusal {
    Refusal::of_kind(err.kind(), err)
}

/// Runs a store read on the blocking pool, off the one runtime thread.
async fn blocking<T, F>(daemon: &Daemon, read: F) -> Result<T, Refusal>
where
    F: FnOnce(&Instance) -> T + Send + 'static,
    T: Send + 'static,
{
    let instance = daemon.instance.clone();
    tokio::task::spawn_blocking(move || read(&instance))
        .await
        .map_err(|_| Refusal::internal())
}
