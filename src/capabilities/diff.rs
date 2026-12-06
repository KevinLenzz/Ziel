//! A bounded, platform-neutral unified-diff model.
//!
//! Native Linux obtains the text from the session's Git checkout. The browser
//! has no local repository and returns an explicit unavailable error instead of
//! showing an empty or fabricated diff. Parsing and the review excerpt are
//! shared so both targets render identical data once a snapshot exists.

use std::path::Path;

pub(crate) const MAX_DIFF_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_FILES: usize = 300;
pub(crate) const MAX_LINES: usize = 20_000;
pub(crate) const MAX_REVIEW_BYTES: usize = 96 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FileStatus {
    #[default]
    Modified,
    Added,
    Deleted,
    Renamed,
    Binary,
}

impl FileStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Binary => "B",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineKind {
    Context,
    Added,
    Removed,
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub kind: LineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffHunk {
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffFile {
    pub path: String,
    pub previous: Option<String>,
    pub status: FileStatus,
    pub hunks: Vec<DiffHunk>,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DiffSnapshot {
    pub files: Vec<DiffFile>,
    pub truncated: bool,
}

impl DiffSnapshot {
    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub(crate) fn added(&self) -> usize {
        self.files.iter().map(|file| file.added).sum()
    }

    pub(crate) fn removed(&self) -> usize {
        self.files.iter().map(|file| file.removed).sum()
    }

    /// A bounded, plain-text view used as untrusted review input. It deliberately
    /// omits the UI metadata and keeps file boundaries explicit.
    pub(crate) fn review_text(&self) -> String {
        let mut out = String::new();
        for file in &self.files {
            let title = if let Some(previous) = &file.previous {
                format!("{} -> {}", previous, file.path)
            } else {
                file.path.clone()
            };
            let header = format!("\n### {} [{}]\n", title, file.status.label());
            if out.len() + header.len() > MAX_REVIEW_BYTES {
                out.push_str("\n[diff truncated]\n");
                break;
            }
            out.push_str(&header);
            for hunk in &file.hunks {
                if out.len() + hunk.header.len() + 2 > MAX_REVIEW_BYTES {
                    out.push_str("\n[diff truncated]\n");
                    return out;
                }
                out.push_str(&hunk.header);
                out.push('\n');
                for line in &hunk.lines {
                    let prefix = match line.kind {
                        LineKind::Context => ' ',
                        LineKind::Added => '+',
                        LineKind::Removed => '-',
                        LineKind::Note => '\\',
                    };
                    let row = format!("{prefix}{}\n", line.text);
                    if out.len() + row.len() > MAX_REVIEW_BYTES {
                        out.push_str("[diff truncated]\n");
                        return out;
                    }
                    out.push_str(&row);
                }
            }
        }
        out
    }
}

#[derive(Default)]
struct FileBuilder {
    path: Option<String>,
    previous: Option<String>,
    status: FileStatus,
    hunks: Vec<DiffHunk>,
    hunk: Option<HunkBuilder>,
    added: usize,
    removed: usize,
    binary: bool,
}

#[derive(Default)]
struct HunkBuilder {
    header: String,
    old_line: u32,
    new_line: u32,
    lines: Vec<DiffLine>,
}

impl FileBuilder {
    fn finish_hunk(&mut self) {
        if let Some(hunk) = self.hunk.take() {
            self.hunks.push(DiffHunk {
                header: hunk.header,
                lines: hunk.lines,
            });
        }
    }

    fn finish(mut self) -> Option<DiffFile> {
        self.finish_hunk();
        let path = self.path?;
        let status = if self.binary {
            FileStatus::Binary
        } else {
            self.status
        };
        Some(DiffFile {
            path,
            previous: self.previous,
            status,
            hunks: self.hunks,
            added: self.added,
            removed: self.removed,
        })
    }
}

/// Parses `git diff` output. Unknown metadata lines are ignored; malformed
/// hunks are kept as ordinary text rather than aborting the whole view.
pub(crate) fn parse_unified(text: &str) -> DiffSnapshot {
    let mut snapshot = DiffSnapshot::default();
    let mut file: Option<FileBuilder> = None;
    for (line_count, raw) in text.lines().enumerate() {
        if line_count >= MAX_LINES || snapshot.files.len() >= MAX_FILES {
            snapshot.truncated = true;
            break;
        }
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(done) = file.take().and_then(FileBuilder::finish) {
                snapshot.files.push(done);
            }
            if snapshot.files.len() >= MAX_FILES {
                snapshot.truncated = true;
                break;
            }
            file = Some(FileBuilder {
                previous: git_header_path(rest, "a/"),
                ..FileBuilder::default()
            });
            continue;
        }
        let Some(current) = file.as_mut() else {
            continue;
        };
        if let Some(path) = line.strip_prefix("--- ") {
            current.finish_hunk();
            current.previous = (path != "/dev/null").then(|| strip_prefix_path(path, "a/"));
            continue;
        }
        if let Some(path) = line.strip_prefix("+++ ") {
            current.finish_hunk();
            if path != "/dev/null" {
                let path = strip_prefix_path(path, "b/");
                // A plain modification repeats the same path on both sides;
                // only a rename should retain a separate previous path.
                if current.previous.as_deref() == Some(path.as_str()) {
                    current.previous = None;
                }
                current.path = Some(path);
            } else if current.path.is_none() {
                // A deleted file has `+++ /dev/null`; the `---` side is the
                // only remaining path.
                current.path = current.previous.clone();
            }
            continue;
        }
        if line.starts_with("new file mode ") {
            current.status = FileStatus::Added;
            continue;
        }
        if line.starts_with("deleted file mode ") {
            current.status = FileStatus::Deleted;
            continue;
        }
        if let Some(path) = line.strip_prefix("rename from ") {
            current.status = FileStatus::Renamed;
            current.previous = Some(path.to_owned());
            continue;
        }
        if let Some(path) = line.strip_prefix("rename to ") {
            current.status = FileStatus::Renamed;
            current.path = Some(path.to_owned());
            continue;
        }
        if line.starts_with("Binary files ") || line == "GIT binary patch" {
            current.finish_hunk();
            current.binary = true;
            continue;
        }
        if let Some(hunk) = line.strip_prefix("@@ ") {
            current.finish_hunk();
            if let Some((old_line, new_line)) = parse_hunk_ranges(hunk) {
                current.hunk = Some(HunkBuilder {
                    header: line.to_owned(),
                    old_line,
                    new_line,
                    lines: Vec::new(),
                });
            }
            continue;
        }
        let Some(hunk) = current.hunk.as_mut() else {
            continue;
        };
        if line == "\\ No newline at end of file" {
            hunk.lines.push(DiffLine {
                kind: LineKind::Note,
                old_line: None,
                new_line: None,
                text: line.to_owned(),
            });
            continue;
        }
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => {
                current.added += 1;
                (LineKind::Added, &line[1..])
            }
            Some(b'-') => {
                current.removed += 1;
                (LineKind::Removed, &line[1..])
            }
            Some(b' ') => (LineKind::Context, &line[1..]),
            // A hunk can contain a bare empty line in malformed or old output.
            None => (LineKind::Context, ""),
            _ => (LineKind::Context, line),
        };
        let old_line =
            matches!(kind, LineKind::Context | LineKind::Removed).then_some(hunk.old_line);
        let new_line = matches!(kind, LineKind::Context | LineKind::Added).then_some(hunk.new_line);
        hunk.lines.push(DiffLine {
            kind,
            old_line,
            new_line,
            text: text.to_owned(),
        });
        if matches!(kind, LineKind::Context | LineKind::Removed) {
            hunk.old_line = hunk.old_line.saturating_add(1);
        }
        if matches!(kind, LineKind::Context | LineKind::Added) {
            hunk.new_line = hunk.new_line.saturating_add(1);
        }
    }
    if let Some(done) = file.and_then(FileBuilder::finish) {
        snapshot.files.push(done);
    }
    snapshot
}

fn git_header_path(rest: &str, prefix: &str) -> Option<String> {
    // `diff --git a/name b/name` is ambiguous for names with spaces. The
    // following `---`/`+++` lines are authoritative; this is only a fallback
    // for deleted files whose `+++ /dev/null` has no path.
    let rest = rest.trim();
    let first = rest.split_whitespace().next()?;
    Some(strip_prefix_path(first, prefix))
}

fn strip_prefix_path(path: &str, prefix: &str) -> String {
    path.strip_prefix(prefix).unwrap_or(path).to_owned()
}

fn parse_hunk_ranges(header: &str) -> Option<(u32, u32)> {
    let mut parts = header.split_whitespace();
    let old = parts.next()?.strip_prefix('-')?;
    let new = parts.next()?.strip_prefix('+')?;
    let old = old.split(',').next()?.parse::<u32>().ok()?;
    let new = new.split(',').next()?.parse::<u32>().ok()?;
    Some((old, new))
}

/// Native Git snapshot for one session checkout. The browser returns a
/// localized unavailable error; no subprocess is attempted there.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn snapshot(root: &Path) -> Result<DiffSnapshot, String> {
    if !root.is_dir() {
        return Err("会话目录不存在，无法读取 Git Diff。".into());
    }
    let mut truncated = false;
    // Prefer the full working-tree diff against HEAD. A repository without a
    // commit falls back to index/worktree diffs so the view still works. The
    // child stdout is read through a hard cap: a huge repository cannot make
    // `Command::output` allocate an unbounded buffer.
    let mut text = match git_bounded(
        root,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--unified=3",
            "HEAD",
            "--",
        ],
        MAX_DIFF_BYTES,
    ) {
        Ok((bytes, cut)) => {
            truncated |= cut;
            String::from_utf8_lossy(&bytes).into_owned()
        }
        Err(_) => {
            let (staged, staged_cut) = git_bounded(
                root,
                &[
                    "diff",
                    "--cached",
                    "--no-color",
                    "--no-ext-diff",
                    "--unified=3",
                    "--",
                ],
                MAX_DIFF_BYTES,
            )?;
            let (working, working_cut) = git_bounded(
                root,
                &["diff", "--no-color", "--no-ext-diff", "--unified=3", "--"],
                MAX_DIFF_BYTES,
            )?;
            truncated |= staged_cut || working_cut;
            format!(
                "{}{}",
                String::from_utf8_lossy(&staged),
                String::from_utf8_lossy(&working)
            )
        }
    };
    let (untracked, untracked_cut) = git_bounded(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        256 * 1024,
    )?;
    truncated |= untracked_cut;
    for path in untracked
        .split(|byte| *byte == 0)
        .filter(|row| !row.is_empty())
    {
        let path = String::from_utf8_lossy(path);
        if text.len() >= MAX_DIFF_BYTES {
            truncated = true;
            break;
        }
        text.push_str(&untracked_file_diff(root, &path));
    }
    truncated |= text.len() > MAX_DIFF_BYTES;
    if text.len() > MAX_DIFF_BYTES {
        text.truncate(text.floor_char_boundary(MAX_DIFF_BYTES));
    }
    let mut snapshot = parse_unified(&text);
    snapshot.truncated |= truncated;
    Ok(snapshot)
}

#[cfg(not(target_arch = "wasm32"))]
fn git_bounded(root: &Path, args: &[&str], limit: usize) -> Result<(Vec<u8>, bool), String> {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };

    let mut child = Command::new("git")
        .current_dir(root)
        .env("LC_ALL", "C")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法运行 git：{error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 git stdout".to_owned())?;
    let mut bytes = Vec::new();
    stdout
        .take(limit.saturating_add(1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取 git 输出失败：{error}"))?;
    let truncated = bytes.len() > limit;
    if truncated {
        bytes.truncate(limit);
    }
    let status = if truncated {
        let _ = child.kill();
        child.wait().ok()
    } else {
        child.wait().ok()
    };
    if !truncated && !status.is_some_and(|status| status.success()) {
        let mut stderr = String::new();
        if let Some(pipe) = child.stderr.take() {
            let _ = pipe.take(4096).read_to_string(&mut stderr);
        }
        return Err(format!(
            "git {} 失败：{}",
            args.first().copied().unwrap_or("diff"),
            stderr.trim()
        ));
    }
    Ok((bytes, truncated))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn snapshot(_root: &Path) -> Result<DiffSnapshot, String> {
    Err("浏览器没有本地 Git 仓库，无法生成 Diff；请使用桌面版。".into())
}

#[cfg(not(target_arch = "wasm32"))]
fn untracked_file_diff(root: &Path, path: &str) -> String {
    use std::fs;

    const MAX_UNTRACKED: u64 = 128 * 1024;
    let full = root.join(path);
    let Ok(metadata) = fs::symlink_metadata(&full) else {
        return String::new();
    };
    if !metadata.is_file() {
        return String::new();
    }
    let Ok(bytes) = fs::read(&full) else {
        return String::new();
    };
    if bytes.contains(&0) {
        return format!(
            "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\nBinary files /dev/null and b/{path} differ\n"
        );
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = if bytes.len() as u64 > MAX_UNTRACKED {
        &text[..text.floor_char_boundary(MAX_UNTRACKED as usize)]
    } else {
        &text
    };
    let lines: Vec<&str> = text.lines().take(MAX_LINES).collect();
    let mut out = format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n",
        lines.len()
    );
    for line in lines {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
diff --git a/src/main.rs b/src/main.rs
index 1111111..2222222 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,3 +1,4 @@
 fn main() {
-    old();
+    new();
+    more();
 }
diff --git a/new.txt b/new.txt
new file mode 100644
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+hello
+world
diff --git a/old.txt b/old.txt
deleted file mode 100644
--- a/old.txt
+++ /dev/null
@@ -1 +0,0 @@
-goodbye
";

    #[test]
    fn parses_files_hunks_counts_and_statuses() {
        let snapshot = parse_unified(SAMPLE);
        assert_eq!(snapshot.files.len(), 3);
        let main = &snapshot.files[0];
        assert_eq!(main.path, "src/main.rs");
        assert_eq!(main.status, FileStatus::Modified);
        assert_eq!((main.added, main.removed), (2, 1));
        assert_eq!(main.hunks[0].lines[1].old_line, Some(2));
        assert_eq!(main.hunks[0].lines[1].new_line, None);
        assert_eq!(main.hunks[0].lines[2].new_line, Some(2));
        assert_eq!(snapshot.files[1].status, FileStatus::Added);
        assert_eq!(snapshot.files[1].previous, None);
        assert_eq!(snapshot.files[2].status, FileStatus::Deleted);
        assert_eq!(snapshot.files[2].path, "old.txt");
        assert_eq!(snapshot.added(), 4);
        assert_eq!(snapshot.removed(), 2);
    }

    #[test]
    fn review_text_is_bounded_and_keeps_file_boundaries() {
        let snapshot = parse_unified(SAMPLE);
        let text = snapshot.review_text();
        assert!(text.contains("### src/main.rs [M]"));
        assert!(text.contains("+    new();"));
        assert!(text.len() <= MAX_REVIEW_BYTES);
    }

    #[test]
    fn parser_stops_at_the_file_limit() {
        let mut text = String::new();
        for index in 0..MAX_FILES + 2 {
            text.push_str(&format!(
                "diff --git a/f{index} b/f{index}\n--- a/f{index}\n+++ b/f{index}\n@@ -1 +1 @@\n-a\n+b\n"
            ));
        }
        let snapshot = parse_unified(&text);
        assert!(snapshot.truncated);
        assert_eq!(snapshot.files.len(), MAX_FILES);
    }

    #[cfg(target_arch = "wasm32")]
    #[wasm_bindgen_test::wasm_bindgen_test]
    fn browser_diff_is_explicitly_unavailable() {
        assert!(snapshot(Path::new("/")).is_err());
    }
}
