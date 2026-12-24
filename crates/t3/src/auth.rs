//! `t3` (EXE-3, RCH-5): the T3 reach's token. It is issued by
//! `t3 auth session issue` on this machine, with only `orchestration:read`
//! and `orchestration:operate`, kept at 0600 in the one file whose path the
//! daemon hands the crate (`Instance::t3_token`), and renewed at half its
//! life when T3 sets one. It never leaves the crate: [`Token`] shows no
//! secret, and no error line quotes the program's stdout (EXE-2). A failed
//! issue is the T3 reach not answering (EXE-5, RCH-6).

use std::path::Path;
use std::time::Duration;

use agent_flow_exec::Call;
use agent_flow_schema::vocab::EpochMs;
use serde::{Deserialize, Serialize};

use crate::error::T3Error;

/// The program that issues the token.
pub const PROGRAM: &str = "t3";

/// How long `t3 auth session issue` may take.
pub const ISSUE_TIMEOUT: Duration = Duration::from_secs(30);

/// The only scopes the token carries (RCH-8).
pub const SCOPES: [&str; 2] = ["orchestration:read", "orchestration:operate"];

/// The session's label in `t3 auth session list`.
pub const LABEL: &str = "agent-flow daemon";

/// The T3 session the reach connects with. Its secret stays in the crate:
/// it has no accessor, no `Debug` and no serialisation outside it.
#[derive(Clone, PartialEq, Eq)]
pub struct Token {
    token: String,
    session: Option<String>,
    issued_at: EpochMs,
    expires_at: Option<EpochMs>,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("session", &self.session)
            .field("issued_at", &self.issued_at)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl Token {
    /// The `Authorization` header's value.
    pub(crate) fn bearer(&self) -> String {
        format!("Bearer {}", self.token)
    }

    /// When T3 issued it.
    pub fn issued_at(&self) -> EpochMs {
        self.issued_at
    }

    /// When it lapses, when T3 set a life.
    pub fn expires_at(&self) -> Option<EpochMs> {
        self.expires_at
    }

    /// When it is renewed: at half its life (the T3 token renewal), when T3
    /// set one.
    pub fn renew_at(&self) -> Option<EpochMs> {
        let expires = self.expires_at?;
        let life = expires.0.saturating_sub(self.issued_at.0);
        Some(EpochMs(self.issued_at.0.saturating_add(life / 2)))
    }

    /// Whether it is due for renewal at `now`.
    pub fn is_due(&self, now: EpochMs) -> bool {
        self.renew_at().is_some_and(|at| now >= at)
    }
}

/// The token file's content.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TokenFile {
    token: String,
    session: Option<String>,
    issued_at: EpochMs,
    expires_at: Option<EpochMs>,
}

/// What `t3 auth session issue --json` prints. Unknown fields are ignored.
#[derive(Deserialize)]
struct Issued {
    token: String,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(rename = "issuedAt")]
    issued_at: Option<String>,
    #[serde(rename = "expiresAt")]
    expires_at: Option<String>,
}

/// The token in `path` when it is there and not due for renewal at `now`;
/// otherwise a new one, issued and written there first.
pub async fn current(path: &Path, now: EpochMs) -> Result<Token, T3Error> {
    match load(path).await? {
        Some(token) if !token.is_due(now) => Ok(token),
        _ => renew(path, now).await,
    }
}

/// Issues a new token and writes it to `path`, replacing the old one.
pub async fn renew(path: &Path, now: EpochMs) -> Result<Token, T3Error> {
    let token = issue(now).await?;
    store(path, &token).await?;
    Ok(token)
}

/// Removes the token in `path`, once T3 refused it: the next connect issues
/// a new one.
pub async fn forget(path: &Path) {
    let _ = tokio::fs::remove_file(path).await;
}

/// Runs `t3 auth session issue` for a token with only [`SCOPES`]. Its
/// failure line never quotes stdout, which holds the token (EXE-2).
pub async fn issue(now: EpochMs) -> Result<Token, T3Error> {
    let mut args = vec!["auth", "session", "issue"];
    for scope in SCOPES {
        args.extend(["--scope", scope]);
    }
    args.extend(["--label", LABEL, "--json"]);
    let call = Call::new(PROGRAM, args, ISSUE_TIMEOUT);
    let stdout = agent_flow_exec::run(&call)
        .await
        .map_err(|err| T3Error::issue(&err))?;
    // A parser's message could quote the output, and the output holds the
    // token: the line names only what was missing.
    let issued: Issued = serde_json::from_str(&stdout)
        .map_err(|_| T3Error::Issue(format!("{PROGRAM}: unreadable output (no session JSON)")))?;
    if issued.token.trim().is_empty() {
        return Err(T3Error::Issue(format!(
            "{PROGRAM}: unreadable output (no token)"
        )));
    }
    let mut scopes = issued.scopes.clone();
    scopes.sort();
    let mut wanted: Vec<String> = SCOPES.iter().map(|scope| (*scope).to_owned()).collect();
    wanted.sort();
    if scopes != wanted {
        return Err(T3Error::Issue(format!(
            "{PROGRAM}: the issued session carries {} scopes, not only {}",
            issued.scopes.len(),
            SCOPES.join(" and ")
        )));
    }
    let issued_at = issued
        .issued_at
        .as_deref()
        .and_then(epoch_ms)
        .unwrap_or(now);
    let expires_at =
        match issued.expires_at.as_deref() {
            None => None,
            Some(text) => Some(epoch_ms(text).ok_or_else(|| {
                T3Error::Issue(format!("{PROGRAM}: unreadable output (expiresAt)"))
            })?),
        };
    Ok(Token {
        token: issued.token,
        session: issued.session_id,
        issued_at,
        expires_at,
    })
}

/// The token in `path`, if there is one. A file that does not read as a
/// token is treated as none, so a new one is issued over it.
pub async fn load(path: &Path) -> Result<Option<Token>, T3Error> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(serde_json::from_slice::<TokenFile>(&bytes)
            .ok()
            .map(|file| Token {
                token: file.token,
                session: file.session,
                issued_at: file.issued_at,
                expires_at: file.expires_at,
            })),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(T3Error::TokenFile(format!("{}: {err}", path.display()))),
    }
}

/// Writes the token to `path` at 0600: to a temporary file beside it,
/// created 0600, then renamed over it.
pub async fn store(path: &Path, token: &Token) -> Result<(), T3Error> {
    use std::os::unix::fs::PermissionsExt;

    let failed = |err: std::io::Error| T3Error::TokenFile(format!("{}: {err}", path.display()));
    let file = TokenFile {
        token: token.token.clone(),
        session: token.session.clone(),
        issued_at: token.issued_at,
        expires_at: token.expires_at,
    };
    let bytes = serde_json::to_vec(&file)
        .map_err(|_| T3Error::TokenFile(format!("{}: unwritable token", path.display())))?;
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(failed)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let temp = std::path::PathBuf::from(temp);
    let _ = tokio::fs::remove_file(&temp).await;
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .await
        .map_err(failed)?;
    tokio::io::AsyncWriteExt::write_all(&mut file, &bytes)
        .await
        .map_err(failed)?;
    file.sync_all().await.map_err(failed)?;
    drop(file);
    tokio::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))
        .await
        .map_err(failed)?;
    tokio::fs::rename(&temp, path).await.map_err(failed)?;
    Ok(())
}

/// An RFC 3339 time as epoch milliseconds.
pub(crate) fn epoch_ms(text: &str) -> Option<EpochMs> {
    let at: jiff::Timestamp = text.parse().ok()?;
    u64::try_from(at.as_millisecond()).ok().map(EpochMs)
}
