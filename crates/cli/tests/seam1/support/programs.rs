//! The program fakes (EXE-6; ownership decision O7). The fixture's `bin` is
//! the whole PATH of the binary, the daemon and every program they run, so a
//! program without a fake fails as `not found on PATH` and never reaches the
//! real one.
//!
//! Each fake is a two-line `#!/bin/sh` wrapper, `exec <absolute bun>
//! <absolute test/fakes/fake.ts> <name> "$@"`. It answers by argv from its
//! script, `<fakes>/<name>.json`, can fail with a given stderr line or hang
//! past a timeout, and appends each argv as one JSON line to `<fakes>/<name>.log`
//! before it answers (`test/fakes/fake.ts` holds the script's format).
//!
//! [`PROGRAMS`] is every program a later ticket fakes; a test drives one
//! through [`Programs`]: `fixture.programs().gh().answer(Answer::new(&["pr", "view", "*"]).stdout("{}"))`,
//! then `fixture.programs().gh().calls()`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Every program Seam 1 fakes: the PR watch's `gh`, the Funnel check's and
/// the cutover's `tailscale`, `systemctl`, `ssh`, `bun` and `launchctl`, and
/// the T3 token's `t3`.
pub const PROGRAMS: [&str; 7] = [
    "gh",
    "tailscale",
    "systemctl",
    "ssh",
    "bun",
    "launchctl",
    "t3",
];

/// How long a fake hangs: `true` for ten minutes (past any timeout a caller
/// sets), or a number of milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Hang {
    Forever(bool),
    Millis(u64),
}

/// One answer, matched against a call's argv in order: `"*"` is any one
/// argument, a last `"**"` any rest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub argv: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hang: Option<Hang>,
}

impl Answer {
    /// An answer to this argv that prints nothing and exits 0.
    pub fn new(argv: &[&str]) -> Answer {
        Answer {
            argv: argv.iter().map(|a| (*a).to_owned()).collect(),
            ..Answer::default()
        }
    }

    pub fn stdout(mut self, text: &str) -> Answer {
        self.stdout = Some(text.to_owned());
        self
    }

    pub fn stderr(mut self, text: &str) -> Answer {
        self.stderr = Some(text.to_owned());
        self
    }

    pub fn exit(mut self, code: i32) -> Answer {
        self.exit = Some(code);
        self
    }

    /// Fails with this stderr line, exit 1.
    pub fn fail(mut self, line: &str) -> Answer {
        self.fail = Some(line.to_owned());
        self
    }

    /// Hangs for ten minutes before answering.
    pub fn hang(mut self) -> Answer {
        self.hang = Some(Hang::Forever(true));
        self
    }

    /// Hangs for this many milliseconds before answering.
    pub fn hang_for(mut self, millis: u64) -> Answer {
        self.hang = Some(Hang::Millis(millis));
        self
    }
}

/// A fake's whole script. `fail` and `hang` apply to every call, before any answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Script {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hang: Option<Hang>,
    #[serde(default)]
    pub answers: Vec<Answer>,
}

/// Writes every fake of [`PROGRAMS`] into `bin`, each with an empty script, so
/// a call no test scripted fails as `fake: <name>: no answer for [...]`.
pub fn install(bin: &Path, fakes: &Path) {
    std::fs::create_dir_all(fakes).expect("the fakes folder");
    for name in PROGRAMS {
        write_wrapper(bin, name);
        Programs::new(fakes)
            .program(name)
            .script(&Script::default());
    }
}

/// Writes EXE-6's wrapper `<bin>/<name>` around `test/fakes/fake.ts`.
pub fn write_wrapper(bin: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = bin.join(name);
    let text = format!(
        "#!/bin/sh\nexec {} {} {name} \"$@\"\n",
        shell_quote(&bun().display().to_string()),
        shell_quote(&fake_ts().display().to_string()),
    );
    std::fs::write(&path, text).expect("a fake's wrapper");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("an executable wrapper");
    path
}

/// The repo's one program fake.
pub fn fake_ts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fakes/fake.ts")
}

/// The absolute `bun` the test process finds on its own PATH.
pub fn bun() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home_bun = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".bun/bin"));
    std::env::split_paths(&path)
        .chain(home_bun)
        .map(|dir| dir.join("bun"))
        .find(|candidate| candidate.is_file())
        .expect("bun on the test's PATH: Seam 1's program fakes run on it (EXE-6)")
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The scripts and logs of every fake of one fixture.
#[derive(Debug, Clone)]
pub struct Programs {
    fakes: PathBuf,
}

impl Programs {
    pub fn new(fakes: &Path) -> Programs {
        Programs {
            fakes: fakes.to_path_buf(),
        }
    }

    /// The fake named `name`, one of [`PROGRAMS`] or one a test wrote with [`write_wrapper`].
    pub fn program(&self, name: &str) -> Fake {
        Fake {
            name: name.to_owned(),
            fakes: self.fakes.clone(),
        }
    }

    pub fn gh(&self) -> Fake {
        self.program("gh")
    }

    pub fn tailscale(&self) -> Fake {
        self.program("tailscale")
    }

    pub fn systemctl(&self) -> Fake {
        self.program("systemctl")
    }

    pub fn ssh(&self) -> Fake {
        self.program("ssh")
    }

    pub fn bun(&self) -> Fake {
        self.program("bun")
    }

    pub fn launchctl(&self) -> Fake {
        self.program("launchctl")
    }

    pub fn t3(&self) -> Fake {
        self.program("t3")
    }
}

/// One fake program: its script and its log.
#[derive(Debug, Clone)]
pub struct Fake {
    name: String,
    fakes: PathBuf,
}

impl Fake {
    pub fn name(&self) -> &str {
        &self.name
    }

    fn script_path(&self) -> PathBuf {
        self.fakes.join(format!("{}.json", self.name))
    }

    fn log_path(&self) -> PathBuf {
        self.fakes.join(format!("{}.log", self.name))
    }

    /// The fake's script as it stands.
    pub fn current(&self) -> Script {
        match std::fs::read_to_string(self.script_path()) {
            Ok(text) => serde_json::from_str(&text).expect("a fake's script"),
            Err(_) => Script::default(),
        }
    }

    /// Replaces the fake's whole script.
    pub fn script(&self, script: &Script) {
        let text = serde_json::to_string(script).expect("a script serialises");
        std::fs::write(self.script_path(), text).expect("a fake's script");
    }

    /// Changes the script as it stands.
    fn edit(&self, change: impl FnOnce(&mut Script)) -> &Fake {
        let mut script = self.current();
        change(&mut script);
        self.script(&script);
        self
    }

    /// Adds one answer after the ones already scripted.
    pub fn answer(&self, answer: Answer) -> &Fake {
        self.edit(|script| script.answers.push(answer))
    }

    /// Answers this argv with this stdout, exit 0.
    pub fn answers(&self, argv: &[&str], stdout: &str) -> &Fake {
        self.answer(Answer::new(argv).stdout(stdout))
    }

    /// Every call fails with this stderr line, exit 1.
    pub fn fail(&self, line: &str) -> &Fake {
        self.edit(|script| script.fail = Some(line.to_owned()))
    }

    /// Every call hangs for ten minutes.
    pub fn hang(&self) -> &Fake {
        self.edit(|script| script.hang = Some(Hang::Forever(true)))
    }

    /// Every call hangs this many milliseconds first.
    pub fn hang_for(&self, millis: u64) -> &Fake {
        self.edit(|script| script.hang = Some(Hang::Millis(millis)))
    }

    /// Back to an empty script and an empty log.
    pub fn reset(&self) {
        self.script(&Script::default());
        let _ = std::fs::remove_file(self.log_path());
    }

    /// Every argv the fake was called with, in order.
    pub fn calls(&self) -> Vec<Vec<String>> {
        let Ok(text) = std::fs::read_to_string(self.log_path()) else {
            return Vec::new();
        };
        text.lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).expect("a fake's log line"))
            .collect()
    }
}
