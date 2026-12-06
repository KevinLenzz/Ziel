//! Platform-neutral command policy and native sandbox decisions.
//!
//! The browser has no local process to sandbox, but it still shares the rule
//! evaluator with the desktop build so imported configuration and tests have
//! identical semantics. Native execution is the only place that may invoke
//! `bwrap`; if the sandbox is requested but unavailable, the call fails rather
//! than silently running unsandboxed.

use std::sync::mpsc::SyncSender;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SandboxMode {
    #[default]
    Off,
    WorkspaceWrite,
    ReadOnly,
}

impl SandboxMode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Off => "关闭（继承应用权限）",
            Self::WorkspaceWrite => "工作区可写（bubblewrap）",
            Self::ReadOnly => "只读（bubblewrap）",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ApprovalPolicy {
    #[default]
    Never,
    OnRequest,
}

impl ApprovalPolicy {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Never => "不询问（仅按规则/沙箱执行）",
            Self::OnRequest => "需要时询问",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RuleAction {
    Allow,
    Ask,
    Deny,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExecRule {
    pub prefix: String,
    pub action: RuleAction,
}

/// A request from a native worker to the UI thread. The worker blocks on the
/// response channel; the UI can still repaint and cancel/timeout.
pub(crate) struct ApprovalRequest {
    pub command: String,
    pub cwd: String,
    pub reply: SyncSender<bool>,
}

/// Native command execution is the only consumer of these decisions. The
/// configuration and rule types stay shared for TOML round-trips and the UI.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Allow,
    Ask,
    Deny,
}

/// Longest matching prefix wins. A rule with an empty prefix is ignored so a
/// malformed config cannot turn every command into an allow/deny rule.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) fn evaluate(rules: &[ExecRule], command: &str) -> Decision {
    let command = command.trim_start();
    let mut best: Option<(usize, RuleAction)> = None;
    for rule in rules {
        let prefix = rule.prefix.trim();
        if prefix.is_empty() || !command.starts_with(prefix) {
            continue;
        }
        if best.is_none_or(|(length, _)| prefix.len() > length) {
            best = Some((prefix.len(), rule.action));
        }
    }
    best.map_or(Decision::Ask, |(_, action)| match action {
        RuleAction::Allow => Decision::Allow,
        RuleAction::Ask => Decision::Ask,
        RuleAction::Deny => Decision::Deny,
    })
}

/// Whether this target can enforce a local process sandbox. The browser can
/// still evaluate rules but cannot run the command in the first place.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const fn native_sandbox_supported() -> bool {
    !cfg!(target_arch = "wasm32")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(prefix: &str, action: RuleAction) -> ExecRule {
        ExecRule {
            prefix: prefix.into(),
            action,
        }
    }

    #[test]
    fn longest_prefix_wins_and_unknown_commands_ask() {
        let rules = [
            rule("git", RuleAction::Allow),
            rule("git push", RuleAction::Deny),
            rule("rm -rf /", RuleAction::Deny),
            rule("", RuleAction::Allow),
        ];
        assert_eq!(evaluate(&rules, "git status"), Decision::Allow);
        assert_eq!(evaluate(&rules, "git push origin main"), Decision::Deny);
        assert_eq!(evaluate(&rules, "cargo test"), Decision::Ask);
        assert_eq!(evaluate(&rules, "rm -rf /tmp/x"), Decision::Deny);
    }

    #[test]
    fn missing_or_blank_rules_do_not_grant_blanket_permission() {
        assert_eq!(evaluate(&[], "ls"), Decision::Ask);
        assert_eq!(
            evaluate(&[rule("  ", RuleAction::Allow)], "ls"),
            Decision::Ask
        );
    }
}
