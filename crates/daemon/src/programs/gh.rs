//! `gh` (EXE-3): the PR watch reads a PR's state through [`pr_state`],
//! `gh pr view <url> --json state,mergedAt`.
//!
//! One typed function per use, run by `agent_flow_exec::run` (EXE-1) under
//! the named [`PR_STATE_TIMEOUT`], with `gh`'s non-interactive switch
//! ([`NON_INTERACTIVE`]) set, so it never prompts for a login. A failure is
//! one [`ExecError`] line headed `gh:` that never quotes stdout (EXE-2);
//! output that is not a PR's state is one too.

use std::time::Duration;

use agent_flow_exec::{Call, ExecError};
use agent_flow_schema::vocab::HttpsUrl;
use serde::Deserialize;

/// The program's name on the PATH.
pub const PROGRAM: &str = "gh";

/// How long `gh pr view` may take: one GitHub API round trip.
pub const PR_STATE_TIMEOUT: Duration = Duration::from_secs(30);

/// `gh`'s switch that turns every prompt into a failure.
pub const NON_INTERACTIVE: (&str, &str) = ("GH_PROMPT_DISABLED", "1");

/// The fields [`pr_state`] asks for.
const PR_FIELDS: &str = "state,mergedAt";

/// A PR's state as GitHub reports it. Unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrState {
    /// Open, closed or merged.
    pub state: PrStateWord,
    /// When it merged, an RFC 3339 time; `null` or absent until then.
    #[serde(default)]
    pub merged_at: Option<String>,
}

impl PrState {
    /// Whether the PR is merged.
    pub fn merged(&self) -> bool {
        self.state == PrStateWord::Merged
    }
}

/// GitHub's word for a PR's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PrStateWord {
    /// `OPEN`.
    Open,
    /// `CLOSED`, without a merge.
    Closed,
    /// `MERGED`.
    Merged,
    /// A word GitHub added later: not merged.
    #[serde(other)]
    Other,
}

impl PrStateWord {
    /// The word as GitHub writes it (`other` for one it added later).
    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "OPEN",
            Self::Closed => "CLOSED",
            Self::Merged => "MERGED",
            Self::Other => "other",
        }
    }
}

/// The PR at `url`: its state and, once merged, when.
pub async fn pr_state(url: &HttpsUrl) -> Result<PrState, ExecError> {
    let (key, value) = NON_INTERACTIVE;
    let call = Call::new(
        PROGRAM,
        ["pr", "view", url.as_str(), "--json", PR_FIELDS],
        PR_STATE_TIMEOUT,
    )
    .env(key, value);
    let stdout = agent_flow_exec::run(&call).await?;
    serde_json::from_str::<PrState>(&stdout).map_err(|_| ExecError::Unreadable {
        program: PROGRAM.to_owned(),
        what: "not a PR's state JSON".to_owned(),
    })
}
