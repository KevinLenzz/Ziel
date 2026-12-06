use super::context::brief;
use super::*;

impl Session {
    pub(crate) fn new(title: String, workspace: usize, id: u64, config: AiConfig) -> Self {
        Self {
            title,
            workspace,
            node: None,
            active: 0,
            threads: vec![Thread::new(id, "主线".into(), None)],
            config,
            worktree: None,
            archived: false,
            parent: None,
            goal: None,
        }
    }
}

impl Thread {
    pub(crate) fn new(id: u64, name: String, forked_from: Option<u64>) -> Self {
        Self {
            id,
            name,
            forked_from,
            inherited: 0,
            bookmarks: BTreeSet::new(),
            summary: None,
            inbox: Vec::new(),
        }
    }

    pub fn has_bookmarks(&self) -> bool {
        !self.bookmarks.is_empty()
    }

    pub fn set_bookmark(&mut self, index: usize, bookmarked: bool) {
        if bookmarked {
            self.bookmarks.insert(index);
        } else {
            self.bookmarks.remove(&index);
        }
    }

    pub fn messages(&self) -> impl DoubleEndedIterator<Item = (u64, bool, &str)> {
        self.inbox
            .iter()
            .map(|m| (m.from, m.summary, m.body.as_str()))
    }

    pub(crate) fn receive(&mut self, from: u64, summary: bool, body: &str) -> Result<(), String> {
        let body = body.trim();
        if body.is_empty() || body.len() > 4096 {
            return Err("消息不能为空或超过 4096 字节".into());
        }
        // No text from another agent becomes an instruction/approval. Escape role-like
        // delimiters, and separately wrap the result as quoted User data at assembly time.
        let body = body.replace('<', "＜").replace('>', "＞");
        self.inbox.push(Message {
            from,
            summary,
            body,
        });
        Ok(())
    }

    pub(crate) fn summarize(
        &mut self,
        store: &mut dyn SessionStore,
        through: usize,
        limit: usize,
    ) -> Result<(), String> {
        self.summary = Some(self.build_summary(store, through, limit)?);
        Ok(())
    }

    pub(crate) fn build_summary(
        &self,
        store: &mut dyn SessionStore,
        through: usize,
        limit: usize,
    ) -> Result<Summary, String> {
        let (mut offset, mut text) = self
            .summary
            .as_ref()
            .filter(|s| s.through <= through)
            .map_or_else(|| (0, String::new()), |s| (s.through, s.text.clone()));
        while offset < through {
            let end = (offset + PAGE_SIZE).min(through);
            let page = store.page(self.id, end, end - offset)?;
            if page.len() != end - offset {
                return Err("摘要未更新：无法读取完整历史".into());
            }
            for pair in page {
                if pair.failed() {
                    continue;
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&brief(&pair));
                // Keep early decisions and the latest summarized turns when the checkpoint grows.
                if text.len() > limit {
                    let n = limit.saturating_sub("\n…\n".len());
                    let start = text.floor_char_boundary(n / 2);
                    let tail = text.ceil_char_boundary(text.len() - (n - start));
                    text = format!("{}\n…\n{}", &text[..start], &text[tail..]);
                }
            }
            offset = end;
        }
        Ok(Summary { through, text })
    }
}
