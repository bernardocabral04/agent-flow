//! An effort's Project and its name (ADR 0043, 0044; spec "The compiler"),
//! as pure rules over the `open` line and the T3 facts.
//!
//! - [`repo_name`]: the **Repo name**, a repo path's own name with any
//!   Claude or T3 worktree folder stripped.
//! - [`effort_project`]: **the Project**. The lookup uses the id `open`
//!   stamped, and main's current thread's project only when there is no
//!   stamp; the name is T3's live title, else the daemon's project cache's,
//!   else the stamp's, else the Repo name. The T3 thread's own title is
//!   never a name. T3's scratch "No project" Project names no effort
//!   (ticket 39; ADR 0043's 2026-12-17 amendment): a stamp on it counts as
//!   no stamp, and main's thread on it names no project. A project is the
//!   scratch one when the facts mark it so (`ProjectFacts::scratch`, T3's
//!   own rule as the daemon applies it, live or from its cache), or when
//!   the caller names it among [`ProjectInputs::scratch`]: the cache's
//!   marks, which a verb reads with the daemon down.
//! - [`known_projects`]: the projects the compile takes, the daemon's
//!   project cache behind T3's live ones (ticket 24): what puts the cache
//!   between live and the stamp. A Project's image is the cache's alone
//!   (ticket 25): T3's shell never carries it, so a live project takes the
//!   one the cache holds for its id.
//! - The mark: T3's explicit icon, else the image the daemon holds for the
//!   Project (by its content hash), else T3's derived monogram.
//! - [`monogram`]: **T3's derived monogram**, a port of T3's own rule at
//!   the wire's tag, `v0.1.15` (`packages/shared/src/projectMonogram.ts`
//!   for the letters, `apps/web/src/projectIdentity.ts` for the colour).
//! - [`effort_name`]: **the effort name**, the Project's name (or the Repo
//!   name) joined to the `open` title by [`JOIN`], built once here and
//!   served everywhere an effort is named.

use agent_flow_schema::model::{EffortProject, Monogram, ProjectMark};
use agent_flow_schema::socket::{ProjectFacts, ProjectIcon, T3Facts};
use agent_flow_schema::status_record::OpenProject;
use agent_flow_schema::vocab::{Line, ProjectIconColor, ProjectId, ThreadId};
use agent_flow_schema::words::JOIN;
use strum::VariantArray;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

// ---------------------------------------------------------------------------
// The Repo name

/// The Repo name of `path`: `<repo>/.claude/worktrees/<x>` gives `<repo>`'s
/// name, `…/.t3/worktrees/<repo>/<x>` gives `<repo>`, any other path its
/// last folder.
pub fn repo_name(path: &str) -> String {
    let mut parts = path.trim_end_matches('/').rsplit('/');
    let folder = parts.next().unwrap_or_default();
    match (parts.next(), parts.next(), parts.next()) {
        (Some("worktrees"), Some(".claude"), Some(repo)) if !repo.is_empty() => repo,
        (Some(repo), Some("worktrees"), Some(".t3")) if !repo.is_empty() => repo,
        _ => folder,
    }
    .to_owned()
}

// ---------------------------------------------------------------------------
// The Project

/// What names an effort's Project: the `open` line's stamp, main's current
/// thread, the T3 facts when the daemon gave them, and the repo root.
#[derive(Debug, Clone, Copy)]
pub struct ProjectInputs<'a> {
    /// The project `open` stamped, when it did.
    pub stamp: Option<&'a OpenProject>,
    /// Main's current thread, when the effort has one.
    pub main: Option<&'a ThreadId>,
    /// The T3 facts, when the daemon gave them.
    pub facts: Option<&'a T3Facts>,
    /// The projects known to be T3's scratch one besides the facts' marks:
    /// the project cache's, read by a verb with the daemon down.
    pub scratch: &'a [ProjectId],
    /// The effort's repo root, for the Repo name.
    pub repo_root: &'a str,
}

/// The effort's Project (see the module doc): with no project T3 or the
/// stamp can name, the Repo name and the folder.
pub fn effort_project(inputs: &ProjectInputs<'_>) -> EffortProject {
    let facts = inputs.facts;
    let scratch = |id: &ProjectId| {
        inputs.scratch.contains(id) || facts.is_some_and(|facts| is_scratch(facts, id))
    };
    let stamp = inputs.stamp.filter(|s| !scratch(&s.id));
    let id = stamp
        .map(|s| &s.id)
        .or_else(|| thread_project(facts?, inputs.main?).filter(|id| !scratch(id)));
    let live = id.and_then(|id| facts?.projects.iter().find(|p| &p.id == id));
    let name = live.map(|p| &p.title).or_else(|| stamp.map(|s| &s.title));
    let (Some(id), Some(name)) = (id, name) else {
        return EffortProject {
            id: None,
            name: repo_name(inputs.repo_root),
            mark: ProjectMark::Folder,
            monogram: None,
        };
    };
    let derived = monogram(name.as_str());
    let image = live.and_then(|p| p.image.as_ref());
    let mark = match live.and_then(|p| p.icon.as_ref()) {
        Some(ProjectIcon::Lucide { name, color }) => ProjectMark::Lucide {
            name: name.clone(),
            color: *color,
        },
        Some(ProjectIcon::Emoji { emoji }) => ProjectMark::Emoji {
            emoji: emoji.clone(),
        },
        Some(ProjectIcon::Monogram { text, color }) => ProjectMark::Monogram {
            text: text.as_str().to_owned(),
            color: *color,
        },
        None => match image {
            Some(image) => ProjectMark::Image {
                hash: image.hash.clone(),
            },
            None => ProjectMark::Monogram {
                text: derived.text.clone(),
                color: derived.color,
            },
        },
    };
    EffortProject {
        id: Some(id.clone()),
        name: name.as_str().to_owned(),
        mark,
        monogram: Some(derived),
    }
}

/// The projects the compile takes (ticket 24; spec "The compile's input"):
/// every project T3 shows `live`, in T3's order, then each `cached` one T3
/// does not show, as the daemon's project cache last saw it. A Project T3
/// removed, or one not seen yet since the daemon started while T3 is away,
/// so keeps its last name and explicit icon over the stamp's. A live
/// project carries the image the cache holds for it, the daemon's own
/// knowledge, which T3's shell never carries.
pub fn known_projects(live: &[ProjectFacts], cached: &[ProjectFacts]) -> Vec<ProjectFacts> {
    let cached_image = |id: &ProjectId| {
        cached
            .iter()
            .find(|c| &c.id == id)
            .and_then(|c| c.image.clone())
    };
    let seen = live.iter().map(|l| ProjectFacts {
        image: l.image.clone().or_else(|| cached_image(&l.id)),
        ..l.clone()
    });
    let unseen = cached.iter().filter(|c| !live.iter().any(|l| l.id == c.id));
    seen.chain(unseen.cloned()).collect()
}

/// Whether `facts` mark `project` as T3's scratch "No project" Project
/// (ticket 39): `open` stamps none on it, and it names no effort.
pub fn is_scratch(facts: &T3Facts, project: &ProjectId) -> bool {
    facts.projects.iter().any(|p| &p.id == project && p.scratch)
}

/// The project T3 names for `thread` in `facts`, when the thread is there
/// and T3 names one; `open` stamps main's from it.
pub fn thread_project<'a>(facts: &'a T3Facts, thread: &ThreadId) -> Option<&'a ProjectId> {
    facts
        .threads
        .iter()
        .find(|t| &t.thread == thread)?
        .project
        .as_ref()
}

/// The effort name: the Project's name, then the `open` title as main wrote
/// it, joined by [`JOIN`]; either alone when the other is empty, and the
/// name once when the title repeats it.
pub fn effort_name(project: &str, title: Option<&Line>) -> String {
    match title.map(Line::as_str).filter(|t| !t.is_empty()) {
        None => project.to_owned(),
        Some(title) if title == project => project.to_owned(),
        Some(title) if project.is_empty() => title.to_owned(),
        Some(title) => format!("{project}{JOIN}{title}"),
    }
}

// ---------------------------------------------------------------------------
// T3's derived monogram (T3 v0.1.15)

/// T3's derived monogram for a Project titled `title`: its letters and its
/// colour, as T3 `v0.1.15` derives them (see the module doc).
pub fn monogram(title: &str) -> Monogram {
    let normalized: Vec<char> = js_trim(&title.nfkc().collect::<String>()).chars().collect();
    Monogram {
        text: letters(&normalized),
        color: colour(&normalized),
    }
}

/// T3's `projectColor`: a hash of the NFKC-normalised, trimmed, lower-cased
/// title (`project` when empty) over its 18 colours in their declared order.
fn colour(normalized: &[char]) -> ProjectIconColor {
    let lower = normalized.iter().collect::<String>().to_lowercase();
    let seed = if lower.is_empty() { "project" } else { &lower };
    let count = ProjectIconColor::VARIANTS.len() as u64;
    let index = seed
        .chars()
        .fold(0_u64, |index, c| (index * 31 + u64::from(c)) % count);
    usize::try_from(index)
        .ok()
        .and_then(|i| ProjectIconColor::VARIANTS.get(i))
        .copied()
        .unwrap_or(ProjectIconColor::Blue)
}

/// T3's `projectMonogram`, over the NFKC-normalised, trimmed title.
fn letters(normalized: &[char]) -> String {
    let words = matches(normalized, word_at);
    let (Some(first_word), Some(last_word)) = (words.first(), words.last()) else {
        return "PR".to_owned();
    };
    let glyphs = matches(first_word, glyph_at);
    // A word opens with a letter or a number, so it has a glyph; T3 reads
    // `P` without one, and so does the port.
    let first = glyphs.first().copied().unwrap_or(&['P']);
    if first.first().copied().is_some_and(is_single_glyph_script) {
        return first.iter().collect();
    }
    if words.len() == 1 && glyphs.len() == 1 && is_lone_stack(first) {
        return first.iter().collect();
    }
    let numbered = glyphs
        .iter()
        .skip(1)
        .find(|g| g.iter().any(|c| c.is_numeric()))
        .copied();
    let second = numbered
        .or_else(|| {
            if words.len() > 1 {
                matches(last_word, glyph_at).first().copied()
            } else {
                glyphs.last().copied()
            }
        })
        .unwrap_or(first);
    format!("{}{}", upper_initial(first), upper_initial(second))
}

/// The first glyph of a glyph upper-cased, so a letter that upper-cases to
/// several (ß → SS) keeps one per slot.
fn upper_initial(glyph: &[char]) -> String {
    let upper: Vec<char> = glyph
        .iter()
        .collect::<String>()
        .to_uppercase()
        .chars()
        .collect();
    matches(&upper, glyph_at)
        .first()
        .map_or_else(|| glyph.iter().collect(), |g| g.iter().collect())
}

/// JavaScript's `String.prototype.trim`: white space and line terminators,
/// U+FEFF included and U+0085 not.
fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{FEFF}')
}

/// Every match of `at` in `text`, left to right, as a global JavaScript
/// match finds them: a failed position moves on one code point.
fn matches(text: &[char], at: fn(&[char], usize) -> Option<usize>) -> Vec<&[char]> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        match at(text, i).filter(|&end| end > i) {
            Some(end) => {
                found.push(&text[i..end]);
                i = end;
            }
            None => i += 1,
        }
    }
    found
}

const ZWJ: char = '\u{200D}';

/// `\p{M}`.
fn is_mark(c: char) -> bool {
    is_combining_mark(c)
}

/// `[\p{L}\p{N}]`: Rust's Alphabetic less its marks and the letter-like
/// symbols it adds (the circled and squared Latin letters), or a number.
fn is_letter_or_number(c: char) -> bool {
    let symbol = matches!(u32::from(c), 0x24B6..=0x24E9 | 0x1F130..=0x1F149 | 0x1F150..=0x1F169 | 0x1F170..=0x1F189);
    (c.is_alphabetic() && !is_mark(c) && !symbol) || c.is_numeric()
}

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    let c = u32::from(c);
    ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&c))
}

/// `SINGLE_GLYPH_SCRIPT`: Han, Hiragana, Katakana or Hangul, whose one
/// glyph already reads as a mark, by their blocks.
fn is_single_glyph_script(c: char) -> bool {
    in_ranges(
        c,
        &[
            // Han
            (0x2E80, 0x2FDF),
            (0x3005, 0x3007),
            (0x3021, 0x3029),
            (0x3038, 0x303C),
            (0x3400, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0x16FE2, 0x16FE3),
            (0x16FF0, 0x16FF1),
            (0x20000, 0x323AF),
            // Hiragana and Katakana
            (0x3031, 0x3035),
            (0x3041, 0x30FF),
            (0x31F0, 0x31FF),
            (0x32D0, 0x3357),
            (0xFF66, 0xFF9F),
            (0x1AFF0, 0x1B16F),
            (0x1F200, 0x1F200),
            // Hangul
            (0x1100, 0x11FF),
            (0x302E, 0x302F),
            (0x3131, 0x318E),
            (0x3200, 0x321E),
            (0x3260, 0x327E),
            (0xA960, 0xA97C),
            (0xAC00, 0xD7A3),
            (0xD7B0, 0xD7FB),
            (0xFFA0, 0xFFDC),
        ],
    )
}

/// How a conjunct's joiner takes a zero-width joiner before its consonant.
#[derive(Clone, Copy)]
enum Zwj {
    No,
    Optional,
    Required,
}

/// One script's conjunct: a joiner (a virama, a coeng), then a consonant of
/// the same script.
struct Conjunct {
    /// The script's own blocks, for a conjunct read only after one of its
    /// letters (Chakma's lookbehind) or for a lone stack (`^\p{sc=…}`).
    script: &'static [(u32, u32)],
    joiner: char,
    zwj: Zwj,
    consonants: &'static [(u32, u32)],
    /// Read only after a letter of `script` (T3's lookbehind).
    after_script: bool,
}

/// `INDIC_CONJUNCTS`, in T3's order.
const INDIC: [Conjunct; 8] = [
    Conjunct {
        script: &[(0x0900, 0x097F), (0xA8E0, 0xA8FF), (0x11B00, 0x11B5F)],
        joiner: '\u{094D}',
        zwj: Zwj::Optional,
        consonants: &[(0x0915, 0x0939), (0x0958, 0x095F), (0x0978, 0x097F)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0980, 0x09FF)],
        joiner: '\u{09CD}',
        zwj: Zwj::Optional,
        consonants: &[(0x0995, 0x09B9), (0x09DC, 0x09DF), (0x09F0, 0x09F1)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0A00, 0x0A7F)],
        joiner: '\u{0A4D}',
        zwj: Zwj::Optional,
        consonants: &[(0x0A15, 0x0A39), (0x0A59, 0x0A5E)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0A80, 0x0AFF)],
        joiner: '\u{0ACD}',
        zwj: Zwj::Optional,
        consonants: &[(0x0A95, 0x0AB9), (0x0AF9, 0x0AF9)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0B00, 0x0B7F)],
        joiner: '\u{0B4D}',
        zwj: Zwj::Optional,
        consonants: &[(0x0B15, 0x0B39), (0x0B5C, 0x0B5F), (0x0B71, 0x0B71)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0C00, 0x0C7F)],
        joiner: '\u{0C4D}',
        zwj: Zwj::Optional,
        consonants: &[(0x0C15, 0x0C39), (0x0C58, 0x0C5A), (0x0C5D, 0x0C5D)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0C80, 0x0CFF)],
        joiner: '\u{0CCD}',
        zwj: Zwj::Optional,
        consonants: &[(0x0C95, 0x0CB9), (0x0CDD, 0x0CDE)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x0D00, 0x0D7F)],
        joiner: '\u{0D4D}',
        zwj: Zwj::No,
        consonants: &[(0x0D15, 0x0D3A)],
        after_script: false,
    },
];

/// Khmer's coeng.
const KHMER: Conjunct = Conjunct {
    script: &[(0x1780, 0x17FF)],
    joiner: '\u{17D2}',
    zwj: Zwj::No,
    consonants: &[(0x1780, 0x17A2)],
    after_script: false,
};

/// `STACKED_CONJUNCT`, in T3's order.
const STACKED: [Conjunct; 7] = [
    Conjunct {
        script: &[(0x0D80, 0x0DFF)],
        joiner: '\u{0DCA}',
        zwj: Zwj::Required,
        consonants: &[(0x0D9A, 0x0DC6)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x1000, 0x109F)],
        joiner: '\u{1039}',
        zwj: Zwj::No,
        consonants: &[(0x1000, 0x1021)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x1B00, 0x1B7F)],
        joiner: '\u{1B44}',
        zwj: Zwj::No,
        consonants: &[(0x1B0B, 0x1B0C), (0x1B13, 0x1B33), (0x1B45, 0x1B4C)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x1B80, 0x1BBF)],
        joiner: '\u{1BAB}',
        zwj: Zwj::Optional,
        consonants: &[(0x1B8A, 0x1BA0), (0x1BAE, 0x1BAF), (0x1BBB, 0x1BBD)],
        after_script: false,
    },
    Conjunct {
        script: &[(0xA980, 0xA9DF)],
        joiner: '\u{A9C0}',
        zwj: Zwj::No,
        consonants: &[(0xA989, 0xA98B), (0xA98F, 0xA9B2)],
        after_script: false,
    },
    Conjunct {
        script: &[(0xAAE0, 0xAAFF)],
        joiner: '\u{AAF6}',
        zwj: Zwj::Optional,
        consonants: &[(0xAAE0, 0xAAEA), (0xABC0, 0xABDA)],
        after_script: false,
    },
    Conjunct {
        script: &[(0x11100, 0x1114F)],
        joiner: '\u{11133}',
        zwj: Zwj::Optional,
        consonants: &[(0x11107, 0x11126), (0x11144, 0x11144), (0x11147, 0x11147)],
        after_script: true,
    },
];

impl Conjunct {
    /// Where this conjunct, read at `i`, ends.
    fn at(&self, s: &[char], i: usize) -> Option<usize> {
        if s.get(i) != Some(&self.joiner) {
            return None;
        }
        if self.after_script {
            let before = i.checked_sub(1).and_then(|b| s.get(b))?;
            if !in_ranges(*before, self.script) {
                return None;
            }
        }
        let consonant = |j: usize| s.get(j).is_some_and(|&c| in_ranges(c, self.consonants));
        let next = i + 1;
        let with_zwj = s.get(next) == Some(&ZWJ) && consonant(next + 1);
        match self.zwj {
            Zwj::Optional | Zwj::Required if with_zwj => Some(next + 2),
            Zwj::Optional | Zwj::No if consonant(next) => Some(next + 1),
            _ => None,
        }
    }
}

/// `CONJUNCT` at `i`: an Indic conjunct, Khmer's, or a stacked one.
fn conjunct_at(s: &[char], i: usize) -> Option<usize> {
    INDIC
        .iter()
        .chain(std::iter::once(&KHMER))
        .chain(STACKED.iter())
        .find_map(|c| c.at(s, i))
}

fn is_tai_tham_consonant(c: char) -> bool {
    in_ranges(c, &[(0x1A20, 0x1A54)])
}

fn is_tai_tham_extend(c: char) -> bool {
    c == ZWJ
        || in_ranges(
            c,
            &[
                (0x1A56, 0x1A56),
                (0x1A58, 0x1A5E),
                (0x1A62, 0x1A62),
                (0x1A65, 0x1A6C),
                (0x1A73, 0x1A7C),
                (0x1A7F, 0x1A7F),
            ],
        )
}

/// `TAI_THAM_STACK` at `i`: a consonant, then one or more sakot conjuncts.
fn tai_tham_stack_at(s: &[char], i: usize) -> Option<usize> {
    if !s.get(i).copied().is_some_and(is_tai_tham_consonant) {
        return None;
    }
    let skip_extend = |mut k: usize| {
        while s.get(k).copied().is_some_and(is_tai_tham_extend) {
            k += 1;
        }
        k
    };
    let mut end = None;
    let mut j = i + 1;
    loop {
        let k = skip_extend(j);
        if s.get(k) != Some(&'\u{1A60}') {
            break;
        }
        let k = skip_extend(k + 1);
        if !s.get(k).copied().is_some_and(is_tai_tham_consonant) {
            break;
        }
        j = k + 1;
        end = Some(j);
    }
    end
}

/// `GLYPH` at `i`: a Tai Tham stack and its marks, or one non-mark with
/// its conjuncts and marks.
fn glyph_at(s: &[char], i: usize) -> Option<usize> {
    let marks = |mut k: usize| {
        while s.get(k).copied().is_some_and(is_mark) {
            k += 1;
        }
        k
    };
    if let Some(end) = tai_tham_stack_at(s, i) {
        return Some(marks(end));
    }
    if s.get(i).copied().is_none_or(is_mark) {
        return None;
    }
    let mut j = i + 1;
    loop {
        if let Some(end) = conjunct_at(s, j) {
            j = end;
        } else if s.get(j).copied().is_some_and(is_mark) {
            j += 1;
        } else {
            return Some(j);
        }
    }
}

/// `WORD` at `i`: a letter or number (or a Tai Tham stack), then letters,
/// numbers, marks, stacks, and a mark joined by a zero-width joiner into a
/// conjunct.
fn word_at(s: &[char], i: usize) -> Option<usize> {
    let mut j = match tai_tham_stack_at(s, i) {
        Some(end) => end,
        None if s.get(i).copied().is_some_and(is_letter_or_number) => i + 1,
        None => return None,
    };
    loop {
        if let Some(end) = tai_tham_stack_at(s, j) {
            j = end;
        } else if conjunct_at(s, j).is_some()
            && s.get(j).copied().is_some_and(is_mark)
            && s.get(j + 1) == Some(&ZWJ)
        {
            j += 2;
        } else if s
            .get(j)
            .copied()
            .is_some_and(|c| is_letter_or_number(c) || is_mark(c))
        {
            j += 1;
        } else {
            return Some(j);
        }
    }
}

/// `LONE_STACK`: a glyph that already holds two consonants (a coeng, a
/// stacked conjunct, a Tai Tham stack, or one Indic letter's conjunct).
fn is_lone_stack(glyph: &[char]) -> bool {
    let anywhere = (0..glyph.len()).any(|p| {
        glyph[p] == KHMER.joiner
            || STACKED.iter().any(|c| c.at(glyph, p).is_some())
            || tai_tham_stack_at(glyph, p).is_some()
    });
    anywhere
        || INDIC.iter().any(|c| {
            glyph.first().is_some_and(|&g| in_ranges(g, c.script))
                && (1..glyph.len())
                    .take_while(|&k| glyph[1..k].iter().all(|&m| is_mark(m)))
                    .any(|k| c.at(glyph, k).is_some())
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails on its first bad step")]

    use agent_flow_schema::model::IconHash;
    use agent_flow_schema::socket::{ProjectImage, ThreadFacts, ThreadRun};
    use agent_flow_schema::vocab::EpochMs;

    use super::*;

    #[test]
    fn repo_name_recognizes_only_worktree_suffixes() {
        for (path, expected) in [
            ("/src/agent-flow", "agent-flow"),
            ("/src/agent-flow/", "agent-flow"),
            (
                "/src/greenhouse/.claude/worktrees/phone-service",
                "greenhouse",
            ),
            ("/custom/.t3/worktrees/bakery/effort-backend/", "bakery"),
            (
                "/home/b/.t3/worktrees/bakery/effort-backend-339657ab2088acf5",
                "bakery",
            ),
            ("/src/worktrees/other/topic", "topic"),
            ("/src/repo/.claude/worktrees/topic/sub", "sub"),
            ("/.t3/worktrees/repo/topic/sub", "sub"),
            ("/", ""),
        ] {
            assert_eq!(repo_name(path), expected, "{path}");
        }
    }

    /// Each case computed by T3 `v0.1.15`'s own `projectMonogram` and
    /// `projectColor`, run under Bun on the tag's sources.
    #[test]
    fn the_monogram_is_t3s_letters_and_colour() {
        use ProjectIconColor as C;
        for (title, text, color) in [
            ("Lighthouse", "LE", C::Sky),
            ("Atlas", "AS", C::Rose),
            ("Plain", "PN", C::Sky),
            ("Greenhouse", "GE", C::Fuchsia),
            ("Mill Works", "MW", C::Teal),
            ("Work / Basalticware / Bakery", "WB", C::Amber),
            ("agent-flow", "AF", C::Sky),
            ("bakery", "BY", C::Teal),
            ("greenhouse", "GE", C::Fuchsia),
            ("", "PR", C::Fuchsia),
            ("   ", "PR", C::Fuchsia),
            ("x", "XX", C::Indigo),
            ("t3code", "T3", C::Teal),
            ("Project 2", "P2", C::Violet),
            ("2048", "20", C::Orange),
            ("Ōsaka", "ŌA", C::Lime),
            ("straße", "SE", C::Yellow),
            ("ﬁnance", "FE", C::Yellow),
            ("Ⅻ legion", "XL", C::Pink),
            ("日本語", "日", C::Rose),
            ("한국어 앱", "한", C::Pink),
            ("カタカナ", "カ", C::Amber),
            ("क्षत्रिय", "क्षय", C::Pink),
            ("श्री", "श्री", C::Amber),
            ("ক্ষমা", "ক্ষমা", C::Emerald),
            ("ខ្មែរ", "ខ្មែរ", C::Cyan),
            ("ᨠ᩠ᨠ", "ᨠ᩠ᨠ", C::Pink),
            ("Σίσυφος", "ΣΣ", C::Red),
            ("éclair", "ÉR", C::Gray),
            ("e\u{301}clair", "ÉR", C::Gray),
            ("-- api --", "AI", C::Indigo),
            ("\u{FEFF}feff", "FF", C::Lime),
            ("Ⓐtlas", "AS", C::Rose),
            ("🚀 Rocket", "RT", C::Teal),
            ("ab12cd", "A1", C::Violet),
            ("a\u{200D}b", "AB", C::Gray),
            ("ര്\u{200D}മ", "ര്മ", C::Gray),
            ("සිංහල", "සිංල", C::Yellow),
            ("ကက္က", "ကက္က", C::Emerald),
            ("foo_bar", "FB", C::Purple),
            (
                "\u{A8F2}\u{094D}\u{0915}",
                "\u{A8F2}\u{094D}\u{0915}",
                C::Yellow,
            ),
            ("Foo.Bar", "FB", C::Red),
        ] {
            assert_eq!(
                monogram(title),
                Monogram {
                    text: text.to_owned(),
                    color,
                },
                "{title:?}"
            );
        }
    }

    #[test]
    fn the_effort_name_joins_the_project_and_the_open_title() {
        let title = Line::try_from("Offline sync").unwrap();
        for (project, title, expected) in [
            (
                "Work / Bakery",
                Some(&title),
                "Work / Bakery · Offline sync",
            ),
            ("Work / Bakery", None, "Work / Bakery"),
            ("", Some(&title), "Offline sync"),
            ("bakery", Some(&title), "bakery · Offline sync"),
            ("Offline sync", Some(&title), "Offline sync"),
        ] {
            assert_eq!(effort_name(project, title), expected);
        }
    }

    // -- The Project's precedence ------------------------------------------

    const ROOT: &str = "/home/b/.t3/worktrees/bakery/effort-backend-339657ab2088acf5";

    fn id(text: &str) -> ProjectId {
        ProjectId::try_from(text).unwrap()
    }

    fn stamp(project: &str, title: &str) -> OpenProject {
        OpenProject {
            id: id(project),
            title: Line::try_from(title).unwrap(),
        }
    }

    fn thread(thread: &str, project: Option<&str>) -> ThreadFacts {
        ThreadFacts {
            thread: ThreadId::try_from(thread).unwrap(),
            parent: None,
            project: project.map(id),
            agent: None,
            run: ThreadRun::Idle,
            run_since: EpochMs(0),
            first_seen: EpochMs(0),
            archived: false,
            archived_since: None,
            failure: None,
            pending_runtime_request: false,
            pending_since: None,
            steps: Vec::new(),
            item_count: 0,
            item_count_since: EpochMs(0),
            last_reply: None,
            last_assistant_at: None,
            t3: None,
        }
    }

    fn facts(projects: &[(&str, &str, Option<ProjectIcon>)], threads: Vec<ThreadFacts>) -> T3Facts {
        T3Facts {
            at: EpochMs(0),
            answers: true,
            silent_since: None,
            began: None,
            t3_version: None,
            threads,
            missing: Vec::new(),
            openai_lanes: 0,
            projects: projects
                .iter()
                .map(|(p, title, icon)| ProjectFacts {
                    id: id(p),
                    title: Line::try_from(*title).unwrap(),
                    icon: icon.clone(),
                    image: None,
                    scratch: false,
                })
                .collect(),
        }
    }

    fn project(
        stamp: Option<&OpenProject>,
        main: Option<&str>,
        facts: Option<&T3Facts>,
    ) -> EffortProject {
        project_with(stamp, main, facts, &[])
    }

    fn project_with(
        stamp: Option<&OpenProject>,
        main: Option<&str>,
        facts: Option<&T3Facts>,
        scratch: &[ProjectId],
    ) -> EffortProject {
        let main = main.map(|m| ThreadId::try_from(m).unwrap());
        effort_project(&ProjectInputs {
            stamp,
            main: main.as_ref(),
            facts,
            scratch,
            repo_root: ROOT,
        })
    }

    fn derived(title: &str) -> ProjectMark {
        let m = monogram(title);
        ProjectMark::Monogram {
            text: m.text,
            color: m.color,
        }
    }

    #[test]
    fn the_projects_name_is_live_else_the_stamp_else_the_repo_name() {
        let stamped = stamp("p-1", "Bakery");
        let live = facts(
            &[
                ("p-1", "Work / Basalticware / Bakery", None),
                ("p-2", "Other", None),
            ],
            vec![thread("t-main", Some("p-2"))],
        );
        let t3_down = facts(&[], Vec::new());

        // Live: T3's current title for the stamped id, even when main's
        // thread now names another project.
        let p = project(Some(&stamped), Some("t-main"), Some(&live));
        assert_eq!(p.id, Some(id("p-1")));
        assert_eq!(p.name, "Work / Basalticware / Bakery");
        assert_eq!(p.mark, derived("Work / Basalticware / Bakery"));
        assert_eq!(p.monogram, Some(monogram("Work / Basalticware / Bakery")));

        // The stamp, with T3 down or no facts at all.
        for facts in [Some(&t3_down), None] {
            let p = project(Some(&stamped), Some("t-main"), facts);
            assert_eq!((p.id, p.name), (Some(id("p-1")), "Bakery".to_owned()));
            assert_eq!(p.mark, derived("Bakery"));
        }

        // No stamp: main's current thread's project, live.
        let p = project(None, Some("t-main"), Some(&live));
        assert_eq!((p.id, p.name), (Some(id("p-2")), "Other".to_owned()));

        // No stamp, and T3 names no project for main's thread, or does not
        // know the thread, or the effort has no main (Legacy): the Repo
        // name and the folder.
        let unnamed = facts(
            &[("p-1", "Bakery", None)],
            vec![thread("t-main", Some("p-9"))],
        );
        for (main, facts) in [
            (Some("t-main"), Some(&unnamed)),
            (Some("t-other"), Some(&live)),
            (Some("t-main"), None),
            (None, Some(&live)),
        ] {
            let p = project(None, main, facts);
            assert_eq!(
                p,
                EffortProject {
                    id: None,
                    name: "bakery".to_owned(),
                    mark: ProjectMark::Folder,
                    monogram: None,
                },
                "{main:?}"
            );
        }
    }

    /// The daemon's project cache in the compile's input (ticket 24): the
    /// projects T3 shows live, then each cached one T3 does not show.
    #[test]
    fn the_projects_name_is_live_else_the_cache_else_the_stamp_else_the_repo_name() {
        let stamped = stamp("p-1", "Bakery");
        let rocket = ProjectIcon::Lucide {
            name: Line::try_from("rocket").unwrap(),
            color: ProjectIconColor::Violet,
        };
        let cached = facts(
            &[
                ("p-1", "Work / Bakery", Some(rocket.clone())),
                ("p-2", "Cached Other", None),
            ],
            Vec::new(),
        )
        .projects;
        let live = facts(
            &[("p-2", "Other", None)],
            vec![thread("t-main", Some("p-2"))],
        )
        .projects;
        let with = |live: &[ProjectFacts], cached: &[ProjectFacts]| {
            let mut f = facts(&[], vec![thread("t-main", Some("p-2"))]);
            f.projects = known_projects(live, cached);
            f
        };

        // The merge: live first, in T3's order, then each cached project
        // the reach does not see; a live one is never the cache's.
        assert_eq!(
            known_projects(&live, &cached)
                .iter()
                .map(|p| (p.id.as_str(), p.title.as_str()))
                .collect::<Vec<_>>(),
            [("p-2", "Other"), ("p-1", "Work / Bakery")]
        );
        assert_eq!(known_projects(&[], &[]), Vec::new());

        // Live wins over the cache for the same id.
        let both = with(&live, &cached);
        let p = project(None, Some("t-main"), Some(&both));
        assert_eq!((p.id, p.name), (Some(id("p-2")), "Other".to_owned()));

        // The cache, for a project T3 does not show (removed, or T3 away
        // since the daemon started): its last title and explicit icon, over
        // the stamp's title.
        let p = project(Some(&stamped), Some("t-main"), Some(&both));
        assert_eq!(
            p,
            EffortProject {
                id: Some(id("p-1")),
                name: "Work / Bakery".to_owned(),
                mark: ProjectMark::Lucide {
                    name: Line::try_from("rocket").unwrap(),
                    color: ProjectIconColor::Violet,
                },
                monogram: Some(monogram("Work / Bakery")),
            }
        );
        let only_cache = with(&[], &cached);
        let p = project(Some(&stamped), None, Some(&only_cache));
        assert_eq!(p.name, "Work / Bakery");

        // The stamp, with the cache empty.
        let nothing = with(&[], &[]);
        let p = project(Some(&stamped), Some("t-main"), Some(&nothing));
        assert_eq!((p.id, p.name), (Some(id("p-1")), "Bakery".to_owned()));
        assert_eq!(p.mark, derived("Bakery"));

        // The Repo name, with no stamp and no project known for main's.
        let p = project(None, Some("t-main"), Some(&nothing));
        assert_eq!(
            (p.id, p.name, p.mark),
            (None, "bakery".to_owned(), ProjectMark::Folder)
        );
    }

    /// T3's scratch "No project" Project (ticket 39): a stamp on it counts
    /// as no stamp, and main's thread on it names no Project.
    #[test]
    fn a_stamp_on_t3s_scratch_project_counts_as_no_stamp() {
        let on_scratch = stamp("p-0", "No project");
        let dashed = ProjectIcon::Lucide {
            name: Line::try_from("message-square-dashed").unwrap(),
            color: ProjectIconColor::Gray,
        };
        let with = |main_in: &str, cached: bool| {
            let mut f = facts(
                &[
                    ("p-0", "No project", Some(dashed.clone())),
                    ("p-2", "Other", None),
                ],
                vec![thread("t-main", Some(main_in))],
            );
            f.projects[0].scratch = true;
            if cached {
                // T3 away: the scratch Project is the cache's.
                f.projects = known_projects(&f.projects[1..], &f.projects[..1]);
            }
            f
        };

        // Main's current thread's Project names the effort, live or with
        // the scratch Project known from the cache.
        for cached in [false, true] {
            let f = with("p-2", cached);
            let p = project(Some(&on_scratch), Some("t-main"), Some(&f));
            assert_eq!((p.id, p.name), (Some(id("p-2")), "Other".to_owned()));
        }

        // Main's thread still on the scratch Project, or unknown: the Repo
        // name, never "No project".
        let still = with("p-0", false);
        for main in [Some("t-main"), Some("t-other"), None] {
            let p = project(Some(&on_scratch), main, Some(&still));
            assert_eq!(
                (p.id, p.name, p.mark),
                (None, "bakery".to_owned(), ProjectMark::Folder),
                "{main:?}"
            );
        }

        // The daemon down: no facts, the cache's scratch ids alone.
        let p = project_with(Some(&on_scratch), Some("t-main"), None, &[id("p-0")]);
        assert_eq!((p.id, p.name), (None, "bakery".to_owned()));
        // Another stamp is untouched by them.
        let p = project_with(Some(&stamp("p-1", "Bakery")), None, None, &[id("p-0")]);
        assert_eq!(p.name, "Bakery");
    }

    #[test]
    fn a_projects_explicit_icon_is_its_mark() {
        let lucide = ProjectIcon::Lucide {
            name: Line::try_from("rocket").unwrap(),
            color: ProjectIconColor::Violet,
        };
        let emoji = ProjectIcon::Emoji {
            emoji: Line::try_from("🌱").unwrap(),
        };
        let mono = ProjectIcon::Monogram {
            text: Line::try_from("MW").unwrap(),
            color: ProjectIconColor::Teal,
        };
        for (icon, mark) in [
            (
                lucide,
                ProjectMark::Lucide {
                    name: Line::try_from("rocket").unwrap(),
                    color: ProjectIconColor::Violet,
                },
            ),
            (
                emoji,
                ProjectMark::Emoji {
                    emoji: Line::try_from("🌱").unwrap(),
                },
            ),
            (
                mono,
                ProjectMark::Monogram {
                    text: "MW".to_owned(),
                    color: ProjectIconColor::Teal,
                },
            ),
        ] {
            let live = facts(&[("p-1", "Lighthouse", Some(icon))], Vec::new());
            let p = project(Some(&stamp("p-1", "Lighthouse")), None, Some(&live));
            assert_eq!(p.mark, mark);
            assert_eq!(p.monogram, Some(monogram("Lighthouse")));
        }
    }

    fn png(hash: char) -> ProjectImage {
        ProjectImage {
            hash: IconHash::try_from(hash.to_string().repeat(64)).unwrap(),
            kind: Line::try_from("png").unwrap(),
        }
    }

    /// The image T3 finds (ticket 25): the cache holds it, a live project
    /// takes it from there, and it is the mark of a Project with no
    /// explicit icon; an explicit icon is still the mark.
    #[test]
    fn the_caches_image_is_the_mark_of_a_project_with_no_explicit_icon() {
        let rocket = ProjectIcon::Lucide {
            name: Line::try_from("rocket").unwrap(),
            color: ProjectIconColor::Violet,
        };
        let image_mark = |hash: char| ProjectMark::Image {
            hash: IconHash::try_from(hash.to_string().repeat(64)).unwrap(),
        };
        let with_image = |p: &str, title: &str, icon: Option<ProjectIcon>, image: Option<char>| {
            let mut f = facts(&[(p, title, icon)], Vec::new()).projects;
            f[0].image = image.map(png);
            f
        };
        let mut cached = with_image("p-1", "Atlas", None, Some('a'));
        cached.extend(with_image(
            "p-2",
            "Lighthouse",
            Some(rocket.clone()),
            Some('b'),
        ));
        cached.extend(with_image("p-3", "Gone", None, Some('c')));
        let mut live = with_image("p-1", "Atlas", None, None);
        live.extend(with_image("p-2", "Lighthouse Two", Some(rocket), None));
        live.extend(with_image("p-4", "Plain", None, None));

        let known = known_projects(&live, &cached);
        let images: Vec<_> = known
            .iter()
            .map(|p| (p.id.as_str(), p.title.as_str(), p.image.clone()))
            .collect();
        assert_eq!(
            images,
            [
                ("p-1", "Atlas", Some(png('a'))),
                ("p-2", "Lighthouse Two", Some(png('b'))),
                ("p-4", "Plain", None),
                ("p-3", "Gone", Some(png('c'))),
            ]
        );

        let mut f = facts(&[], Vec::new());
        f.projects = known;
        let mark = |p: &str| project(Some(&stamp(p, "Stamped")), None, Some(&f)).mark;
        for (p, want) in [
            ("p-1", image_mark('a')),
            (
                "p-2",
                ProjectMark::Lucide {
                    name: Line::try_from("rocket").unwrap(),
                    color: ProjectIconColor::Violet,
                },
            ),
            ("p-3", image_mark('c')),
            ("p-4", derived("Plain")),
        ] {
            assert_eq!(mark(p), want, "{p}");
        }
        // A project known only by its stamp has no image.
        assert_eq!(mark("p-9"), derived("Stamped"));
    }

    #[test]
    fn the_thread_title_is_never_a_name() {
        // T3's facts carry no thread title at all; a thread whose project
        // T3 does not hold names nothing.
        let live = facts(&[], vec![thread("t-main", Some("p-1"))]);
        assert_eq!(project(None, Some("t-main"), Some(&live)).name, "bakery");
    }
}
