//! Frame-driven provider jobs shared by the native and browser UI. Transport callbacks
//! write only to their own mailboxes; scheduling and UI updates stay on the UI thread.

use std::{
    collections::VecDeque,
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    vec,
};

use super::{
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
pub(super) enum JobState {
    Queued,
    Running,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct JobEvent {
    pub thread: u64,
    pub update: JobUpdate,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum JobUpdate {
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
pub(super) struct Jobs {
    queued: VecDeque<Queued>,
    running: Vec<Running>,
}

/// One remote send's immutable inputs. Grouped so the scheduler call stays
/// readable and impossible to call with mismatched attachment data.
pub(super) struct SendPlan {
    pub messages: Vec<(Role, String)>,
    pub search: Option<SearchRequest>,
    pub attachments: RunAttachments,
    /// Present for real-model sends; the demo provider never calls tools.
    pub pane_control: Option<crate::pane_control::Control>,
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
    pub(super) fn submit(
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

    pub(super) fn state(&self, thread: u64) -> Option<JobState> {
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

    pub(super) fn is_active(&self, thread: u64) -> bool {
        self.state(thread).is_some()
    }

    /// Replace the authorized row on this run (even if still awaiting a slot).
    pub(super) fn steer(&mut self, thread: u64, row: Option<u64>) {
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
    pub(super) fn cancel(&mut self, thread: u64) -> bool {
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
    pub(super) fn poll(&mut self) -> Vec<JobEvent> {
        self.poll_with(|endpoint, model, model_label, plan, relay, task| {
            let SendPlan {
                messages,
                search,
                attachments,
                pane_control,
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
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::provider::{DEMO_PROVIDER_ID, ToolCallDelta, Usage};

    fn submit_demo(jobs: &mut Jobs, thread: u64) -> Result<(), String> {
        jobs.submit(
            thread,
            None,
            ModelKey::new(DEMO_PROVIDER_ID, "test"),
            "Demo".into(),
            SendPlan {
                messages: vec![
                    (Role::User, "old prompt".into()),
                    (Role::User, format!("prompt {thread}")),
                    (Role::Assistant, "old reply".into()),
                ],
                search: None,
                attachments: RunAttachments::default(),
                pane_control: None,
                desktop: None,
                workspace: None,
                runtime: RuntimeOptions::default(),
            },
            || {},
        )
    }

    fn started(threads: impl IntoIterator<Item = u64>) -> Vec<JobEvent> {
        threads
            .into_iter()
            .map(|thread| JobEvent {
                thread,
                update: JobUpdate::Started,
            })
            .collect()
    }

    fn submit_remote(jobs: &mut Jobs, thread: u64, wake: impl Fn() + Send + Sync + 'static) {
        // Construction does not connect. Simulated::poll takes the place of Endpoint::chat.
        let endpoint = Endpoint::new("https://example.invalid/v1", "").unwrap();
        jobs.submit(
            thread,
            Some(endpoint),
            ModelKey::new("compatible", thread.to_string()),
            "Compatible".into(),
            SendPlan {
                messages: vec![(Role::User, format!("prompt {thread}"))],
                search: None,
                attachments: RunAttachments::default(),
                pane_control: None,
                desktop: None,
                workspace: None,
                runtime: RuntimeOptions::default(),
            },
            wake,
        )
        .unwrap();
    }

    #[derive(Default)]
    struct Simulated {
        calls: Vec<Relay>,
    }

    impl Simulated {
        fn poll(&mut self, jobs: &mut Jobs) -> Vec<JobEvent> {
            jobs.poll_with(|_, model, _label, plan, relay, _cancel| {
                assert_eq!(
                    plan.messages,
                    [(Role::User, format!("prompt {}", model.model))]
                );
                self.calls.push(relay);
            })
        }
    }

    fn done() -> ProviderEvent {
        ProviderEvent::Done {
            finish_reason: None,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn queued_remote_forwards_its_runtime_snapshot() {
        use crate::{
            agent_runtime::{ReviewPresentation, ReviewRequest, RunPrompts},
            provider::ModelDescriptor,
        };

        let mut jobs = Jobs::default();
        let model = ModelDescriptor {
            key: ModelKey::new("https://review.invalid/v1", "reviewer"),
            vendor: "Test".into(),
            label: "Reviewer".into(),
            capabilities: Default::default(),
        };
        let reviewer = Endpoint::new(&model.key.provider, "").unwrap();
        let review = ReviewRequest::authorized(
            &model.key,
            &reviewer,
            &model,
            ReviewPresentation {
                guidance: "review guide".into(),
                heading: "Reviewer".into(),
                question: "question".into(),
            },
        )
        .unwrap();
        let endpoint = Endpoint::new("https://primary.invalid/v1", "").unwrap();
        jobs.submit(
            1,
            Some(endpoint),
            ModelKey::new("https://primary.invalid/v1", "primary"),
            "Primary".into(),
            SendPlan {
                messages: vec![(Role::User, "primary context".into())],
                search: None,
                attachments: RunAttachments::default(),
                pane_control: None,
                desktop: None,
                workspace: None,
                runtime: RuntimeOptions {
                    prompts: RunPrompts {
                        tool_retry_hint: "snapshot".into(),
                        ..RunPrompts::default()
                    },
                    review: Some(review),
                },
            },
            || {},
        )
        .unwrap();
        let events = jobs.poll_with(|_, _, _, plan, relay, _| {
            assert_eq!(plan.runtime.prompts.tool_retry_hint, "snapshot");
            assert!(plan.runtime.review.is_some());
            relay.push(done());
        });
        assert_eq!(events, started([1]));
        assert_eq!(jobs.running.len(), 1);
        assert!(matches!(
            jobs.poll().as_slice(),
            [JobEvent {
                update: JobUpdate::Finished(Ok(_)),
                ..
            }]
        ));
        assert!(jobs.running.is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn demos_run_in_parallel_over_frames_and_queue_in_order() {
        let mut jobs = Jobs::default();
        for thread in [1, 2, 3, 4, 5] {
            submit_demo(&mut jobs, thread).unwrap();
        }
        assert!(submit_demo(&mut jobs, 4).is_err());
        assert_eq!(jobs.poll(), started([1, 2, 3]));
        assert_eq!(jobs.state(2), Some(JobState::Running));
        assert_eq!(jobs.state(4), Some(JobState::Queued));
        assert!(submit_demo(&mut jobs, 2).is_err());

        let tokens = jobs.poll();
        assert_eq!(tokens.len(), 3);
        for (event, thread) in tokens.iter().zip(1..=3) {
            assert_eq!(event.thread, thread);
            assert!(matches!(&event.update, JobUpdate::Token(text)
                if text.contains("演示") && text.ends_with(&format!("prompt {thread}"))));
        }
        let expected: Vec<_> = tokens
            .into_iter()
            .map(|JobEvent { thread, update }| {
                let JobUpdate::Token(text) = update else {
                    panic!("expected a demo token");
                };
                JobEvent {
                    thread,
                    update: JobUpdate::Finished(Ok(text)),
                }
            })
            .chain(started([4, 5]))
            .collect();
        assert_eq!(jobs.poll(), expected);
        assert!(!jobs.is_active(2));
        assert_eq!(jobs.state(5), Some(JobState::Running));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cancelling_queued_and_running_demos_drops_their_events() {
        let mut jobs = Jobs::default();
        for thread in [1, 2, 3, 4, 5] {
            submit_demo(&mut jobs, thread).unwrap();
        }
        assert_eq!(jobs.poll(), started([1, 2, 3]));
        assert!(jobs.cancel(4));
        assert!(!jobs.cancel(4));
        assert!(jobs.cancel(2));
        assert_eq!(jobs.state(2), None);
        submit_demo(&mut jobs, 2).unwrap();

        let events = jobs.poll();
        assert_eq!(
            events.iter().map(|event| event.thread).collect::<Vec<_>>(),
            [1, 3, 5]
        );
        assert_eq!(events[2].update, JobUpdate::Started);
        assert_eq!(jobs.state(2), Some(JobState::Queued));
        assert_eq!(jobs.poll().last(), started([2]).first());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn stopped_remote_retains_its_slot_and_cannot_write_to_a_replacement() {
        let mut jobs = Jobs::default();
        let mut remote = Simulated::default();
        let wakes = Arc::new(AtomicUsize::new(0));
        let wake = Arc::clone(&wakes);
        submit_remote(&mut jobs, 1, move || {
            wake.fetch_add(1, Ordering::Relaxed);
        });
        for thread in [2, 3] {
            submit_remote(&mut jobs, thread, || {});
        }
        assert_eq!(remote.poll(&mut jobs), started([1, 2, 3]));
        remote.calls[0].push(ProviderEvent::Token("old buffered token".into()));
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
        assert!(jobs.cancel(1));
        assert!(!jobs.is_active(1));
        submit_remote(&mut jobs, 1, || {});
        submit_demo(&mut jobs, 4).unwrap();
        remote.calls[0].push(ProviderEvent::Token("late token".into()));
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
        assert!(remote.poll(&mut jobs).is_empty());
        assert_eq!(jobs.state(1), Some(JobState::Queued));
        assert_eq!(jobs.state(4), Some(JobState::Queued));

        remote.calls[1].push(done());
        assert_eq!(remote.poll(&mut jobs).last(), started([4]).first());
        assert_eq!(jobs.state(1), Some(JobState::Queued));
        remote.calls[0].push(done());
        assert_eq!(wakes.load(Ordering::Relaxed), 3);
        let mut events = remote.poll(&mut jobs);
        assert_eq!(events.pop(), started([1]).pop());
        assert!(events.iter().all(|event| event.thread == 4));

        remote.calls[0].push(ProviderEvent::Token(
            "stale after replacement started".into(),
        ));
        remote.calls[0].push(done());
        assert_eq!(wakes.load(Ordering::Relaxed), 3);
        remote.calls[3].push(ProviderEvent::Token("new ".into()));
        remote.calls[3].push(ProviderEvent::Token("reply".into()));
        remote.calls[3].push(done());
        assert_eq!(
            remote
                .poll(&mut jobs)
                .into_iter()
                .filter(|event| event.thread == 1)
                .map(|event| event.update)
                .collect::<Vec<_>>(),
            [
                JobUpdate::Token("new reply".into()),
                JobUpdate::Finished(Ok("new reply".into()))
            ],
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn thinking_previews_coalesce_and_never_enter_the_answer() {
        let mut jobs = Jobs::default();
        let mut remote = Simulated::default();
        submit_remote(&mut jobs, 1, || {});
        assert_eq!(remote.poll(&mut jobs), started([1]));
        assert!(remote.poll(&mut jobs).is_empty());
        remote.calls[0].push(ProviderEvent::ThinkingStarted);
        assert_eq!(
            remote.poll(&mut jobs),
            [JobEvent {
                thread: 1,
                update: JobUpdate::Reasoning(reasoning::Update {
                    active: true,
                    output: Default::default()
                })
            }]
        );
        let relay = &remote.calls[0];
        relay.push(ProviderEvent::Thinking("first ".into()));
        relay.push(ProviderEvent::Thinking("second".into()));
        relay.push(ProviderEvent::Token("answer".into()));
        relay.push(done());
        let updates = remote
            .poll(&mut jobs)
            .into_iter()
            .map(|event| event.update)
            .collect::<Vec<_>>();
        let [
            JobUpdate::Reasoning(update),
            JobUpdate::Token(part),
            JobUpdate::Finished(Ok(answer)),
        ] = updates.as_slice()
        else {
            panic!("unexpected job events: {updates:?}");
        };
        let mut expected = reasoning::Reasoning::default();
        expected.append("first second");
        assert_eq!(update.output, expected);
        assert!(!update.active);
        assert_eq!(part, "answer");
        assert_eq!(answer, "answer");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reasoning_usage_is_evidence_only_and_cancel_clears_the_preview() {
        let mut inbox = Inbox::default();
        for (count, expected) in [(None, false), (Some(0), false), (Some(5), true)] {
            assert_eq!(
                inbox.push(ProviderEvent::Usage(Usage {
                    reasoning_tokens: count,
                    input_tokens: None,
                    output_tokens: None,
                    total_tokens: None,
                    cached_input_tokens: None,
                })),
                expected
            );
        }
        assert_eq!(
            inbox.batch.reasoning.as_ref(),
            Some(&reasoning::Update::default())
        );
        inbox.push(ProviderEvent::Thinking("cancelled".into()));
        assert!(inbox.batch.reasoning.as_ref().unwrap().active);
        inbox.cancel();
        assert!(inbox.batch.reasoning.is_none());
        assert!(!inbox.push(ProviderEvent::Thinking("late".into())));
        assert!(inbox.batch.reasoning.is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tool_calls_never_complete_as_text_and_metadata_is_not_emitted() {
        let mut jobs = Jobs::default();
        let mut remote = Simulated::default();
        submit_remote(&mut jobs, 1, || {});
        submit_remote(&mut jobs, 2, || {});
        assert_eq!(remote.poll(&mut jobs), started([1, 2]));
        let relay = &remote.calls[0];
        relay.push(ProviderEvent::Thinking("not visible".into()));
        relay.push(ProviderEvent::Usage(Usage {
            input_tokens: Some(1),
            output_tokens: None,
            total_tokens: None,
            cached_input_tokens: None,
            reasoning_tokens: None,
        }));
        relay.push(ProviderEvent::Token(
            "pending text before tool request".into(),
        ));
        relay.push(ProviderEvent::ToolCall(ToolCallDelta {
            index: 0,
            id: None,
            name: Some("test_tool".into()),
            arguments: Some("opaque arguments".into()),
        }));
        relay.push(ProviderEvent::Token(
            "must not be treated as a reply".into(),
        ));
        assert!(remote.poll(&mut jobs).is_empty());
        assert_eq!(jobs.state(1), Some(JobState::Running));
        remote.calls[0].push(done());
        remote.calls[1].push(ProviderEvent::Done {
            finish_reason: Some("tool_calls".into()),
        });
        let events = remote.poll(&mut jobs);
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|event| matches!(
            &event.update,
            JobUpdate::Finished(Err(error)) if error.kind == ErrorKind::Rejected
                && !error.message.contains("opaque arguments")
        )));
        assert!(!jobs.is_active(1) && !jobs.is_active(2));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn errors_keep_their_kind_and_a_lost_callback_releases_its_slot() {
        let mut jobs = Jobs::default();
        let mut remote = Simulated::default();
        for thread in [1, 2, 3, 4] {
            submit_remote(&mut jobs, thread, || {});
        }
        assert_eq!(remote.poll(&mut jobs), started([1, 2, 3]));
        let error = ProviderError {
            kind: ErrorKind::RateLimited,
            message: "wait before trying again".into(),
        };
        remote.calls[0].push(ProviderEvent::Error(error.clone()));
        drop(remote.calls.pop());
        let events = remote.poll(&mut jobs);
        assert_eq!(
            events[0],
            JobEvent {
                thread: 1,
                update: JobUpdate::Finished(Err(error))
            }
        );
        assert!(matches!(
            events[1],
            JobEvent {
                thread: 3,
                update: JobUpdate::Finished(Err(ProviderError {
                    kind: ErrorKind::Disconnected,
                    ..
                })),
            }
        ));
        assert_eq!(events[2..], started([4]));
    }

    #[test]
    fn a_committed_steer_ends_the_run_without_a_reply() {
        let mut jobs = Jobs::default();
        let mut remote = Simulated::default();
        submit_remote(&mut jobs, 1, || {});
        assert_eq!(remote.poll(&mut jobs), started([1]));
        remote.calls[0].push(ProviderEvent::Token("partial".into()));
        // Only the row authorized on the scheduler reaches the worker.
        jobs.steer(1, Some(9));
        jobs.steer(2, Some(8));
        remote.calls[0].steered(9);
        assert_eq!(
            remote.poll(&mut jobs),
            [
                JobEvent {
                    thread: 1,
                    update: JobUpdate::Token("partial".into()),
                },
                JobEvent {
                    thread: 1,
                    update: JobUpdate::Steered(9),
                },
            ]
        );
        // The slot is released and nothing after the boundary is delivered.
        assert!(!jobs.is_active(1));
        remote.calls[0].push(ProviderEvent::Token("late".into()));
        assert!(remote.poll(&mut jobs).is_empty());
    }

    #[test]
    fn inbox_keeps_text_until_the_steer_boundary() {
        let mut inbox = Inbox::default();
        assert!(inbox.push(ProviderEvent::Token("kept".into())));
        inbox.finish(Terminal::Steered(3));
        assert_eq!(inbox.batch.text, "kept");
        assert!(matches!(inbox.batch.terminal, Some(Terminal::Steered(3))));
        assert!(!inbox.push(ProviderEvent::Token("dropped".into())));
        assert_eq!(inbox.batch.text, "kept");
    }

    #[test]
    fn inbox_keeps_sources_until_the_terminal_event() {
        let source = SourceRef::new("https://example.test/r", "Result");
        let mut inbox = Inbox::default();
        assert!(!inbox.push(ProviderEvent::Sources(vec![source.clone()])));
        assert!(
            inbox.batch.sources.is_empty(),
            "sources are metadata and must not arrive before the terminal batch"
        );
        assert!(inbox.push(done()));
        assert_eq!(inbox.batch.sources, vec![source]);
        assert!(inbox.batch.terminal.is_some());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fallback_notices_reach_the_ui_and_stop_drops_late_ones() {
        use crate::attachment_flow::NoticeKind;

        let notice = ReplyNotice {
            kind: NoticeKind::ImageFallback,
            subject: "shot.png".into(),
            detail: "OpenAI-compatible Vision".into(),
        };
        let mut jobs = Jobs::default();
        let mut remote = Simulated::default();
        submit_remote(&mut jobs, 1, || {});
        assert_eq!(remote.poll(&mut jobs), started([1]));

        remote.calls[0].push_notice(notice.clone());
        assert_eq!(
            remote.poll(&mut jobs),
            [JobEvent {
                thread: 1,
                update: JobUpdate::Notice(notice.clone()),
            }]
        );

        // A stopped job keeps its slot but must not surface notices the adapter
        // emits after cancellation.
        assert!(jobs.cancel(1));
        remote.calls[0].push_notice(notice);
        assert!(remote.poll(&mut jobs).is_empty());
    }

    #[test]
    fn inbox_drops_notices_after_stop_or_close() {
        use crate::attachment_flow::NoticeKind;

        let notice = ReplyNotice {
            kind: NoticeKind::DocumentFallback,
            subject: "scan.pdf".into(),
            detail: String::new(),
        };
        let mut inbox = Inbox::default();
        assert!(inbox.push_notice(notice.clone()));
        assert_eq!(
            inbox.batch.notices.as_slice(),
            std::slice::from_ref(&notice)
        );
        inbox.cancel();
        assert!(inbox.batch.notices.is_empty());
        assert!(!inbox.push_notice(notice.clone()));

        let mut inbox = Inbox::default();
        assert!(inbox.push(done()));
        assert!(!inbox.push_notice(notice));
    }
}
