//! A refusal (API-5): `ErrorResponse { error, code }`, a one-line `error`
//! and an [`ErrorCode`]. The HTTP status is chosen here, once, from the
//! code's [`RefusalKind`] ([`status`]); no handler picks a status.
//!
//! A [`Refusal`] cannot fail to build: its text is made one line of 1 to
//! 500 characters ([`one_line`]), the shape a `Line` takes. Should that text
//! still not be a `Line`, the answer carries a constant line instead
//! ([`NO_REASON`]); nothing panics.

use agent_flow_schema::routes::{ErrorCode, ErrorResponse};
use agent_flow_schema::vocab::{Line, RefusalKind};
use axum::response::{IntoResponse, Response};
use http::StatusCode;
use http::header::CONTENT_TYPE;

/// The longest `error` line, in characters (a [`Line`]'s bound).
const MAX_LINE: usize = 500;

/// The line of a refusal given no reason, or whose reason is not a line.
pub const NO_REASON: &str = "no reason given";

/// A route's refusal: its code and its one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    code: ErrorCode,
    error: String,
}

impl Refusal {
    /// A refusal with this code and text, made one line.
    pub fn new(code: ErrorCode, error: impl AsRef<str>) -> Refusal {
        Refusal {
            code,
            error: one_line(error.as_ref()),
        }
    }

    /// A refusal of this kind, with the kind's own code: for an error that
    /// knows only its kind (`InvalidValue`, `WriteRefused`, `AppendRefused`, …).
    pub fn of_kind(kind: RefusalKind, error: impl std::fmt::Display) -> Refusal {
        Refusal::new(ErrorCode::of_kind(kind), error.to_string())
    }

    /// The refusal of a route or socket arm whose ticket has not filled it yet.
    pub fn not_built() -> Refusal {
        Refusal::new(ErrorCode::Unavailable, "not built yet")
    }

    /// A fault of agent-flow's own: a panic, a task gone.
    pub fn internal() -> Refusal {
        Refusal::new(ErrorCode::Internal, "internal error")
    }

    /// Its code, which names its [`RefusalKind`].
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// Its kind.
    pub fn kind(&self) -> RefusalKind {
        self.code.kind()
    }

    /// Its one line, as text.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Its one line as a [`Line`]: `None` only if [`one_line`] failed its
    /// shape, when the answer falls back to [`NO_REASON`].
    pub fn line(&self) -> Option<Line> {
        Line::try_from(self.error.as_str()).ok()
    }

    /// The body it answers, when its line is a [`Line`].
    pub fn body(&self) -> Option<ErrorResponse> {
        self.line().map(|error| ErrorResponse {
            error,
            code: self.code,
        })
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.error, <&str>::from(self.code))
    }
}

/// The one map from a refusal's kind to its HTTP status.
pub const fn status(kind: RefusalKind) -> StatusCode {
    match kind {
        RefusalKind::Invalid => StatusCode::BAD_REQUEST,
        RefusalKind::Unauthorized => StatusCode::UNAUTHORIZED,
        RefusalKind::Forbidden => StatusCode::FORBIDDEN,
        RefusalKind::NotFound => StatusCode::NOT_FOUND,
        RefusalKind::Conflict => StatusCode::CONFLICT,
        RefusalKind::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        RefusalKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let status = status(self.kind());
        match self.body() {
            Some(body) => (status, axum::Json(body)).into_response(),
            // The same shape, with the constant line: a code is a kebab-case word.
            None => (
                status,
                [(CONTENT_TYPE, "application/json")],
                format!(
                    r#"{{"error":"{NO_REASON}","code":"{}"}}"#,
                    <&str>::from(self.code)
                ),
            )
                .into_response(),
        }
    }
}

/// `text` as one line: line breaks and control characters become spaces,
/// runs of spaces one, cut to [`MAX_LINE`] characters; empty reads
/// [`NO_REASON`].
pub fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_LINE));
    for c in text.chars().map(|c| if c.is_control() { ' ' } else { c }) {
        if c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        out.push(c);
    }
    let cut: String = out.trim_end().chars().take(MAX_LINE).collect();
    let cut = cut.trim_end();
    if cut.is_empty() {
        NO_REASON.to_owned()
    } else {
        cut.to_owned()
    }
}
