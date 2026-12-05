//! Frame-driven provider jobs shared by the native and browser UI. Transport callbacks
//! write only to their own mailboxes; scheduling and UI updates stay on the UI thread.

use std::{
    collections::VecDeque,
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    vec,
};

use crate::{
    agent_runtime::{self, RunControl, RunEvent, RunTask, RuntimeOptions, SearchRequest},
    attachment_flow::{ReplyNotice, RunAttachments},
    provider::{ErrorKind, ModelKey, ProviderError, ProviderEvent, Role, demo_reply},
    provider_transport::Endpoint,
    reasoning,
    reply_meta::SourceRef,
};

const MAX_RUNNING: usize = 3;
type Wake = Box<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JobState {
    Queued,
    Running,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct JobEvent {
    pub thread: u64,
    pub update: JobUpdate,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum JobUpdate {
    Started,
    Token(String),
    Reasoning(reasoning::Update),
    /// A display-only fallback or failure notice shown next to the answer.
    Notice(ReplyNotice),
    /// Web results collected before the terminal event. Arrives before
    /// `Finished` on a successful search-enabled run.
    Sources(Vec<SourceRef>),
    Finished(Result<String, ProviderError>),
    /// The run yielded to this exact queued row at a tool or stage boundary.
    Steered(u64),
}

#[derive(Default)]
pub(crate) struct Jobs {
    queued: VecDeque<Queued>,
    running: Vec<Running>,
}

/// One remote send's immutable inputs. Grouped so the scheduler call stays
/// readable and impossible to call with mismatched attachment data.
pub(crate) struct SendPlan {
    pub messages: Vec<(Role, String)>,
    pub search: Option<SearchRequest>,
    pub attachments: RunAttachments,
    /// Present for real-model sends; the demo provider never calls tools.
    pub pane_control: Option<crate::pane_control::Control>,
    /// Whether this send may type into an already-connected terminal. Captured
    /// from the session permission alongside the workspace tools so a queued
    /// send cannot gain terminal input after the user lowers permissions.
    pub terminal_input: bool,
    /// Present only when the native `agent-desktop` bridge is enabled and
    /// resolvable. The wasm build always leaves this `None`.
    pub desktop: Option<crate::desktop::DesktopAccess>,
    /// Native-only workspace tools, captured with the permission tier that was
    /// active when the user sent the message. The wasm build leaves this `None`.
    pub workspace: Option<crate::workspace_tools::Access>,
    /// Captured on authorization; later settings changes do not change a queued send.
    pub runtime: RuntimeOptions,
}

impl Jobs {
    /// `None` explicitly selects the local demo. A configured endpoint never falls back
    /// to demo output. `wake` schedules a UI poll and may be called from the transport worker.
    pub(crate) fn submit(
        &mut self,
        thread: u64,
        endpoint: Option<Endpoint>,
        model: ModelKey,
        model_label: String,
        plan: SendPlan,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), String> {
        if self.is_active(thread) {
            return Err("This thread already has a queued or running request".into());
        }
        let request = match endpoint {
            Some(endpoint) => Request::Remote {
                endpoint,
                model,
                model_label,
                // Box the provider, attachment and runtime snapshots so they
                // don't grow the demo variant that shares this queue.
                plan: Box::new(plan),
            },
            None if plan.runtime.review.is_some() => {
                return Err("Review requires a real primary model".into());
            }
            None => Request::Demo(
                plan.messages
                    .into_iter()
                    .rfind(|(role, _)| *role == Role::User)
                    .map_or_else(String::new, |(_, text)| text),
            ),
        };
        wake();
        self.queued.push_back(Queued {
            thread,
            request,
            wake: Box::new(wake),
            steer: None,
        });
        Ok(())
    }

    pub(crate) fn state(&self, thread: u64) -> Option<JobState> {
        if self
            .running
            .iter()
            .any(|job| job.thread == thread && job.reply.is_some())
        {
            Some(JobState::Running)
        } else if self.queued.iter().any(|job| job.thread == thread) {
            Some(JobState::Queued)
        } else {
            None
        }
    }

    pub(crate) fn is_active(&self, thread: u64) -> bool {
        self.state(thread).is_some()
    }

    /// Replace the authorized row on this run (even if still awaiting a slot).
    pub(crate) fn steer(&mut self, thread: u64, row: Option<u64>) {
        if let Some(job) = self.queued.iter_mut().find(|job| job.thread == thread) {
            job.steer = row;
        } else if let Some(job) = self
            .running
            .iter()
            .find(|job| job.thread == thread && job.reply.is_some())
            && let Source::Remote { control, .. } = &job.source
        {
            control.steer(row);
        }
    }

    /// Stop displaying this job immediately. The caller handles the stopped UI state;
    /// neither buffered output nor a synthetic `Finished` is returned for this job.
    pub(crate) fn cancel(&mut self, thread: u64) -> bool {
        if let Some(index) = self.queued.iter().position(|job| job.thread == thread) {
            self.queued.remove(index);
            return true;
        }
        let Some(index) = self
            .running
            .iter()
            .position(|job| job.thread == thread && job.reply.is_some())
        else {
            return false;
        };
        match &self.running[index].source {
            Source::Demo { wake, .. } => {
                wake();
                self.running.remove(index);
            }
            Source::Remote { mailbox, control } => {
                mailbox.lock().cancel();
                control.cancel();
                // Keep the slot until the worker unwinds. An idle network stream
                // wakes on abort; an in-progress synchronous step cannot be preempted.
                self.running[index].reply = None;
            }
        }
        true
    }

    /// Call once per UI frame, independent of the selected thread. Tokens are append-only
    /// progress; `Finished(Ok(..))` contains the entire reply, not another delta.
    pub(crate) fn poll(&mut self) -> Vec<JobEvent> {
        self.poll_with(|endpoint, model, model_label, plan, relay, task| {
            let SendPlan {
                messages,
                search,
                attachments,
                pane_control,
                terminal_input,
                desktop,
                workspace,
                runtime,
            } = plan;
            let (base_url, api_key) = endpoint.rig_parts();
            // A stored key belongs to the base it was discovered from. Keep the
            // adapter's binding check instead of sending a stale key through rig:
            // this path rejects before any request is encoded.
            if model.provider != base_url || model.model.trim().is_empty() {
                endpoint.chat(model, messages, move |event| relay.push(event));
                return;
            }
            agent_runtime::start(
                agent_runtime::RunRequest {
                    base_url,
                    api_key,
                    model: model.model,
                    model_label,
                    messages,
                    search,
                    attachments,
                    pane_control,
                    terminal_input,
                    desktop,
                    workspace,
                }
                .with_runtime(runtime),
                task,
                move |event| match event {
                    RunEvent::Provider(event) => relay.push(event),
                    RunEvent::Notice(notice) => relay.push_notice(notice),
                    RunEvent::Steered(row) => relay.steered(row),
                },
            );
        })
    }

    fn poll_with(
        &mut self,
        mut start_remote: impl FnMut(Endpoint, ModelKey, String, SendPlan, Relay, RunTask),
    ) -> Vec<JobEvent> {
        let mut events = Vec::new();
        self.running.retain_mut(|job| job.poll(&mut events));

        while self.running.len() < MAX_RUNNING {
            // FIFO among eligible jobs. A replacement may queue behind its own stopped
            // transport, but must not block other threads from using available slots.
            let Some(index) = self
                .queued
                .iter()
                .position(|queued| !self.running.iter().any(|job| job.thread == queued.thread))
            else {
                break;
            };
            let Some(Queued {
                thread,
                request,
                wake,
                steer,
            }) = self.queued.remove(index)
            else {
                break;
            };
            events.push(JobEvent {
                thread,
                update: JobUpdate::Started,
            });
            let source = match request {
                Request::Demo(prompt) => {
                    wake();
                    Source::Demo {
                        steps: demo_reply(&prompt).into_iter(),
                        inbox: Box::default(),
                        wake,
                    }
                }
                Request::Remote {
                    endpoint,
                    model,
                    model_label,
                    plan,
                } => {
                    let mailbox = Arc::new(Mailbox::default());
                    let relay = Relay {
                        mailbox: Arc::downgrade(&mailbox),
                        wake,
                    };
                    let (control, task) = RunControl::new(steer);
                    start_remote(endpoint, model, model_label, *plan, relay, task);
                    Source::Remote { mailbox, control }
                }
            };
            self.running.push(Running {
                thread,
                source,
                reply: Some(String::new()),
            });
        }
        events
    }
}

struct Queued {
    thread: u64,
    request: Request,
    wake: Wake,
    steer: Option<u64>,
}

enum Request {
    Demo(String),
    Remote {
        endpoint: Endpoint,
        model: ModelKey,
        model_label: String,
        plan: Box<SendPlan>,
    },
}

struct Running {
    thread: u64,
    source: Source,
    // None is a stopped remote request that still occupies a concurrency slot.
    reply: Option<String>,
}

impl Running {
    /// Returns whether the source still occupies a slot.
    fn poll(&mut self, events: &mut Vec<JobEvent>) -> bool {
        let Batch {
            text,
            reasoning,
            notices,
            sources,
            terminal,
        } = self.source.poll();
        let Some(reply) = &mut self.reply else {
            return terminal.is_none();
        };
        for notice in notices {
            events.push(JobEvent {
                thread: self.thread,
                update: JobUpdate::Notice(notice),
            });
        }
        if let Some(reasoning) = reasoning {
            events.push(JobEvent {
                thread: self.thread,
                update: JobUpdate::Reasoning(reasoning),
            });
        }
        if !text.is_empty() {
            reply.push_str(&text);
            events.push(JobEvent {
                thread: self.thread,
                update: JobUpdate::Token(text),
            });
        }
        if let Some(result) = terminal {
            if !sources.is_empty() {
                events.push(JobEvent {
                    thread: self.thread,
                    update: JobUpdate::Sources(sources),
                });
            }
            events.push(JobEvent {
                thread: self.thread,
                update: match result {
                    Terminal::Done => JobUpdate::Finished(Ok(mem::take(reply))),
                    Terminal::Error(error) => JobUpdate::Finished(Err(error)),
                    Terminal::Steered(row) => JobUpdate::Steered(row),
                },
            });
            return false;
        }
        true
    }
}

enum Source {
    Demo {
        steps: vec::IntoIter<ProviderEvent>,
        inbox: Box<Inbox>,
        wake: Wake,
    },
    Remote {
        mailbox: Arc<Mailbox>,
        control: RunControl,
    },
}

impl Source {
    fn poll(&mut self) -> Batch {
        match self {
            Self::Demo { steps, inbox, wake } => {
                // The local provider emits text and then Done. Keep those on separate frames.
                inbox.push(steps.next().unwrap_or_else(stream_ended));
                if inbox.batch.terminal.is_none() {
                    wake();
                }
                mem::take(&mut inbox.batch)
            }
            Self::Remote { mailbox, .. } => mem::take(&mut mailbox.lock().batch),
        }
    }
}

#[derive(Default)]
struct Batch {
    text: String,
    reasoning: Option<reasoning::Update>,
    notices: Vec<ReplyNotice>,
    sources: Vec<SourceRef>,
    terminal: Option<Terminal>,
}

enum Terminal {
    Done,
    Error(ProviderError),
    Steered(u64),
}

#[derive(Default)]
struct Mailbox(Mutex<Inbox>);

impl Mailbox {
    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

// The callback only knows its own mailbox, never a thread ID it could use to reach a
// replacement job. When Jobs goes away the weak reference stops delivering or waking.
struct Relay {
    mailbox: Weak<Mailbox>,
    wake: Wake,
}

impl Relay {
    fn push(&self, event: ProviderEvent) {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let needs_poll = mailbox.lock().push(event);
            if needs_poll {
                (self.wake)();
            }
        }
    }

    fn steered(&self, row: u64) {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let mut inbox = mailbox.lock();
            if inbox.reception != Reception::Closed && inbox.reception != Reception::Stopped {
                inbox.finish(Terminal::Steered(row));
                drop(inbox);
                (self.wake)();
            }
        }
    }

    fn push_notice(&self, notice: ReplyNotice) {
        if let Some(mailbox) = self.mailbox.upgrade() {
            let needs_poll = mailbox.lock().push_notice(notice);
            if needs_poll {
                (self.wake)();
            }
        }
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        // Normally the adapter already sent a terminal event and this is a no-op.
        self.push(stream_ended());
    }
}

fn stream_ended() -> ProviderEvent {
    ProviderEvent::Error(ProviderError {
        kind: ErrorKind::Disconnected,
        message: "Provider callback ended without a terminal event".into(),
    })
}

#[derive(Default, PartialEq, Eq)]
enum Reception {
    #[default]
    Text,
    ToolRequested,
    Stopped,
    Closed,
}

#[derive(Default)]
struct Inbox {
    reception: Reception,
    reasoning_active: bool,
    batch: Batch,
    /// Primary sources may arrive before review starts. Keep them until the
    /// terminal event moves them into the batch.
    sources: Vec<SourceRef>,
}

impl Inbox {
    fn cancel(&mut self) {
        self.batch.text = String::new();
        self.batch.reasoning = None;
        self.reasoning_active = false;
        self.batch.notices.clear();
        self.sources.clear();
        if self.reception != Reception::Closed {
            self.reception = Reception::Stopped;
        }
    }

    /// Fallback notices are UI data, not assistant text. Keep them separate from
    /// the token stream so a retry cannot duplicate them into the answer.
    fn push_notice(&mut self, notice: ReplyNotice) -> bool {
        if self.reception == Reception::Closed || self.reception == Reception::Stopped {
            return false;
        }
        self.batch.notices.push(notice);
        true
    }

    fn feed_reasoning(&mut self, active: bool, text: &str) -> bool {
        let needs_poll = self.batch.reasoning.is_none();
        let update = self
            .batch
            .reasoning
            .get_or_insert_with(reasoning::Update::default);
        update.active = active;
        update.output.append(text);
        self.reasoning_active = active;
        needs_poll
    }

    /// Coalesce unread text and only ask for another frame when it first becomes available
    /// or the transport ends. Never hold the mailbox lock while invoking the repaint callback.
    fn push(&mut self, event: ProviderEvent) -> bool {
        if self.reception == Reception::Closed {
            return false;
        }
        let result = match event {
            ProviderEvent::Token(text) if self.reception == Reception::Text && !text.is_empty() => {
                let was_empty = self.batch.text.is_empty();
                self.batch.text.push_str(&text);
                if self.reasoning_active {
                    self.feed_reasoning(false, "");
                }
                return was_empty;
            }
            ProviderEvent::ThinkingStarted if self.reception == Reception::Text => {
                return !self.reasoning_active && self.feed_reasoning(true, "");
            }
            ProviderEvent::Thinking(text)
                if self.reception == Reception::Text && !text.is_empty() =>
            {
                return self.feed_reasoning(true, &text);
            }
            ProviderEvent::ThinkingEnded if self.reception == Reception::Text => {
                return self.reasoning_active && self.feed_reasoning(false, "");
            }
            ProviderEvent::Usage(usage)
                if self.reception == Reception::Text
                    && usage.reasoning_tokens.is_some_and(|tokens| tokens > 0) =>
            {
                // Usage proves reasoning occurred, but cannot tell us whether it is still active.
                return self.feed_reasoning(self.reasoning_active, "");
            }
            ProviderEvent::ToolCall(_) if self.reception == Reception::Text => {
                // This dispatcher doesn't execute tools or retain their arguments. Drain to
                // the actual terminal event, but do not treat the response as complete text.
                self.reception = Reception::ToolRequested;
                self.batch.text.clear();
                self.batch.reasoning = None;
                return false;
            }
            ProviderEvent::Done { finish_reason } => {
                if self.reception == Reception::ToolRequested
                    || matches!(
                        finish_reason.as_deref(),
                        Some("tool_calls" | "tool_call" | "function_call" | "tool_use")
                    )
                {
                    self.batch.text.clear();
                    Terminal::Error(ProviderError {
                        kind: ErrorKind::Rejected,
                        message: "The model requested a tool call; tool execution is disabled"
                            .into(),
                    })
                } else {
                    Terminal::Done
                }
            }
            ProviderEvent::Error(error) => Terminal::Error(error),
            ProviderEvent::Sources(sources) => {
                self.sources = sources;
                return false;
            }
            ProviderEvent::ThinkingStarted
            | ProviderEvent::Thinking(_)
            | ProviderEvent::ThinkingEnded
            | ProviderEvent::Usage(_)
            | ProviderEvent::Token(_)
            | ProviderEvent::ToolCall(_) => return false,
        };
        self.finish(result);
        true
    }

    fn finish(&mut self, terminal: Terminal) {
        self.reception = Reception::Closed;
        self.batch.sources = mem::take(&mut self.sources);
        self.batch.terminal = Some(terminal);
    }
}

#[cfg(test)]
mod tests;
