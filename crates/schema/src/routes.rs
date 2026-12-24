//! The API, frozen (API-1): every route is one entry in [`ROUTES`], with its
//! id, method, path pattern, request and response types, kind, listener and
//! authorisation. The daemon builds its router from it, one handler per id
//! (`crates/daemon/src/api/<id>.rs`), and the `export_bindings` test writes
//! it into `web/src/generated/routes.ts`, the only place the page builds a
//! path from (VW-3). Every body type here derives `ts_rs::TS` and exports
//! (GEN-1).
//!
//! **Authorisation.** The gate covers every route (ADR 0005). Behind it,
//! every route takes the device session (a signed request, ADR 0034)
//! except: the two pairing routes, which take a Pairing code instead, and
//! the routes an `<img>`, an `<iframe>` or an `EventSource` loads, which take
//! a short-lived ticket a signed request minted (the ticket carries that
//! session). [`Route::skips_session`] is the pairing routes' flag (API-2).
//! A Project's icon is fetched by the page's signed client and drawn from
//! memory (ADR 0043), so its route takes the device session, not a ticket.
//!
//! **Path patterns.** `:name` is one path segment, URL-decoded; the names are
//! [`RouteParam`]s.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::InvalidValue;
use crate::logs::AskAnswer;
use crate::model::{
    BannerKind, ChangedItem, CollapseKey, DocumentView, EffortModel, Home, ImageId, RoomView,
    StagedItems, StagedSet, WebLink, model_text, model_vocabulary,
};
use crate::push::{B64Url, PushSubscription, QuietHours};
use crate::vocab::{
    AskLogNumber, EffortId, EnvironmentId, EpochMs, Line, MachineKind, OptionLetter,
    PrototypeVersion, RefusalKind, RoomNumber, SendNumber,
};

// ---------------------------------------------------------------------------
// The table's parts

/// A TypeScript type of `web/src/generated/`, as `routes.ts` and `words.ts`
/// name and import it.
#[derive(Clone, Copy)]
pub struct TsType {
    /// Its name in TypeScript.
    pub name: fn(&ts_rs::Config) -> String,
    /// Its file, relative to the generated directory.
    pub output_path: fn() -> Option<PathBuf>,
    /// Writes it and every type it depends on.
    pub export_all: fn(&ts_rs::Config) -> Result<(), ts_rs::ExportError>,
}

impl TsType {
    /// The TypeScript type of `T`.
    pub const fn of<T: ts_rs::TS + 'static>() -> Self {
        Self {
            name: T::name,
            output_path: T::output_path,
            export_all: T::export_all,
        }
    }
}

impl fmt::Debug for TsType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&(self.name)(&ts_rs::Config::new()))
    }
}

/// An HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
pub enum Method {
    /// `GET`.
    #[strum(serialize = "GET")]
    Get,
    /// `POST`, with a JSON body.
    #[strum(serialize = "POST")]
    Post,
}

model_vocabulary! {
    /// What a route does: a read changes nothing the model shows; a write
    /// does (and passes the write checks of API-3); `events` is the event
    /// stream and the ticket that opens it.
    enum RouteKind { Read, Write, Events }
}

model_vocabulary! {
    /// Which listener serves a route: the API, or the Prototype listener on
    /// its own port (ADR 0005).
    enum Listener { Api, Prototype }
}

model_vocabulary! {
    /// What a request carries behind the gate: the device session's
    /// signature, a short-lived ticket a signed request minted, or a Pairing
    /// code (the pairing routes only, API-2).
    enum RouteAuth { Device, Ticket, PairingCode }
}

/// What a request carries besides its path.
#[derive(Debug, Clone, Copy)]
pub enum Input {
    /// Nothing.
    None,
    /// A query string, read as this type.
    Query(TsType),
    /// A JSON body of this type.
    Json(TsType),
}

/// What a success answers.
#[derive(Debug, Clone, Copy)]
pub enum Output {
    /// A JSON body of this type.
    Json(TsType),
    /// The bytes of a file (an image, a Prototype).
    Bytes,
    /// A server-sent event stream of [`EventMessage`]s.
    Events,
}

model_vocabulary! {
    /// A path parameter.
    enum RouteParam { Effort, Room, Ticket, Document, Image, Ask, Version, Project, Hash }
}

model_vocabulary! {
    /// Every route's id (spec "The routes"; the names are spec choices).
    enum RouteId {
        Hello,
        Home,
        Effort,
        Room,
        Document,
        Image,
        ProjectIcon,
        MediaTicket,
        Devices,
        EventsTicket,
        Events,
        Staged,
        Send,
        AskAnswer,
        AskAllow,
        Secret,
        SecretReplace,
        Settle,
        Unsettle,
        Abandon,
        Display,
        Presence,
        PushSettings,
        PairCode,
        Revoke,
        PairInfo,
        PairRedeem,
        Prototype,
    }
}

/// One route.
#[derive(Debug, Clone, Copy)]
pub struct Route {
    /// Its id: its handler is `crates/daemon/src/api/<id>.rs`.
    pub id: RouteId,
    /// Its method.
    pub method: Method,
    /// Its path pattern.
    pub path: &'static str,
    /// Read, write or events.
    pub kind: RouteKind,
    /// The API or the Prototype listener.
    pub listener: Listener,
    /// What it takes behind the gate.
    pub auth: RouteAuth,
    /// What a request carries besides its path.
    pub request: Input,
    /// What a success answers.
    pub response: Output,
    /// What it is for, in one line.
    pub summary: &'static str,
}

impl Route {
    /// Whether the route skips the device session: the two pairing routes
    /// alone, which take a Pairing code instead (API-2).
    pub const fn skips_session(&self) -> bool {
        matches!(self.auth, RouteAuth::PairingCode)
    }

    /// Its path parameters, in order.
    pub fn params(&self) -> Vec<RouteParam> {
        self.path
            .split('/')
            .filter_map(|segment| segment.strip_prefix(':'))
            .filter_map(|name| name.parse().ok())
            .collect()
    }
}

/// The route with this id. [`ROUTES`] holds one entry per id, in
/// [`RouteId`]'s declared order (the `routes_follow_the_ids` test).
pub fn route(id: RouteId) -> &'static Route {
    &ROUTES[id as usize]
}

const fn get(
    id: RouteId,
    path: &'static str,
    kind: RouteKind,
    response: TsType,
    summary: &'static str,
) -> Route {
    Route {
        id,
        method: Method::Get,
        path,
        kind,
        listener: Listener::Api,
        auth: RouteAuth::Device,
        request: Input::None,
        response: Output::Json(response),
        summary,
    }
}

const fn post(
    id: RouteId,
    path: &'static str,
    kind: RouteKind,
    request: TsType,
    response: TsType,
    summary: &'static str,
) -> Route {
    Route {
        id,
        method: Method::Post,
        path,
        kind,
        listener: Listener::Api,
        auth: RouteAuth::Device,
        request: Input::Json(request),
        response: Output::Json(response),
        summary,
    }
}

/// Every route, in the spec's order: reads, events, writes, pairing, the
/// Prototype listener.
pub const ROUTES: [Route; 28] = [
    // Reads
    get(
        RouteId::Hello,
        "/api/hello",
        RouteKind::Read,
        TsType::of::<Hello>(),
        "the protocol, the Release version, the Environment id and the hostname",
    ),
    get(
        RouteId::Home,
        "/api/home",
        RouteKind::Read,
        TsType::of::<Home>(),
        "this Environment's efforts in home's order and the Settled shelf",
    ),
    Route {
        request: Input::Query(TsType::of::<EffortQuery>()),
        ..get(
            RouteId::Effort,
            "/api/efforts/:effort",
            RouteKind::Read,
            TsType::of::<EffortModel>(),
            "the effort model, live or at `?at=<epoch ms>`",
        )
    },
    get(
        RouteId::Room,
        "/api/efforts/:effort/rooms/:room",
        RouteKind::Read,
        TsType::of::<RoomView>(),
        "a room's Record, Sends, staged items and the \"you are here\" strip",
    ),
    get(
        RouteId::Document,
        "/api/efforts/:effort/documents/:ticket/:document",
        RouteKind::Read,
        TsType::of::<DocumentView>(),
        "a Document as a safe Markdown tree, from the live file or a copy",
    ),
    Route {
        id: RouteId::Image,
        method: Method::Get,
        path: "/api/efforts/:effort/images/:image",
        kind: RouteKind::Read,
        listener: Listener::Api,
        auth: RouteAuth::Ticket,
        request: Input::Query(TsType::of::<TicketQuery>()),
        response: Output::Bytes,
        summary: "an image of the effort (ADR 0012), on a ticket from media-ticket",
    },
    Route {
        id: RouteId::ProjectIcon,
        method: Method::Get,
        path: "/api/projects/:project/icon/:hash",
        kind: RouteKind::Read,
        listener: Listener::Api,
        auth: RouteAuth::Device,
        request: Input::None,
        response: Output::Bytes,
        summary: "a Project's icon (ADR 0043), by its content hash, from the project cache",
    },
    post(
        RouteId::MediaTicket,
        "/api/efforts/:effort/media-ticket",
        RouteKind::Read,
        TsType::of::<MediaTicketRequest>(),
        TsType::of::<MediaTicketResponse>(),
        "a short-lived ticket for one image or one Prototype, and its URL",
    ),
    get(
        RouteId::Devices,
        "/api/devices",
        RouteKind::Read,
        TsType::of::<DevicesResponse>(),
        "the devices paired with this Environment",
    ),
    // Events
    post(
        RouteId::EventsTicket,
        "/api/events-ticket",
        RouteKind::Events,
        TsType::of::<EmptyRequest>(),
        TsType::of::<TicketResponse>(),
        "a short-lived ticket that opens the event stream",
    ),
    Route {
        id: RouteId::Events,
        method: Method::Get,
        path: "/api/events",
        kind: RouteKind::Events,
        listener: Listener::Api,
        auth: RouteAuth::Ticket,
        request: Input::Query(TsType::of::<TicketQuery>()),
        response: Output::Events,
        summary: "the event stream: ready, then one change per topic that changed, then heartbeats",
    },
    // Writes
    post(
        RouteId::Staged,
        "/api/efforts/:effort/rooms/:room/staged",
        RouteKind::Write,
        TsType::of::<StagedWriteRequest>(),
        TsType::of::<StagedWriteResponse>(),
        "replace a room's staged items, naming the revision replaced",
    ),
    post(
        RouteId::Send,
        "/api/efforts/:effort/rooms/:room/send",
        RouteKind::Write,
        TsType::of::<SendRequest>(),
        TsType::of::<SendResponse>(),
        "Send the room's staged items",
    ),
    post(
        RouteId::AskAnswer,
        "/api/efforts/:effort/asks/:ask/answer",
        RouteKind::Write,
        TsType::of::<AskAnswerRequest>(),
        TsType::of::<AskAnswerResponse>(),
        "answer one of main's asks on a tap",
    ),
    post(
        RouteId::AskAllow,
        "/api/efforts/:effort/asks/:ask/allow",
        RouteKind::Write,
        TsType::of::<AskAllowRequest>(),
        TsType::of::<AskAnswerResponse>(),
        "a Consent ask's allowing answer, sent after the hold",
    ),
    post(
        RouteId::Secret,
        "/api/efforts/:effort/asks/:ask/secret",
        RouteKind::Write,
        TsType::of::<SecretRequest>(),
        TsType::of::<SecretResponse>(),
        "store a Secret Card's value in its file",
    ),
    post(
        RouteId::SecretReplace,
        "/api/efforts/:effort/asks/:ask/secret-replace",
        RouteKind::Write,
        TsType::of::<SecretRequest>(),
        TsType::of::<SecretResponse>(),
        "store a new value for a Secret Card and tell main again",
    ),
    post(
        RouteId::Settle,
        "/api/efforts/:effort/settle",
        RouteKind::Write,
        TsType::of::<EmptyRequest>(),
        TsType::of::<OkResponse>(),
        "settle a Finished effort: put it on the Settled shelf",
    ),
    post(
        RouteId::Unsettle,
        "/api/efforts/:effort/unsettle",
        RouteKind::Write,
        TsType::of::<EmptyRequest>(),
        TsType::of::<OkResponse>(),
        "un-settle an effort: bring it back from the Settled shelf",
    ),
    post(
        RouteId::Abandon,
        "/api/efforts/:effort/abandon",
        RouteKind::Write,
        TsType::of::<EmptyRequest>(),
        TsType::of::<OkResponse>(),
        "Abandon a Main-down effort that is not Finished",
    ),
    post(
        RouteId::Display,
        "/api/display",
        RouteKind::Write,
        TsType::of::<DisplayRequest>(),
        TsType::of::<OkResponse>(),
        "this device's Sidebar fold, collapsed Groups and Stages, and folded Banners",
    ),
    post(
        RouteId::Presence,
        "/api/presence",
        RouteKind::Write,
        TsType::of::<PresenceRequest>(),
        TsType::of::<OkResponse>(),
        "the effort this page shows and whether it is visible",
    ),
    post(
        RouteId::PushSettings,
        "/api/push-settings",
        RouteKind::Write,
        TsType::of::<PushSettingsRequest>(),
        TsType::of::<PushSettingsResponse>(),
        "this device's push subscription, opt-in and quiet hours",
    ),
    post(
        RouteId::PairCode,
        "/api/pair-code",
        RouteKind::Write,
        TsType::of::<EmptyRequest>(),
        TsType::of::<PairCodeResponse>(),
        "a Pairing code link, for \"Pair another device\"",
    ),
    post(
        RouteId::Revoke,
        "/api/revoke",
        RouteKind::Write,
        TsType::of::<RevokeRequest>(),
        TsType::of::<OkResponse>(),
        "end a device's pairing with this Environment",
    ),
    // Pairing: a Pairing code instead of the device session (API-2)
    Route {
        auth: RouteAuth::PairingCode,
        ..post(
            RouteId::PairInfo,
            "/api/pair/info",
            RouteKind::Read,
            TsType::of::<PairInfoRequest>(),
            TsType::of::<PairInfoResponse>(),
            "the hostname, Environment id and version, without using the code up",
        )
    },
    Route {
        auth: RouteAuth::PairingCode,
        ..post(
            RouteId::PairRedeem,
            "/api/pair/redeem",
            RouteKind::Write,
            TsType::of::<PairRedeemRequest>(),
            TsType::of::<PairRedeemResponse>(),
            "trade the code for this device's pairing",
        )
    },
    // The Prototype listener
    Route {
        id: RouteId::Prototype,
        method: Method::Get,
        path: "/p/:effort/:room/:version",
        kind: RouteKind::Read,
        listener: Listener::Prototype,
        auth: RouteAuth::Ticket,
        request: Input::Query(TsType::of::<TicketQuery>()),
        response: Output::Bytes,
        summary: "the Prototype file a room Record names, on a ticket from media-ticket",
    },
];

// ---------------------------------------------------------------------------
// Short newtypes of the API

model_text! {
    /// A short-lived ticket (60 s) a signed request minted, for the event
    /// stream, an image or a Prototype: base64url, 16 to 128 characters.
    AccessTicket => validate_access_ticket
}

fn validate_access_ticket(text: &str) -> Result<(), InvalidValue> {
    token("a ticket", text, 16, 128)
}

model_text! {
    /// A Pairing code (ADR 0034): single use, valid 10 minutes, base64url,
    /// 8 to 128 characters. It never reaches a log.
    PairingCode => validate_pairing_code
}

fn validate_pairing_code(text: &str) -> Result<(), InvalidValue> {
    token("a Pairing code", text, 8, 128)
}

model_text! {
    /// A paired device's id: its public key's JWK thumbprint (RFC 7638),
    /// base64url of a SHA-256, 43 characters.
    DeviceId => validate_device_id
}

fn validate_device_id(text: &str) -> Result<(), InvalidValue> {
    token("a device id", text, 43, 43)
}

/// A token of base64url characters, `min` to `max` long. A refusal never
/// quotes it.
fn token(what: &'static str, text: &str, min: usize, max: usize) -> Result<(), InvalidValue> {
    if text.is_empty() {
        return Err(InvalidValue::Empty { what });
    }
    let ok = (min..=max).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(InvalidValue::Rule {
            what,
            rule: "base64url of the right length",
        })
    }
}

/// A Secret Card's value: never logged, never shown, never stored outside
/// its 0600 file (ADR 0030). Its `Debug` prints no value.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(try_from = "String", into = "String")]
#[ts(export, type = "string")]
pub struct SecretValue(String);

/// The longest Secret Card value.
pub const MAX_SECRET_LEN: usize = 16_384;

impl SecretValue {
    /// The value, for the one write to its file.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SecretValue {
    type Error = InvalidValue;
    fn try_from(text: String) -> Result<Self, InvalidValue> {
        if text.is_empty() {
            return Err(InvalidValue::Empty { what: "a secret" });
        }
        if text.len() > MAX_SECRET_LEN {
            return Err(InvalidValue::TooLong {
                what: "a secret",
                max: MAX_SECRET_LEN,
            });
        }
        Ok(Self(text))
    }
}

impl From<SecretValue> for String {
    fn from(value: SecretValue) -> String {
        value.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(…)")
    }
}

// ---------------------------------------------------------------------------
// Reads

/// `hello`: what the page checks once per Environment connection (GEN-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Hello {
    /// [`crate::protocol::PROTOCOL`].
    pub protocol: u32,
    /// The Release version, [`crate::version::BUILD_VERSION`].
    pub version: Line,
    /// This Environment.
    pub environment: EnvironmentId,
    /// The daemon's hostname: the default name and the link's slug.
    pub hostname: Line,
    /// The Machine kind of the T3 on the daemon's machine, as T3 resolves
    /// it (ADR 0050): the last one the daemon saw, `server` when it never
    /// saw one. An added optional field (API-7): an Environment that
    /// serves none draws `server`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub machine_kind: Option<MachineKind>,
    /// Whether the asking device is the daemon's own machine with the T3
    /// Code desktop app installed: "Open in T3" then opens the app (ticket
    /// 62). An added optional field (API-7): an Environment that serves none
    /// says nothing of the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub t3_app: Option<bool>,
}

/// `effort`'s query: a moment, or live when absent.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct EffortQuery {
    /// The moment, in epoch ms; absent for live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub at: Option<EpochMs>,
}

/// The query of a route an `<img>`, an `<iframe>` or an `EventSource` loads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct TicketQuery {
    /// The ticket a signed request minted.
    pub ticket: AccessTicket,
}

/// What a `media-ticket` is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[ts(export)]
pub enum Media {
    /// An image of the effort.
    Image {
        /// The image.
        image: ImageId,
    },
    /// A room's Prototype, at a version.
    Prototype {
        /// The room.
        room: RoomNumber,
        /// The version.
        version: PrototypeVersion,
    },
}

/// `media-ticket`'s body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct MediaTicketRequest {
    /// What for.
    pub media: Media,
}

/// A minted ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TicketResponse {
    /// The ticket.
    pub ticket: AccessTicket,
    /// When it lapses.
    pub expires_at: EpochMs,
}

/// `media-ticket`'s answer: the ticket and the URL that uses it (the
/// `image` route, or the Prototype listener on its own port).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaTicketResponse {
    /// The ticket.
    pub ticket: AccessTicket,
    /// When it lapses.
    pub expires_at: EpochMs,
    /// The URL to load, the ticket included.
    pub url: WebLink,
}

model_vocabulary! {
    /// A device's pushes: off, on, or off because its subscription expired
    /// (a Web Push answered 404 or 410, PSH-6).
    enum DevicePushes { Off, On, Expired }
}

/// A device paired with this Environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeviceView {
    /// Its id.
    pub device: DeviceId,
    /// The name Bernardo gave it.
    pub name: Line,
    /// When it paired.
    pub paired_at: EpochMs,
    /// When its session was last used; it lapses 30 days after.
    pub last_used: EpochMs,
    /// Its pushes.
    pub pushes: DevicePushes,
    /// The device asking.
    pub current: bool,
}

/// `devices`' answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct DevicesResponse {
    /// Every paired device.
    pub devices: Vec<DeviceView>,
}

// ---------------------------------------------------------------------------
// The event stream (API-6)

/// What changed: the page re-fetches only that.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[ts(export)]
pub enum EventTopic {
    /// Home.
    Home,
    /// An effort.
    Effort {
        /// The effort.
        effort: EffortId,
    },
    /// A room.
    Room {
        /// Its effort.
        effort: EffortId,
        /// The room.
        room: RoomNumber,
    },
    /// A room's staged items.
    Staged {
        /// Its effort.
        effort: EffortId,
        /// The room.
        room: RoomNumber,
    },
    /// The Environment: its devices, its version, its Harness verification.
    Environment,
}

/// One `change` event's data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct EventMessage {
    /// The topic that changed.
    pub topic: EventTopic,
}

/// The stream's first event.
pub const EVENT_READY: &str = "ready";
/// One topic changed: its data is an [`EventMessage`].
pub const EVENT_CHANGE: &str = "change";
/// A heartbeat.
pub const EVENT_HEARTBEAT: &str = "heartbeat";

// ---------------------------------------------------------------------------
// Writes

/// A write that carries no fields: the effort is the route's.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct EmptyRequest {}

/// A write's success with nothing else to say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct OkResponse {
    /// Always `true`.
    pub ok: bool,
}

/// `staged`: replace a room's staged items; `base` is the revision it
/// replaces. The last edit wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct StagedWriteRequest {
    /// The revision replaced.
    pub base: u32,
    /// The items.
    pub items: StagedItems,
}

/// `staged`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct StagedWriteResponse {
    /// The set now.
    pub staged: StagedSet,
    /// Staged items whose Card changed.
    pub changed: Vec<ChangedItem>,
}

/// `send`: `expected` is the next free number, `revision` the staged
/// revision Bernardo sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SendRequest {
    /// The Send number Bernardo expects.
    pub expected: SendNumber,
    /// The staged revision he sees.
    pub revision: u32,
}

/// `send`'s answer: `queued` while the room cannot take it now; its
/// `delivered` follows on the event stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SendResponse {
    /// The Send's number.
    pub n: SendNumber,
    /// Logged, not yet delivered.
    pub queued: bool,
}

/// `ask-answer`: an option or Bernardo's own words, on a tap. A Consent
/// ask's allowing option is refused here: it goes through `ask-allow`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AskAnswerRequest {
    /// The answer.
    pub answer: AskAnswer,
}

/// `ask-allow`: the Consent ask's allowing option, after the hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AskAllowRequest {
    /// The allowing option, as the Card marks it.
    pub option: OptionLetter,
}

/// An answer's place in the ask log; main has it at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct AskAnswerResponse {
    /// The ask log line.
    pub n: AskLogNumber,
}

/// `secret` and `secret-replace`: the value, straight to its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SecretRequest {
    /// The value.
    pub value: SecretValue,
}

/// A stored secret: when, never what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SecretResponse {
    /// When it was stored.
    pub at: EpochMs,
}

/// `display`: one of this device's display choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[ts(export)]
pub enum DisplayRequest {
    /// The Sidebar folded inside a room.
    Sidebar {
        /// Folded.
        folded: bool,
    },
    /// A Group, Stage or the decisions block collapsed; `null` returns it
    /// to its default.
    Collapse {
        /// The effort.
        effort: EffortId,
        /// What collapses.
        key: CollapseKey,
        /// Collapsed, expanded, or the default.
        collapsed: Option<bool>,
    },
    /// A Banner folded to one line.
    Banner {
        /// The effort.
        effort: EffortId,
        /// The Banner.
        banner: BannerKind,
        /// Folded.
        folded: bool,
    },
}

/// `presence`: the effort this page shows, if any, and whether it is
/// visible. Renewed on every visibility change and every 30 s while visible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PresenceRequest {
    /// The effort shown; `null` on any other page.
    pub effort: Option<EffortId>,
    /// The page is visible.
    pub visible: bool,
}

/// `push-settings`: this device's pushes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PushSettingsRequest {
    /// The device takes pushes.
    pub opt_in: bool,
    /// Its Web Push subscription for this Environment's key pair.
    pub subscription: Option<PushSubscription>,
    /// Its quiet hours.
    pub quiet_hours: Option<QuietHours>,
}

/// `push-settings`' answer: this Environment's VAPID public key, the
/// `applicationServerKey` a page subscribes with. Never a subscription, an
/// endpoint or a private key (PSH-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushSettingsResponse {
    /// The uncompressed P-256 public key, base64url with no padding.
    pub vapid_public_key: B64Url,
}

/// A Pairing code link, for "Pair another device" and `agent-flow pair`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PairCodeResponse {
    /// The code.
    pub code: PairingCode,
    /// The link, with the address and the code after its `#`.
    pub link: WebLink,
    /// When the code lapses.
    pub expires_at: EpochMs,
}

/// `revoke`: end a device's pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct RevokeRequest {
    /// The device.
    pub device: DeviceId,
}

// ---------------------------------------------------------------------------
// Pairing (ADR 0034)

/// `pair-info`: the code, not used up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PairInfoRequest {
    /// The Pairing code.
    pub code: PairingCode,
}

/// `pair-info`'s answer: what the pairing page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PairInfoResponse {
    /// The daemon's hostname, the default name.
    pub hostname: Line,
    /// The Environment.
    pub environment: EnvironmentId,
    /// Its Release version.
    pub version: Line,
    /// Its protocol.
    pub protocol: u32,
}

model_vocabulary! {
    /// A JWK's key type: `EC`.
    enum JwkKty {
        #[serde(rename = "EC")]
        #[strum(serialize = "EC")]
        Ec,
    }
}

model_vocabulary! {
    /// A JWK's curve: `P-256`.
    enum JwkCrv {
        #[serde(rename = "P-256")]
        #[strum(serialize = "P-256")]
        P256,
    }
}

/// A device's public key, an ECDSA P-256 JWK (RFC 7517).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct DeviceJwk {
    /// `EC`.
    pub kty: JwkKty,
    /// `P-256`.
    pub crv: JwkCrv,
    /// The x coordinate.
    pub x: B64Url,
    /// The y coordinate.
    pub y: B64Url,
}

/// `pair-redeem`: trade the code for this device's pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PairRedeemRequest {
    /// The Pairing code.
    pub code: PairingCode,
    /// The device's public key.
    pub key: DeviceJwk,
    /// The name Bernardo gives the device.
    pub name: Line,
    /// Whether it takes pushes.
    pub pushes: bool,
}

/// `pair-redeem`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PairRedeemResponse {
    /// The device's id.
    pub device: DeviceId,
    /// The daemon's hostname.
    pub hostname: Line,
    /// The Environment.
    pub environment: EnvironmentId,
    /// Its Release version.
    pub version: Line,
    /// Its protocol.
    pub protocol: u32,
}

// ---------------------------------------------------------------------------
// Refusals (API-5)

model_vocabulary! {
    /// What a refusal is, so the page tells one from another. The HTTP
    /// status comes from its [`RefusalKind`] ([`ErrorCode::kind`]).
    enum ErrorCode {
        /// A request breaks a rule of its own shape.
        Invalid,
        /// Not past the gate: not Bernardo, not an Allowed device, or
        /// through Funnel (ADR 0005).
        Gate,
        /// A write without the page's `Origin` or a JSON body (API-3).
        Origin,
        /// Unsigned, badly signed, or its session lapsed or was revoked: a
        /// 401 (API-8).
        Session,
        /// A ticket that is unknown, expired or for something else.
        Ticket,
        /// A Pairing code that is unknown, expired or used.
        PairingCode,
        /// What the path names does not exist.
        NotFound,
        /// A Send that matched the credential matcher (ADR 0003).
        Credential,
        /// A room's Cards are read-only.
        ReadOnly,
        /// The Send gate is closed: a Send in flight, or the room working
        /// under 5 minutes.
        SendGate,
        /// The staged revision or the expected Send number is stale.
        StaleRevision,
        /// A staged item's Card changed since it was staged.
        ChangedItem,
        /// The effort is not Finished (`settle`).
        NotFinished,
        /// Main is not down (`abandon`).
        MainLive,
        /// The ask is closed or already answered.
        AskClosed,
        /// A Consent ask's allowing answer outside `ask-allow`, or
        /// `ask-allow` on any other answer.
        Consent,
        /// A Legacy effort takes no write.
        Legacy,
        /// It contradicts the current state otherwise.
        Conflict,
        /// Something it needs gave no answer (T3, the disk).
        Unavailable,
        /// A fault of agent-flow's own.
        Internal,
    }
}

impl ErrorCode {
    /// The refusal's kind, from which `api/error.rs` picks the status once
    /// (API-5).
    pub const fn kind(self) -> RefusalKind {
        match self {
            Self::Invalid => RefusalKind::Invalid,
            Self::Session => RefusalKind::Unauthorized,
            Self::Gate | Self::Origin | Self::Ticket | Self::PairingCode => RefusalKind::Forbidden,
            Self::NotFound => RefusalKind::NotFound,
            Self::Credential
            | Self::ReadOnly
            | Self::SendGate
            | Self::StaleRevision
            | Self::ChangedItem
            | Self::NotFinished
            | Self::MainLive
            | Self::AskClosed
            | Self::Consent
            | Self::Legacy
            | Self::Conflict => RefusalKind::Conflict,
            Self::Unavailable => RefusalKind::Unavailable,
            Self::Internal => RefusalKind::Internal,
        }
    }

    /// The generic code of a refusal kind.
    pub const fn of_kind(kind: RefusalKind) -> Self {
        match kind {
            RefusalKind::Invalid => Self::Invalid,
            RefusalKind::Unauthorized => Self::Session,
            RefusalKind::Forbidden => Self::Gate,
            RefusalKind::NotFound => Self::NotFound,
            RefusalKind::Conflict => Self::Conflict,
            RefusalKind::Unavailable => Self::Unavailable,
            RefusalKind::Internal => Self::Internal,
        }
    }
}

/// Every refusal's body: one line, and its code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct ErrorResponse {
    /// Why, in one line.
    pub error: Line,
    /// What kind of refusal.
    pub code: ErrorCode,
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use std::collections::BTreeSet;

    use serde_json::json;
    use strum::VariantArray;

    use super::*;

    /// The spec's route ids ("The routes"), in its order, the Prototype
    /// listener's last.
    const SPEC_IDS: [&str; 28] = [
        "hello",
        "home",
        "effort",
        "room",
        "document",
        "image",
        "project-icon",
        "media-ticket",
        "devices",
        "events-ticket",
        "events",
        "staged",
        "send",
        "ask-answer",
        "ask-allow",
        "secret",
        "secret-replace",
        "settle",
        "unsettle",
        "abandon",
        "display",
        "presence",
        "push-settings",
        "pair-code",
        "revoke",
        "pair-info",
        "pair-redeem",
        "prototype",
    ];

    /// Every route id of the spec is one `ROUTES` entry, in `RouteId`'s
    /// order, so [`route`] indexes it.
    #[test]
    fn routes_follow_the_ids() {
        let ids: Vec<&str> = ROUTES.iter().map(|r| r.id.into()).collect();
        assert_eq!(ids, SPEC_IDS);
        for (i, id) in RouteId::VARIANTS.iter().enumerate() {
            assert_eq!(ROUTES[i].id, *id);
            assert_eq!(route(*id).id, *id);
        }
    }

    /// The pairing routes alone skip the device session (API-2); the
    /// routes an `<img>`, an `<iframe>` or an `EventSource` loads take a
    /// ticket; every other route takes the device session.
    #[test]
    fn only_the_pairing_routes_skip_the_session() {
        let skips: Vec<&str> = ROUTES
            .iter()
            .filter(|r| r.skips_session())
            .map(|r| r.id.into())
            .collect();
        assert_eq!(skips, ["pair-info", "pair-redeem"]);
        let tickets: Vec<&str> = ROUTES
            .iter()
            .filter(|r| r.auth == RouteAuth::Ticket)
            .map(|r| r.id.into())
            .collect();
        assert_eq!(tickets, ["image", "events", "prototype"]);
        for r in ROUTES.iter().filter(|r| r.auth == RouteAuth::Ticket) {
            assert!(matches!(r.request, Input::Query(_)), "{:?}", r.id);
        }
    }

    /// A GET carries no body and a POST a JSON one; one route per method
    /// and path; the API's paths sit under `/api/`, the Prototype
    /// listener's under `/p/`.
    #[test]
    fn methods_paths_and_listeners_agree() {
        let mut seen = BTreeSet::new();
        for r in &ROUTES {
            let method: &str = r.method.into();
            assert!(seen.insert((method, r.path)), "{method} {} twice", r.path);
            match r.method {
                Method::Get => assert!(!matches!(r.request, Input::Json(_)), "{:?}", r.id),
                Method::Post => assert!(matches!(r.request, Input::Json(_)), "{:?}", r.id),
            }
            match r.listener {
                Listener::Api => assert!(r.path.starts_with("/api/"), "{:?}", r.id),
                Listener::Prototype => assert!(r.path.starts_with("/p/"), "{:?}", r.id),
            }
        }
        let writes = ROUTES.iter().filter(|r| r.kind == RouteKind::Write);
        assert!(writes.clone().all(|r| r.method == Method::Post));
        assert_eq!(writes.count(), 15);
    }

    /// Every `:name` in a path is a route parameter.
    #[test]
    fn path_parameters_are_named() {
        for r in &ROUTES {
            let named = r.path.split('/').filter(|s| s.starts_with(':')).count();
            assert_eq!(r.params().len(), named, "{:?}", r.id);
        }
        let rows = [
            (
                RouteId::Document,
                vec![RouteParam::Effort, RouteParam::Ticket, RouteParam::Document],
            ),
            (
                RouteId::AskAnswer,
                vec![RouteParam::Effort, RouteParam::Ask],
            ),
            (
                RouteId::Prototype,
                vec![RouteParam::Effort, RouteParam::Room, RouteParam::Version],
            ),
            (
                RouteId::ProjectIcon,
                vec![RouteParam::Project, RouteParam::Hash],
            ),
            (RouteId::Hello, vec![]),
        ];
        for (id, params) in rows {
            assert_eq!(route(id).params(), params, "{id:?}");
        }
    }

    /// `hello` carries the protocol, the Release version, the Environment
    /// id and the hostname, and nothing else.
    #[test]
    fn hello_carries_what_the_page_checks() {
        let hello = Hello {
            protocol: crate::protocol::PROTOCOL,
            version: Line::try_from("0.1.0").unwrap(),
            environment: EnvironmentId::try_from("example").unwrap(),
            hostname: Line::try_from("example-host").unwrap(),
            machine_kind: Some(MachineKind::MacMini),
            t3_app: Some(true),
        };
        assert_eq!(
            serde_json::to_value(&hello).unwrap(),
            json!({ "protocol": 2, "version": "0.1.0", "environment": "example",
                    "hostname": "example-host", "machineKind": "mac-mini", "t3App": true })
        );
        // A protocol-1 Environment serves neither: both fields are optional.
        let older: Hello = serde_json::from_value(json!({
            "protocol": 1, "version": "0.0.9", "environment": "example", "hostname": "example-host"
        }))
        .unwrap();
        assert_eq!(older.machine_kind, None);
        assert_eq!(older.t3_app, None);
    }

    /// Every refusal code maps to its kind, and each kind's generic code
    /// maps back to it.
    #[test]
    fn error_codes_have_kinds() {
        let rows = [
            (ErrorCode::Invalid, RefusalKind::Invalid),
            (ErrorCode::Gate, RefusalKind::Forbidden),
            (ErrorCode::Session, RefusalKind::Unauthorized),
            (ErrorCode::Ticket, RefusalKind::Forbidden),
            (ErrorCode::PairingCode, RefusalKind::Forbidden),
            (ErrorCode::NotFound, RefusalKind::NotFound),
            (ErrorCode::StaleRevision, RefusalKind::Conflict),
            (ErrorCode::Legacy, RefusalKind::Conflict),
            (ErrorCode::Unavailable, RefusalKind::Unavailable),
            (ErrorCode::Internal, RefusalKind::Internal),
        ];
        for (code, kind) in rows {
            assert_eq!(code.kind(), kind, "{code:?}");
        }
        for kind in RefusalKind::VARIANTS {
            assert_eq!(ErrorCode::of_kind(*kind).kind(), *kind, "{kind:?}");
        }
        assert_eq!(
            serde_json::to_value(ErrorResponse {
                error: Line::try_from("no").unwrap(),
                code: ErrorCode::StaleRevision
            })
            .unwrap(),
            json!({ "error": "no", "code": "stale-revision" })
        );
    }

    /// A token's refusal quotes none of it, and a secret's `Debug` prints
    /// no value.
    #[test]
    fn tokens_and_secrets_stay_out_of_text() {
        for bad in ["SECRET!", "SECRET SECRET SECRET", "SECRET/../../.."] {
            let rows = [
                AccessTicket::try_from(bad).unwrap_err().to_string(),
                PairingCode::try_from(bad).unwrap_err().to_string(),
                DeviceId::try_from(bad).unwrap_err().to_string(),
            ];
            for err in rows {
                assert!(!err.contains("SECRET"), "{err}");
            }
        }
        assert!(AccessTicket::try_from("abcdefghijklmnop").is_ok());
        assert!(AccessTicket::try_from("abcdefghijklmno").is_err());
        assert!(PairingCode::try_from("abcd_EF-").is_ok());
        assert!(DeviceId::try_from("a".repeat(43).as_str()).is_ok());
        assert!(DeviceId::try_from("a".repeat(42).as_str()).is_err());

        let secret = SecretValue::try_from("hunter2".to_owned()).unwrap();
        assert_eq!(format!("{secret:?}"), "SecretValue(…)");
        assert_eq!(secret.expose(), "hunter2");
        assert!(SecretValue::try_from(String::new()).is_err());
        assert!(SecretValue::try_from("x".repeat(MAX_SECRET_LEN + 1)).is_err());
        let body: SecretRequest = serde_json::from_value(json!({ "value": "hunter2" })).unwrap();
        assert_eq!(body.value, secret);
    }

    /// Request bodies refuse a field they do not know; tagged bodies cross
    /// the wire as the page builds them.
    #[test]
    fn request_bodies_read_strictly() {
        assert!(serde_json::from_value::<EmptyRequest>(json!({ "x": 1 })).is_err());
        assert!(
            serde_json::from_value::<EffortQuery>(json!({}))
                .unwrap()
                .at
                .is_none()
        );
        let media: MediaTicketRequest = serde_json::from_value(
            json!({ "media": { "kind": "prototype", "room": "04", "version": 2 } }),
        )
        .unwrap();
        assert!(matches!(media.media, Media::Prototype { .. }));
        let topic = EventMessage {
            topic: EventTopic::Staged {
                effort: EffortId::try_from("agent-flow").unwrap(),
                room: RoomNumber::try_from("04").unwrap(),
            },
        };
        assert_eq!(
            serde_json::to_value(&topic).unwrap(),
            json!({ "topic": { "kind": "staged", "effort": "agent-flow", "room": "04" } })
        );
    }
}
