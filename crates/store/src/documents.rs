//! Copies of the effort's Documents (ADR 0012; spec "The page", Documents):
//! a ticket, a RESOLVED file, an ADR, CONTEXT.md or the spec, as a Record's
//! `documents` op names it. Store copies a Document lazily, under the
//! `Instance`'s `copies_dir(effort)`, the first time the `document` route
//! serves it, and serves the copy when the live file is gone. Neither a verb
//! nor `crate::journal_write` copies anything (ownership decision C10).
//!
//! Ported from matt-board's `server/src/documents/resolve.ts` and
//! `server/src/routes/document.ts`:
//!
//! - **Only a listed Document** is served: one the compiled live model lists
//!   on a node, by its node's ticket segment and its name.
//! - **The live file** while it is a file whose realpath is inside the
//!   effort's repo or scratch dir. Serving it refreshes the copy when the
//!   bytes differ, so only the latest version is kept (ADR 0012).
//! - **Else its copy**, `<copies_dir>/documents/<live path>`, when its
//!   realpath is inside the copies dir. A live path leading outside the repo
//!   is refused, gone or not, so a copy never outlives that check.
//! - **A Document that is not text** (larger than [`MAX_DOCUMENT_BYTES`], a
//!   NUL byte, not UTF-8) is served with its error and no tree; its node in
//!   the model is unchanged.
//!
//! These checks keep a buggy Record or a crafted link inside the effort's
//! own files (ADR 0005).

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use agent_flow_compiler::compile::links_of;
use agent_flow_compiler::markdown::{LinkContext, parse};
use agent_flow_schema::model::{
    DocTicket, DocumentName, DocumentRef, DocumentSource, DocumentView, EffortModel,
};
use agent_flow_schema::vocab::{AbsPath, EffortId, Line, RefusalKind};

use crate::instance::{Instance, InstanceConfigError};
use crate::live::{LiveRefused, live_model};

/// The largest Document parsed, in bytes (a Markdown file of an effort is
/// far smaller).
pub const MAX_DOCUMENT_BYTES: u64 = 1024 * 1024;

/// The folder under `copies_dir(effort)` that holds the Documents' copies.
const COPIES: &str = "documents";

/// How many symlinks a path's resolution follows before it gives up.
const MAX_LINK_HOPS: usize = 40;

/// Why a Document cannot be served (RS-5): each one line. No line quotes a
/// Document's bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    /// Neither the live file nor a copy of it exists.
    #[error(
        "no Document {} in effort {effort}: it is gone from the repo and has no copy",
        name_of(path)
    )]
    NotFound {
        /// The effort.
        effort: EffortId,
        /// The Document's live path.
        path: AbsPath,
    },
    /// No node of the effort lists this Document.
    #[error("effort {effort} lists no Document {ticket}/{document}")]
    Unlisted {
        /// The effort.
        effort: EffortId,
        /// The ticket segment asked.
        ticket: String,
        /// The name asked.
        document: String,
    },
    /// No node of the effort lists a Document at this path.
    #[error("effort {effort} lists no Document at {}", name_of(path))]
    NotListed {
        /// The effort.
        effort: EffortId,
        /// The path asked.
        path: AbsPath,
    },
    /// The live file is there but cannot be read, and there is no copy.
    #[error("cannot read Document {document} of effort {effort}")]
    Unreadable {
        /// The effort.
        effort: EffortId,
        /// The Document's name.
        document: DocumentName,
    },
    /// The live path, or its copy, leads outside where it may be read.
    #[error("Document {document} of effort {effort} leads outside {within}")]
    Outside {
        /// The effort.
        effort: EffortId,
        /// The Document's name.
        document: DocumentName,
        /// Where it had to stay.
        within: &'static str,
    },
    /// The file is there but is not text.
    #[error("{0}")]
    NotText(String),
    /// The effort has no model.
    #[error("{0}")]
    Live(#[from] LiveRefused),
    /// The `Instance` refused the copies path.
    #[error("{0}")]
    Instance(#[from] InstanceConfigError),
}

impl DocumentError {
    /// The refusal's kind, from which the API picks its status (API-5). A
    /// Document outside the effort is not one of its Documents: not found.
    pub fn kind(&self) -> RefusalKind {
        match self {
            Self::NotFound { .. }
            | Self::Unlisted { .. }
            | Self::NotListed { .. }
            | Self::Outside { .. } => RefusalKind::NotFound,
            Self::Unreadable { .. } => RefusalKind::Unavailable,
            Self::NotText(_) => RefusalKind::Invalid,
            Self::Live(err) => err.kind(),
            Self::Instance(_) => RefusalKind::Internal,
        }
    }
}

/// A Document's name from its live path.
fn name_of(path: &AbsPath) -> &str {
    path.as_str().rsplit('/').next().unwrap_or_default()
}

/// The Document at `path` the effort's Records name, as text: the live
/// file, its copy refreshed when it is served, or its copy once the live
/// file is gone. A path no node lists is refused, and so is a Document that
/// is not text.
pub fn read_document(
    instance: &Instance,
    effort: &EffortId,
    path: &AbsPath,
) -> Result<String, DocumentError> {
    let model = live_model(instance, effort, None)?;
    let listed =
        listed_by(&model, |d| &d.path == path).ok_or_else(|| DocumentError::NotListed {
            effort: effort.clone(),
            path: path.clone(),
        })?;
    let served = serve(instance, &model, listed)?;
    text_of(&served.bytes, &listed.document, served.source).map_err(DocumentError::NotText)
}

/// The `document` route's answer: the Document the effort lists as
/// `ticket`/`document`, as a safe Markdown tree whose relative links resolve
/// against the Document's own directory, saying whether the live file or a
/// copy was served.
pub fn document_view(
    instance: &Instance,
    effort: &EffortId,
    ticket: &DocTicket,
    document: &DocumentName,
) -> Result<DocumentView, DocumentError> {
    let model = live_model(instance, effort, None)?;
    let listed =
        listed_by(&model, |d| &d.ticket == ticket && &d.document == document).ok_or_else(|| {
            DocumentError::Unlisted {
                effort: effort.clone(),
                ticket: ticket.to_string(),
                document: document.to_string(),
            }
        })?;
    let served = serve(instance, &model, listed)?;
    let (tree, error) = match text_of(&served.bytes, &listed.document, served.source) {
        Ok(text) => (Some(parse(&text, &document_links(&model, listed))), None),
        Err(error) => (None, Line::try_from(error).ok()),
    };
    Ok(DocumentView {
        effort: model.effort.clone(),
        ticket: listed.ticket.clone(),
        document: listed.document.clone(),
        kind: listed.kind,
        source: served.source,
        tree,
        error,
    })
}

/// The first Document a node of `model` lists that `matches`.
fn listed_by(model: &EffortModel, matches: impl Fn(&DocumentRef) -> bool) -> Option<&DocumentRef> {
    model
        .nodes
        .iter()
        .flat_map(|n| n.base().documents.iter())
        .find(|d| matches(d))
}

/// A Document's links resolve against its own directory.
fn document_links(model: &EffortModel, listed: &DocumentRef) -> LinkContext {
    let mut links = links_of(model);
    let dir = match listed.path.as_str().rsplit_once('/') {
        Some(("", _)) | None => "/",
        Some((dir, _)) => dir,
    };
    if let Ok(base) = AbsPath::try_from(dir) {
        links.base = base;
    }
    links
}

/// A Document's bytes, as served.
struct Served {
    source: DocumentSource,
    bytes: Vec<u8>,
}

/// The live file while it is one inside the effort, its copy refreshed;
/// else the copy.
fn serve(
    instance: &Instance,
    model: &EffortModel,
    listed: &DocumentRef,
) -> Result<Served, DocumentError> {
    let outside = |within| DocumentError::Outside {
        effort: model.effort.clone(),
        document: listed.document.clone(),
        within,
    };
    let live = Path::new(listed.path.as_str());
    let roots = [&model.repo_root, &model.scratch_dir].map(|r| realish(Path::new(r.as_str())));
    if !roots.iter().any(|root| realish(live).starts_with(root)) {
        return Err(outside("the effort's repo"));
    }
    let copies = instance.copies_dir(model.effort.as_str())?.join(COPIES);
    let copy = copies.join(listed.path.as_str().trim_start_matches('/'));
    let unreadable = || DocumentError::Unreadable {
        effort: model.effort.clone(),
        document: listed.document.clone(),
    };
    let is_file = fs::metadata(live).is_ok_and(|m| m.is_file());
    if is_file && let Ok(bytes) = read_bounded(live) {
        keep_copy(&copies, &copy, &bytes);
        return Ok(Served {
            source: DocumentSource::Live,
            bytes,
        });
    }
    if fs::symlink_metadata(&copy).is_err() {
        return Err(if is_file {
            unreadable()
        } else {
            DocumentError::NotFound {
                effort: model.effort.clone(),
                path: listed.path.clone(),
            }
        });
    }
    if !realish(&copy).starts_with(realish(&copies)) {
        return Err(outside("the effort's copies"));
    }
    let bytes = read_bounded(&copy).map_err(|_| unreadable())?;
    Ok(Served {
        source: DocumentSource::Copy,
        bytes,
    })
}

/// At most one byte more than [`MAX_DOCUMENT_BYTES`] of the file at `path`.
fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Writes `bytes` as the copy at `copy` when it differs (a temp file renamed
/// over it, inside `copies`), so only the latest version is kept. A copy
/// that cannot be written leaves the Document served live all the same. An
/// oversized live file is not kept, and its older copy goes: a copy is
/// never older than the last version served.
fn keep_copy(copies: &Path, copy: &Path, bytes: &[u8]) {
    let Some(dir) = copy.parent() else { return };
    if !realish(dir).starts_with(realish(copies)) {
        return;
    }
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        let _ = fs::remove_file(copy);
        return;
    }
    if read_bounded(copy).is_ok_and(|kept| kept == bytes) || fs::create_dir_all(dir).is_err() {
        return;
    }
    let temp = dir.join(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let written = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, copy));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
}

/// The served bytes as text, or the one line saying why they are not.
fn text_of(
    bytes: &[u8],
    document: &DocumentName,
    source: DocumentSource,
) -> Result<String, String> {
    let what = match source {
        DocumentSource::Live => format!("{document} (the live file)"),
        DocumentSource::Copy => format!("{document} (its copy)"),
    };
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(format!("{what} is larger than {MAX_DOCUMENT_BYTES} bytes"));
    }
    if bytes.contains(&0) {
        return Err(format!("{what} is not text (it holds a NUL byte)"));
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| format!("{what} is not valid UTF-8 text"))
}

/// `path` with every symlink resolved as far as it exists: the deepest
/// existing ancestor canonicalised, a dangling symlink followed to where it
/// points, the rest kept as written.
fn realish(path: &Path) -> PathBuf {
    realish_hops(path, 0)
}

fn realish_hops(path: &Path, hops: usize) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    if hops < MAX_LINK_HOPS
        && fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
        && let Ok(target) = fs::read_link(path)
    {
        let next = match path.parent() {
            Some(parent) => parent.join(target),
            None => target,
        };
        return realish_hops(&lexical(&next), hops + 1);
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if parent != path => realish_hops(parent, hops).join(name),
        _ => path.to_path_buf(),
    }
}

/// `path` with `.` and `..` taken out by its text alone.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}
