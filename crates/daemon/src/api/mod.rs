//! The HTTP API and the Prototype listener, built from `ROUTES` (API-1).
//!
//! Every route is one `ROUTES` entry; [`router`] mounts each on its
//! listener, and [`dispatch`] hands it to its one handler,
//! `api/<id>.rs`'s `handle` (the Prototype route's is `crate::prototype`'s,
//! on its own listener). No route is added by hand: a new `RouteId` fails
//! to compile until [`dispatch`] names its handler.
//!
//! Every request, routed or not, passes here once, in this order:
//!
//! 1. **The gate** (`gate::admit`, ticket 42), on everything: no route skips it.
//! 2. **Cross-origin** (API-3): a preflight is answered only for the page's
//!    origin (or a test instance's dev origin); every POST is a write in
//!    API-3's sense (a JSON POST; the check keys on the method) and needs
//!    `Origin` exactly one of those and `Content-Type: application/json`,
//!    else 403 `origin`: a wrong `Content-Type` is the same cross-origin
//!    defence (a form or a beacon from another site), so it shares the code.
//! 3. **The device session** (`session::authorise`, ticket 43), which also
//!    takes a ticket on the ticket routes and lets the pairing routes by.
//! 4. **The handler**, as a task of its own: a panic answers 500 `internal`
//!    and ends only that request (RS-6).
//!
//! **The test-only header** ([`TEST_HEADER`]) is read in exactly one
//! place, `test_hook`, and only when `Instance::is_test()` is true: on a live
//! instance it is never parsed and has no effect.
//!
//! Every response carries `cache-control: no-store` and `vary: origin`, and
//! CORS answers only an allowed origin (API-5). Every response of the
//! Prototype listener, a refusal of the gate or the ticket included, also
//! carries ADR 0005's sandbox policy and `nosniff`
//! (`prototype::sandbox_headers`). A refusal is an [`error::Refusal`], whose
//! status `api/error.rs` chooses.

pub mod error;

pub mod abandon;
pub mod ask_allow;
pub mod ask_answer;
pub mod devices;
pub mod display;
pub mod document;
pub mod effort;
pub mod events;
pub mod events_ticket;
pub mod hello;
pub mod home;
pub mod image;
pub mod media_ticket;
pub mod pair_code;
pub mod pair_info;
pub mod pair_redeem;
pub mod presence;
pub mod project_icon;
pub mod push_settings;
pub mod revoke;
pub mod room;
pub mod secret;
pub mod secret_replace;
pub mod send;
pub mod settle;
pub mod staged;
pub mod unsettle;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;

use agent_flow_schema::error::Reason;
use agent_flow_schema::routes::{ErrorCode, Listener, Method, ROUTES, Route, RouteId, RouteParam};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{FromRequestParts, RawPathParams, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, MethodRouter};
use http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_MAX_AGE, CACHE_CONTROL, CONTENT_TYPE, ORIGIN, VARY,
};
use http::request::Parts;
use http::{HeaderMap, HeaderValue, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::net::TcpListener;

pub use crate::api::error::Refusal;
use crate::session::Caller;
use crate::{Daemon, DaemonError};

/// The largest request body read, in bytes.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// The headers a preflight allows: the JSON body's type and the device
/// session's proof (ticket 43).
pub const ALLOWED_HEADERS: &str = "content-type, dpop";

/// How long a browser may keep a preflight's answer, in seconds.
pub const PREFLIGHT_MAX_AGE: &str = "600";

/// The media type every write's body has.
pub const JSON: &str = "application/json";

/// The test-only request header, read only by `test_hook` and only on a
/// test instance (never parsed on a live one): `panic` panics inside the
/// request's task, `deadline=<name>,<ms>` arms a named deadline that does
/// nothing but log its firing, and `cancel=<name>` cancels one.
pub const TEST_HEADER: &str = "x-agent-flow-test";

/// One request, as its handler takes it.
#[derive(Debug)]
pub struct Request {
    /// Its route.
    pub route: &'static Route,
    /// Its method, URI, headers and extensions (the peer's address among them).
    pub parts: Parts,
    /// Its path parameters, URL-decoded.
    pub params: Params,
    /// Its body: empty on a GET, at most [`MAX_BODY_BYTES`].
    pub body: Bytes,
    /// Who sent it, as the gate and the device session found.
    pub caller: Caller,
}

impl Request {
    /// The path parameter `name`, parsed; refused `invalid` when it is not one.
    pub fn param<T>(&self, name: RouteParam) -> Result<T, Refusal>
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        let raw = self
            .params
            .get(name)
            .ok_or_else(|| Refusal::new(ErrorCode::Invalid, format!("no {name} in the path")))?;
        raw.parse()
            .map_err(|err| Refusal::new(ErrorCode::Invalid, format!("the {name}: {err}")))
    }

    /// The body as `T`; refused `invalid` with the reason, its values left out.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, Refusal> {
        serde_json::from_slice(&self.body).map_err(|err| {
            Refusal::new(
                ErrorCode::Invalid,
                format!("the body: {}", Reason::from_serde(&err)),
            )
        })
    }

    /// The query string as `T` (absent reads as empty); refused `invalid`.
    pub fn query<T: DeserializeOwned>(&self) -> Result<T, Refusal> {
        axum::extract::Query::<T>::try_from_uri(&self.parts.uri)
            .map(|query| query.0)
            .map_err(|_| Refusal::new(ErrorCode::Invalid, "the query is not this route's"))
    }
}

/// A request's path parameters, by name, URL-decoded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params(Vec<(RouteParam, String)>);

impl Params {
    /// The value of `name`, as sent.
    pub fn get(&self, name: RouteParam) -> Option<&str> {
        self.0
            .iter()
            .find(|(param, _)| *param == name)
            .map(|(_, value)| value.as_str())
    }
}

/// A 200 answer with `value` as its JSON body.
pub fn json<T: Serialize>(value: &T) -> Response {
    axum::Json(value).into_response()
}

/// A 200 answer with a compiled `value` (home, an effort's model, a room's
/// view) as its JSON body. It is written out on the blocking pool (RS-7),
/// where the value is then dropped and what it held goes back to the system
/// (`agent_flow_store::memory`; RS-9, ticket 41): the compile's own release
/// ran while its result still stood, and a home read's result is megabytes
/// that glibc would keep resident until the next compile.
pub async fn json_compiled<T: Serialize + Send + 'static>(value: T) -> Result<Response, Refusal> {
    tokio::task::spawn_blocking(move || {
        let answer = json(&value);
        drop(value);
        agent_flow_store::memory::release_freed();
        answer
    })
    .await
    .map_err(|_| Refusal::internal())
}

/// A listener's name, as a log or a failure line names it.
pub const fn listener_name(which: Listener) -> &'static str {
    match which {
        Listener::Api => "the API",
        Listener::Prototype => "the Prototype listener",
    }
}

/// Serves one listener's routes until it fails.
pub async fn serve(
    daemon: Arc<Daemon>,
    listener: TcpListener,
    which: Listener,
) -> Result<(), DaemonError> {
    axum::serve(
        listener,
        router(daemon, which).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .map_err(|err| DaemonError::Serve {
        what: listener_name(which),
        reason: Reason::from(err.to_string()),
    })
}

/// What a request reached.
#[derive(Debug, Clone, Copy)]
enum Target {
    /// A route.
    Route(&'static Route),
    /// A preflight for this route's path.
    Preflight(&'static Route),
    /// This route's path, asked with a method none of its routes takes.
    WrongMethod(&'static Route),
    /// No route.
    Nothing,
}

/// The router of one listener, built from `ROUTES`: each path its methods,
/// its preflight and its wrong-method refusal, and a refusal for any other path.
pub fn router(daemon: Arc<Daemon>, which: Listener) -> Router {
    let mut paths: BTreeMap<&'static str, Vec<&'static Route>> = BTreeMap::new();
    for route in ROUTES.iter().filter(|route| route.listener == which) {
        paths.entry(route.path).or_default().push(route);
    }
    let mut router = Router::new();
    for (path, routes) in paths {
        let mut methods: MethodRouter<Arc<Daemon>> = MethodRouter::new();
        for &route in &routes {
            let filter = match route.method {
                Method::Get => MethodFilter::GET,
                Method::Post => MethodFilter::POST,
            };
            methods = methods.on(
                filter,
                move |State(daemon): State<Arc<Daemon>>, request: axum::extract::Request| {
                    answer(daemon, which, Target::Route(route), request)
                },
            );
        }
        let Some(&first) = routes.first() else {
            continue;
        };
        let methods = methods
            .options(
                move |State(daemon): State<Arc<Daemon>>, request: axum::extract::Request| {
                    answer(daemon, which, Target::Preflight(first), request)
                },
            )
            .fallback(
                move |State(daemon): State<Arc<Daemon>>, request: axum::extract::Request| {
                    answer(daemon, which, Target::WrongMethod(first), request)
                },
            );
        router = router.route(&axum_path(path), methods);
    }
    router
        .fallback(
            move |State(daemon): State<Arc<Daemon>>, request: axum::extract::Request| {
                answer(daemon, which, Target::Nothing, request)
            },
        )
        .with_state(daemon)
}

/// The methods the routes at `route`'s path take, on its listener: `GET, POST`.
fn methods_of(route: &Route) -> String {
    ROUTES
        .iter()
        .filter(|other| other.path == route.path && other.listener == route.listener)
        .map(|other| <&str>::from(other.method))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `/api/efforts/:effort` as axum writes it, `/api/efforts/{effort}`.
fn axum_path(pattern: &str) -> String {
    pattern
        .split('/')
        .map(|segment| match segment.strip_prefix(':') {
            Some(name) => format!("{{{name}}}"),
            None => segment.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Dropping a JoinHandle detaches the task. Stop a disconnected home's
/// read before it schedules more Settled rows. Writes must still finish.
struct CancelHome(tokio::task::AbortHandle);

impl Drop for CancelHome {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Answers one request on listener `which`: the pipeline as a task of its
/// own, whose panic answers `internal`, then the headers every response
/// carries, and on the Prototype listener ADR 0005's sandbox policy and
/// `nosniff` on every answer, its refusals included.
async fn answer(
    daemon: Arc<Daemon>,
    which: Listener,
    target: Target,
    request: axum::extract::Request,
) -> Response {
    let origin = allowed_origin(&daemon, request.headers());
    let task = crate::spawn_task(pipeline(Arc::clone(&daemon), target, request));
    let _cancel = matches!(target, Target::Route(route) if route.id == RouteId::Home)
        .then(|| CancelHome(task.abort_handle()));
    let mut response = match task.await {
        Ok(response) => response,
        // A panic ended the task; main's panic hook printed its one line (RS-6).
        Err(_) => Refusal::internal().into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(VARY, HeaderValue::from_static("origin"));
    if let Some(origin) = origin {
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    if which == Listener::Prototype {
        crate::prototype::sandbox_headers(&daemon.instance, headers);
    }
    let route: &str = match target {
        Target::Route(route) => route.id.into(),
        Target::Preflight(_) => "preflight",
        Target::WrongMethod(_) => "wrong-method",
        Target::Nothing => "no-route",
    };
    tracing::debug!(route, status = response.status().as_u16(), "answered");
    response
}

/// The gate, cross-origin, the session and the handler, in that order.
async fn pipeline(
    daemon: Arc<Daemon>,
    target: Target,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    match through(daemon, target, parts, body).await {
        Ok(response) => response,
        Err(refusal) => refusal.into_response(),
    }
}

async fn through(
    daemon: Arc<Daemon>,
    target: Target,
    mut parts: Parts,
    body: Body,
) -> Result<Response, Refusal> {
    let admitted = crate::gate::admit(&daemon, &parts).await?;
    let route = match target {
        Target::Nothing => {
            return Err(Refusal::new(
                ErrorCode::NotFound,
                format!("no route {} {}", parts.method, parts.uri.path()),
            ));
        }
        Target::WrongMethod(route) => {
            return Err(Refusal::new(
                ErrorCode::Invalid,
                format!("{} takes {}", parts.uri.path(), methods_of(route)),
            ));
        }
        Target::Preflight(route) => return preflight(&daemon, &parts, route),
        Target::Route(route) => route,
    };
    test_hook(&daemon, &parts);
    if route.method == Method::Post {
        write_checks(&daemon, &parts.headers)?;
    }
    let caller = crate::session::authorise(&daemon, route, &parts, admitted).await?;
    let params = RawPathParams::from_request_parts(&mut parts, &())
        .await
        .map_err(|_| Refusal::new(ErrorCode::Invalid, "the path is not UTF-8"))?;
    let params = Params(
        params
            .iter()
            .filter_map(|(name, value)| Some((name.parse().ok()?, value.to_owned())))
            .collect(),
    );
    let body = match route.method {
        Method::Get => Bytes::new(),
        Method::Post => axum::body::to_bytes(body, MAX_BODY_BYTES)
            .await
            .map_err(|_| {
                Refusal::new(
                    ErrorCode::Invalid,
                    format!("a body is at most {MAX_BODY_BYTES} bytes"),
                )
            })?,
    };
    dispatch(
        daemon,
        Request {
            route,
            parts,
            params,
            body,
            caller,
        },
    )
    .await
}

/// Each route to its one handler (API-1).
async fn dispatch(daemon: Arc<Daemon>, request: Request) -> Result<Response, Refusal> {
    match request.route.id {
        RouteId::Hello => hello::handle(daemon, request).await,
        RouteId::Home => home::handle(daemon, request).await,
        RouteId::Effort => effort::handle(daemon, request).await,
        RouteId::Room => room::handle(daemon, request).await,
        RouteId::Document => document::handle(daemon, request).await,
        RouteId::Image => image::handle(daemon, request).await,
        RouteId::ProjectIcon => project_icon::handle(daemon, request).await,
        RouteId::MediaTicket => media_ticket::handle(daemon, request).await,
        RouteId::Devices => devices::handle(daemon, request).await,
        RouteId::EventsTicket => events_ticket::handle(daemon, request).await,
        RouteId::Events => events::handle(daemon, request).await,
        RouteId::Staged => staged::handle(daemon, request).await,
        RouteId::Send => send::handle(daemon, request).await,
        RouteId::AskAnswer => ask_answer::handle(daemon, request).await,
        RouteId::AskAllow => ask_allow::handle(daemon, request).await,
        RouteId::Secret => secret::handle(daemon, request).await,
        RouteId::SecretReplace => secret_replace::handle(daemon, request).await,
        RouteId::Settle => settle::handle(daemon, request).await,
        RouteId::Unsettle => unsettle::handle(daemon, request).await,
        RouteId::Abandon => abandon::handle(daemon, request).await,
        RouteId::Display => display::handle(daemon, request).await,
        RouteId::Presence => presence::handle(daemon, request).await,
        RouteId::PushSettings => push_settings::handle(daemon, request).await,
        RouteId::PairCode => pair_code::handle(daemon, request).await,
        RouteId::Revoke => revoke::handle(daemon, request).await,
        RouteId::PairInfo => pair_info::handle(daemon, request).await,
        RouteId::PairRedeem => pair_redeem::handle(daemon, request).await,
        RouteId::Prototype => crate::prototype::handle(daemon, request).await,
    }
}

/// The request's `Origin`, when CORS answers it: the page's, or a test
/// instance's dev origin.
fn allowed_origin(daemon: &Daemon, headers: &HeaderMap) -> Option<HeaderValue> {
    let origin = headers.get(ORIGIN)?;
    let text = origin.to_str().ok()?;
    let instance = &daemon.instance;
    let allowed =
        text == instance.page_origin() || instance.dev_origins().iter().any(|dev| dev == text);
    allowed.then(|| origin.clone())
}

/// API-3's write checks: the page's `Origin` and a JSON body.
fn write_checks(daemon: &Daemon, headers: &HeaderMap) -> Result<(), Refusal> {
    if allowed_origin(daemon, headers).is_none() {
        return Err(Refusal::new(
            ErrorCode::Origin,
            "a write needs the page's Origin",
        ));
    }
    let json = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case(JSON));
    if json {
        Ok(())
    } else {
        Err(Refusal::new(
            ErrorCode::Origin,
            format!("a write needs Content-Type: {JSON}"),
        ))
    }
}

/// A preflight: answered only for an allowed origin.
fn preflight(daemon: &Daemon, parts: &Parts, route: &Route) -> Result<Response, Refusal> {
    if allowed_origin(daemon, &parts.headers).is_none() {
        return Err(Refusal::new(
            ErrorCode::Origin,
            "CORS answers only the page's origin",
        ));
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    if let Ok(methods) = HeaderValue::from_str(&methods_of(route)) {
        headers.insert(ACCESS_CONTROL_ALLOW_METHODS, methods);
    }
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(ALLOWED_HEADERS),
    );
    headers.insert(
        ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static(PREFLIGHT_MAX_AGE),
    );
    Ok(response)
}

/// [`TEST_HEADER`]'s one reader, on a test instance alone. Its panic is the
/// one RS-6's Seam 1 case drives (a recorded RS-3 exception for ticket 41).
#[expect(
    clippy::panic,
    reason = "test-instance-only panic hook (x-agent-flow-test), never reached on a live instance"
)]
fn test_hook(daemon: &Daemon, parts: &Parts) {
    if !daemon.instance.is_test() {
        return;
    }
    let Some(value) = parts
        .headers
        .get(TEST_HEADER)
        .and_then(|value| value.to_str().ok())
    else {
        return;
    };
    if value == "panic" {
        panic!("a test panic");
    }
    if let Some((name, millis)) = value
        .strip_prefix("deadline=")
        .and_then(|rest| rest.split_once(','))
        && let Ok(millis) = millis.parse::<u64>()
    {
        daemon.deadlines.arm_after(
            name,
            std::time::Duration::from_millis(millis),
            |_daemon| async {},
        );
    }
    if let Some(name) = value.strip_prefix("cancel=") {
        daemon.deadlines.cancel(name);
    }
}
