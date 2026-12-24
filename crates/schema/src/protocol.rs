//! The API's protocol number (API-7, GEN-3, GEN-4).
//!
//! The `hello` route serves it beside the Release version, and the page
//! checks it once per Environment connection, then trusts typed bodies. It
//! rises only on a breaking change to a `ROUTES` entry or a generated type:
//! a removed or renamed field, a changed meaning, a removed route. An added
//! optional field or an added route does not raise it. On a bump, the
//! previous `web/src/generated/` is frozen as `protocol-<N−1>/` and one
//! adapter maps N−1 to N (GEN-3).

/// The protocol this daemon speaks.
pub const PROTOCOL: u32 = 2;
