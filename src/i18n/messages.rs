use super::{Key, Lang, t};

/// Count label for archive rows; kept here so both languages stay together.
pub(crate) fn archive_session_count(lang: Lang, count: usize) -> String {
    match lang {
        Lang::Zh => format!("{count} 个会话"),
        Lang::En => format!("{count} sessions"),
    }
}

/// Status text shown after archiving one or more sessions in the sidebar.
pub(crate) fn archived_sessions(lang: Lang, count: usize) -> String {
    if count == 1 {
        return t(lang, Key::ArchiveSessionDone).to_owned();
    }
    match lang {
        Lang::Zh => format!("已归档 {count} 个对话"),
        Lang::En => format!("{count} sessions archived"),
    }
}

/// Confirmation text for permanently deleting an archived session.
pub(crate) fn delete_session_prompt(
    lang: Lang,
    title: &str,
    branches: usize,
    total: usize,
) -> String {
    let derived = total.saturating_sub(1);
    match lang {
        Lang::Zh => {
            if derived == 0 {
                format!("永远删除会话「{title}」及其 {branches} 个分支？")
            } else {
                format!("永远删除会话「{title}」及其 {branches} 个分支和 {derived} 个派生会话？")
            }
        }
        Lang::En => {
            let branches = if branches == 1 {
                "its 1 branch".to_owned()
            } else {
                format!("its {branches} branches")
            };
            if derived == 0 {
                format!("Delete session \"{title}\" and {branches} forever?")
            } else {
                let derived = if derived == 1 {
                    "1 derived session".to_owned()
                } else {
                    format!("{derived} derived sessions")
                };
                format!("Delete session \"{title}\", {branches}, and {derived} forever?")
            }
        }
    }
}

/// Confirmation text for permanently deleting an archived workspace. The
/// count includes derived sessions outside the workspace that cascade with it.
pub(crate) fn delete_workspace_prompt(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("永远删除工作区「{title}」？")
            } else {
                format!("永远删除工作区「{title}」及其全部 {sessions} 个会话？")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Delete workspace \"{title}\" forever?")
            } else if sessions == 1 {
                format!("Delete workspace \"{title}\" and its 1 session forever?")
            } else {
                format!("Delete workspace \"{title}\" and all {sessions} sessions forever?")
            }
        }
    }
}

/// Confirmation text for permanently deleting an archived node. Its sessions
/// and derived child sessions cascade with it.
pub(crate) fn delete_node_prompt(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("永远删除节点「{title}」？")
            } else {
                format!("永远删除节点「{title}」及其全部 {sessions} 个会话？")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Delete node \"{title}\" forever?")
            } else if sessions == 1 {
                format!("Delete node \"{title}\" and its 1 session forever?")
            } else {
                format!("Delete node \"{title}\" and all {sessions} sessions forever?")
            }
        }
    }
}

/// Success toast after a permanent session deletion.
pub(crate) fn deleted_session(lang: Lang, title: &str, sessions: usize) -> String {
    let derived = sessions.saturating_sub(1);
    match lang {
        Lang::Zh => {
            if derived == 0 {
                format!("已永远删除会话「{title}」")
            } else {
                format!("已永远删除会话「{title}」及其 {derived} 个派生会话")
            }
        }
        Lang::En => {
            if derived == 0 {
                format!("Permanently deleted session \"{title}\"")
            } else if derived == 1 {
                format!("Permanently deleted session \"{title}\" and 1 derived session")
            } else {
                format!("Permanently deleted session \"{title}\" and {derived} derived sessions")
            }
        }
    }
}

/// Success toast after a permanent workspace deletion.
pub(crate) fn deleted_workspace(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("已永远删除工作区「{title}」")
            } else {
                format!("已永远删除工作区「{title}」及其 {sessions} 个会话")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Permanently deleted workspace \"{title}\"")
            } else if sessions == 1 {
                format!("Permanently deleted workspace \"{title}\" and its 1 session")
            } else {
                format!("Permanently deleted workspace \"{title}\" and its {sessions} sessions")
            }
        }
    }
}

/// Success toast after a permanent node deletion.
pub(crate) fn deleted_node(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("已永远删除节点「{title}」")
            } else {
                format!("已永远删除节点「{title}」及其 {sessions} 个会话")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Permanently deleted node \"{title}\"")
            } else if sessions == 1 {
                format!("Permanently deleted node \"{title}\" and its 1 session")
            } else {
                format!("Permanently deleted node \"{title}\" and its {sessions} sessions")
            }
        }
    }
}

/// Warning shown when transcript files could not be removed after the book
/// itself was updated. The sessions still disappear from the UI.
pub(crate) fn delete_incomplete(lang: Lang, failures: &[String]) -> String {
    format!("{}{}", t(lang, Key::DeleteIncomplete), failures.join("; "))
}

/// Turns an attachment read failure into a localized line for the toast.
pub(crate) fn transcription_error(lang: Lang, error: crate::voice::TranscriptionError) -> String {
    use crate::voice::TranscriptionError;
    let key = match error {
        TranscriptionError::MissingEndpoint => Key::VoiceMissingEndpoint,
        TranscriptionError::MissingKey => Key::VoiceCredentialRequired,
        TranscriptionError::Authentication(_) => Key::VoiceAuthFailed,
        TranscriptionError::RateLimited => Key::VoiceRateLimited,
        TranscriptionError::Http(_) => Key::VoiceHttpFailed,
        TranscriptionError::Network => Key::VoiceNetworkFailed,
        TranscriptionError::AdapterRequest => Key::VoiceRequestInvalid,
        TranscriptionError::AdapterResponse => Key::VoiceResponseInvalid,
    };
    let message = t(lang, key);
    match error {
        TranscriptionError::Authentication(status) | TranscriptionError::Http(status) => {
            format!("{message} (HTTP {status})")
        }
        _ => message.to_owned(),
    }
}

pub(crate) fn attachment_error(lang: Lang, error: &crate::attachments::AttachmentError) -> String {
    use crate::attachments::AttachmentError;
    let clean = |value: &str| value.trim().to_owned();
    let (sep, open, close) = match lang {
        Lang::Zh => ("：", "（", "）"),
        Lang::En => (": ", " (", ")"),
    };
    match error {
        AttachmentError::TooMany { max } => match lang {
            Lang::Zh => format!("{}（最多 {max} 个）", t(lang, Key::AttachmentTooMany)),
            Lang::En => format!("{} (max {max})", t(lang, Key::AttachmentTooMany)),
        },
        AttachmentError::TooLarge { name, bytes } => format!(
            "{}{sep}{}{open}{} KiB{close}",
            t(lang, Key::AttachmentTooLarge),
            clean(name),
            bytes / 1024
        ),
        AttachmentError::Empty { name } => {
            format!("{}{sep}{}", t(lang, Key::AttachmentEmpty), clean(name))
        }
        #[cfg(not(target_arch = "wasm32"))]
        AttachmentError::ReadFailed { name, detail } => {
            let label = t(lang, Key::AttachmentReadFailed);
            if name.trim().is_empty() {
                format!("{label}{sep}{detail}")
            } else {
                format!("{label}{sep}{}{open}{detail}{close}", clean(name))
            }
        }
        #[cfg(target_arch = "wasm32")]
        AttachmentError::Unavailable => t(lang, Key::AttachmentUnavailable).to_owned(),
    }
}

/// One-line list of attached file names shown under a sent message.
pub(crate) fn attachment_summary(lang: Lang, names: &[String]) -> String {
    let (separator, colon) = match lang {
        Lang::Zh => ("、", "："),
        Lang::En => (", ", ": "),
    };
    format!(
        "{}{colon}{}",
        t(lang, Key::AttachmentSummary),
        names.join(separator)
    )
}

/// Renders a stored attachment fallback notice.
pub(crate) fn reply_notice(lang: Lang, notice: &crate::attachment_flow::ReplyNotice) -> String {
    use crate::attachment_flow::NoticeKind;
    let (key, subject_first) = match notice.kind {
        NoticeKind::ImagePrimaryUnsupported => (Key::ReplyNoticeImageUnsupported, true),
        NoticeKind::ImageFallback => (Key::ReplyNoticeImageFallback, false),
        NoticeKind::ImageFallbackFailed => (Key::ReplyNoticeImageFailed, false),
        NoticeKind::ImageNoProvider => (Key::ReplyNoticeImageMissing, false),
        NoticeKind::DocumentNativeFailed => (Key::ReplyNoticeDocNativeFailed, true),
        NoticeKind::DocumentFallback => (Key::ReplyNoticeDocFallback, false),
        NoticeKind::DocumentFallbackFailed => (Key::ReplyNoticeDocFailed, false),
        NoticeKind::DocumentNoParser => (Key::ReplyNoticeDocMissing, false),
        NoticeKind::DocumentUploadFailed => (Key::ReplyNoticeDocUploadFailed, false),
        NoticeKind::PdfRenderedImages => (Key::ReplyNoticePdfRendered, false),
        NoticeKind::PdfRenderFailed => (Key::ReplyNoticePdfRenderFailed, false),
        NoticeKind::LocalExtractionFailed => (Key::ReplyNoticeLocalExtraction, false),
        NoticeKind::LegacyScan => (Key::ReplyNoticeLegacy, false),
        NoticeKind::UnsupportedFormat => (Key::ReplyNoticeUnsupported, false),
        NoticeKind::ReplyInterrupted => (Key::QueueInterrupted, false),
        NoticeKind::ReplyFailed => (Key::ReplyFailed, false),
        NoticeKind::RegenerationInterrupted => (Key::RegenerationInterrupted, false),
        NoticeKind::ReviewFailed => (Key::ReviewFailed, false),
    };
    let label = t(lang, key);
    let subject = notice.subject.trim();
    let detail = notice.detail.trim();
    let (colon, open, close) = match lang {
        Lang::Zh => ("：", "（", "）"),
        Lang::En => (": ", " (", ")"),
    };
    let mut out = if subject.is_empty() {
        label.to_owned()
    } else if subject_first {
        format!("{label}{colon}{subject}")
    } else {
        format!("{subject}{colon}{label}")
    };
    if !detail.is_empty() {
        out.push_str(open);
        out.push_str(detail);
        out.push_str(close);
    }
    out
}

pub(crate) fn prompt_title(lang: Lang, prompt: crate::prompts::Prompt) -> &'static str {
    use crate::prompts::Prompt::*;
    let (zh, en) = match prompt {
        Conversation => ("对话补充指引", "Conversation guidance"),
        ConfigAssistant => ("配置助手指引", "Configuration assistant guidance"),
        Review => ("第二模型审阅指引", "Second-model review guidance"),
        ContextReference => ("会话参考资料附加指引", "Conversation reference guidance"),
        FileOnly => ("仅附件消息的默认提问", "Attachment-only default question"),
        ImageReference => ("图片回退识别附加指引", "Image fallback reference guidance"),
        DocumentReference => (
            "文档回退解析附加指引",
            "Document fallback reference guidance",
        ),
        WebSearch => ("搜索工具说明", "Search tool description"),
        WebEmptyQuery => ("空搜索词指引", "Empty search query guidance"),
        WebNoResults => ("无搜索结果指引", "No search results guidance"),
        WebFailure => ("搜索失败指引", "Search failure guidance"),
        WebEvidence => ("搜索结果引用指引", "Search citation guidance"),
        WebRetry => ("搜索工具名纠正", "Search tool name correction"),
        Pane => ("分屏工具说明", "Pane tool description"),
        Desktop => ("桌面操作工具说明", "Desktop tool description"),
        FindSkills => ("发现技能工具说明", "Skill discovery tool description"),
        ReadSkill => ("阅读技能工具说明", "Read skill tool description"),
        PaneSkill => ("分屏控制技能", "Pane control skill"),
        DocumentSkill => ("文档解析技能", "Document parsing skill"),
        VisionSkill => ("图片识别回退技能", "Vision fallback skill"),
        WasmParserSkill => ("Web 文档解析器技能", "Web document parser skill"),
        RepoNodeZh => ("Repo Node 模板（中文）", "Repo Node template (Chinese)"),
        RepoNodeEn => ("Repo Node 模板（英文）", "Repo Node template (English)"),
    };
    match lang {
        Lang::Zh => zh,
        Lang::En => en,
    }
}

/// Hover text for a composer attachment chip.
pub(crate) fn attachment_hover(lang: Lang, name: &str, bytes: u64, truncated: bool) -> String {
    let mut text = match lang {
        Lang::Zh => format!("{name}\n{bytes} 字节"),
        Lang::En => format!("{name}\n{bytes} bytes"),
    };
    if truncated {
        text.push('\n');
        text.push_str(t(lang, Key::AttachmentTruncated));
    }
    text
}
