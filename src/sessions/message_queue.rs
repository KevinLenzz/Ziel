//! Unsent user messages belong to the conversation branch that queued them.
//!
//! Queues and edit drafts are memory-only, like attachment drafts. A queue is
//! paused on stop or failure so it never silently sends another message after
//! the user stopped a request. Submission contexts are built when a row is sent.

use std::collections::VecDeque;

use crate::attachments::Attachment;

const MAX_MESSAGES: usize = 32;
const MAX_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct Message {
    pub id: u64,
    pub text: String,
    pub files: Vec<Attachment>,
}

impl Message {
    fn size(&self) -> usize {
        self.files.iter().fold(self.text.len(), |size, file| {
            size.saturating_add(file.data.len())
                .saturating_add(file.text.len())
        })
    }
}

pub(crate) struct Edit {
    pub id: u64,
    pub text: String,
    pub focus: bool,
}

#[derive(Default)]
pub(crate) struct Queue {
    messages: VecDeque<Message>,
    next_id: u64,
    pub edit: Option<Edit>,
    pub steer: Option<u64>,
    pub paused: bool,
}

impl Queue {
    #[cfg(test)]
    pub fn messages(&self) -> &VecDeque<Message> {
        &self.messages
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
        self.edit = None;
        self.steer = None;
        self.paused = false;
        // Do not recycle IDs: an old run may still report a committed steer.
    }

    pub fn ui_parts(&mut self) -> (&VecDeque<Message>, &mut Option<Edit>) {
        (&self.messages, &mut self.edit)
    }

    pub fn can_send(&self, id: u64) -> bool {
        self.edit.as_ref().is_none_or(|edit| edit.id != id)
            && self.messages.iter().any(|row| row.id == id)
    }

    pub fn push(&mut self, text: String, files: Vec<Attachment>) -> Result<(), Message> {
        let message = Message {
            id: self.next_id,
            text,
            files,
        };
        if self.messages.len() >= MAX_MESSAGES || !self.fits(message.size(), None) {
            return Err(message);
        }
        self.next_id += 1;
        self.messages.push_back(message);
        Ok(())
    }

    fn fits(&self, bytes: usize, replacing: Option<u64>) -> bool {
        self.messages
            .iter()
            .filter(|row| replacing != Some(row.id))
            .fold(bytes, |size, row| size.saturating_add(row.size()))
            <= MAX_BYTES
    }

    pub fn begin_edit(&mut self, id: u64) {
        if self.edit.is_none()
            && let Some(message) = self.messages.iter().find(|row| row.id == id)
        {
            self.edit = Some(Edit {
                id,
                text: message.text.clone(),
                focus: true,
            });
            if self.steer == Some(id) {
                self.steer = None;
            }
        }
    }

    pub fn save_edit(&mut self) -> bool {
        let Some(edit) = &self.edit else { return false };
        let Some(row) = self.messages.iter().find(|row| row.id == edit.id) else {
            return false;
        };
        let bytes = row
            .size()
            .saturating_sub(row.text.len())
            .saturating_add(edit.text.len());
        if (edit.text.trim().is_empty() && row.files.is_empty()) || !self.fits(bytes, Some(edit.id))
        {
            return false;
        }
        if let Some(edit) = self.edit.take()
            && let Some(row) = self.messages.iter_mut().find(|row| row.id == edit.id)
        {
            row.text = edit.text;
        }
        true
    }

    pub fn toggle_steer(&mut self, id: u64) {
        if self.can_send(id) {
            self.steer = (self.steer != Some(id)).then_some(id);
        }
    }

    /// The worker may have committed before it saw a revocation. Never replace
    /// a revoked authorization with a different row at the interrupted boundary.
    pub fn accept_steer(&mut self, row: u64) -> bool {
        let accepted = !self.paused && self.steer == Some(row) && self.can_send(row);
        if !accepted {
            self.paused = true;
            self.steer = None;
        }
        accepted
    }

    pub fn pause(&mut self) {
        self.paused = true;
        self.steer = None;
    }

    pub fn next(&self) -> Option<u64> {
        let id = self
            .steer
            .or_else(|| self.messages.front().map(|row| row.id))?;
        (!self.paused && self.edit.as_ref().is_none_or(|edit| edit.id != id)).then_some(id)
    }

    /// A failed send keeps the exact row and its original position.
    pub fn take(&mut self, id: u64) -> Option<(usize, Message)> {
        if self.edit.as_ref().is_some_and(|edit| edit.id == id) {
            return None;
        }
        let position = self.messages.iter().position(|row| row.id == id)?;
        self.messages.remove(position).map(|row| (position, row))
    }

    pub fn restore(&mut self, position: usize, row: Message) {
        self.messages.insert(position, row);
        self.paused = true;
    }

    pub fn remove(&mut self, id: u64) {
        if self.edit.as_ref().is_some_and(|edit| edit.id == id) {
            self.edit = None;
        }
        self.take(id);
        self.sent(id);
    }

    pub fn sent(&mut self, id: u64) {
        if self.steer == Some(id) {
            self.steer = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cleared_rows_are_never_reissued_or_dispatched() {
        let mut queue = Queue::default();
        for text in ["one", "two"] {
            assert!(queue.push(text.into(), vec![]).is_ok());
        }
        queue.toggle_steer(1);
        let old = queue.next().unwrap();
        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(queue.next(), None);
        // The worker from the old run can still report its committed row.
        assert!(!queue.accept_steer(old));
        assert!(queue.paused);
        assert!(queue.push("three".into(), vec![]).is_ok());
        assert_ne!(queue.messages().front().map(|row| row.id), Some(old));
        queue.paused = false;
        assert_eq!(queue.next(), Some(2));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn stale_steer_reports_pause_instead_of_using_another_row() {
        let mut queue = Queue::default();
        for text in ["first", "second"] {
            assert!(queue.push(text.into(), vec![]).is_ok());
        }
        queue.toggle_steer(1);
        // A revoked steer must not silently fall back to the FIFO head.
        assert!(!queue.accept_steer(0));
        assert!(queue.paused);
        assert_eq!(queue.steer, None);
        assert_eq!(queue.next(), None);

        queue.paused = false;
        queue.toggle_steer(1);
        assert!(queue.accept_steer(1));
        assert_eq!(queue.next(), Some(1));
        assert_eq!(queue.take(1).map(|(position, _)| position), Some(1));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn removing_and_editing_preserve_the_rest_of_the_fifo() {
        let mut queue = Queue::default();
        for text in ["one", "two", "three"] {
            assert!(queue.push(text.into(), vec![]).is_ok());
        }
        queue.remove(1);
        assert_eq!(queue.len(), 2);
        let ids = queue
            .messages()
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, [0, 2]);
        queue.begin_edit(0);
        // The edited row is never dispatched while its text is being changed.
        assert_eq!(queue.next(), None);
        assert!(queue.take(0).is_none());
        queue.edit.as_mut().unwrap().text = "one revised".into();
        assert!(queue.save_edit());
        assert_eq!(queue.next(), Some(0));
        assert_eq!(
            queue.messages().front().map(|row| row.text.as_str()),
            Some("one revised")
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn edit_pauses_fifo_and_restore_keeps_position() {
        let mut queue = Queue::default();
        for text in ["first", "second"] {
            assert!(queue.push(text.into(), vec![]).is_ok());
        }
        queue.begin_edit(0);
        assert_eq!(queue.next(), None);
        queue.edit.as_mut().unwrap().text = " ".into();
        assert!(!queue.save_edit());
        queue.edit.as_mut().unwrap().text = "first revised".into();
        assert!(queue.save_edit());
        queue.toggle_steer(1);
        assert_eq!(queue.next(), Some(1));
        queue.toggle_steer(1);
        let (position, row) = queue.take(queue.next().unwrap()).unwrap();
        assert_eq!(row.text, "first revised");
        queue.restore(position, row);
        assert_eq!(queue.next(), None);
        queue.paused = false;
        assert_eq!(queue.next(), Some(0));
        queue.begin_edit(0);
        queue.remove(0);
        assert!(queue.edit.is_none());
        assert_eq!(queue.next(), Some(1));
    }
}
