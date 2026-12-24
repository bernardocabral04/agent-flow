//! `gh` (EXE-3): the Cutover archives the matt-board repo on GitHub.
//!
//! [`is_archived`] reads `gh repo view <repo> --json isArchived`, and
//! [`archive`] runs `gh repo archive <repo> --yes`, each under the named
//! [`GH_TIMEOUT`] with `gh`'s non-interactive switch ([`NON_INTERACTIVE`])
//! set, so it never prompts for a login. `--yes` is `gh`'s own confirmation,
//! which a null stdin could not give: the consent is Bernardo's answer to the
//! step's Consent ask, before main runs it.

use std::time::Duration;

use agent_flow_exec::{Call, ExecError, run_blocking};
use serde::Deserialize;

/// The program's name on the PATH.
pub const PROGRAM: &str = "gh";

/// How long a `gh repo` call may take: one GitHub API round trip.
pub const GH_TIMEOUT: Duration = Duration::from_secs(30);

/// `gh`'s switch that turns every prompt into a failure.
pub const NON_INTERACTIVE: (&str, &str) = ("GH_PROMPT_DISABLED", "1");

/// What `gh repo view --json isArchived` answers. Unknown fields are ignored.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoView {
    is_archived: bool,
}

/// Whether the repo `owner/name` is archived on GitHub.
pub fn is_archived(repo: &str) -> Result<bool, ExecError> {
    let out = gh(&["repo", "view", repo, "--json", "isArchived"])?;
    serde_json::from_str::<RepoView>(&out)
        .map(|view| view.is_archived)
        .map_err(|_| ExecError::Unreadable {
            program: PROGRAM.to_owned(),
            what: "not a repo's isArchived JSON".to_owned(),
        })
}

/// Archives the repo `owner/name` on GitHub.
pub fn archive(repo: &str) -> Result<(), ExecError> {
    gh(&["repo", "archive", repo, "--yes"]).map(drop)
}

fn gh(args: &[&str]) -> Result<String, ExecError> {
    let (key, value) = NON_INTERACTIVE;
    run_blocking(&Call::new(PROGRAM, args.iter().copied(), GH_TIMEOUT).env(key, value))
}
