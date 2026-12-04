//! Keyboard shortcut map shared by the native and Web builds.
//!
//! Bindings are resolved once per frame from [`egui::InputState`] before any text
//! widget sees the key events, so a shortcut cannot also type into the composer.
//! The map is data (an action bound to one key plus modifiers); adding a shortcut
//! never needs a new `if` in the draw code.

use eframe::egui::{self, Key, Modifiers};
use serde::{Deserialize, Serialize};

use crate::i18n::Key as Text;

/// Everything the harness can do from the keyboard. Scoped to app-level actions:
/// text editing and clipboard shortcuts stay with egui's focused widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    ToggleSidebar,
    OpenMore,
    NewSession,
    NewWorkspace,
    ClosePane,
    SplitRight,
    SplitDown,
    OpenTerminal,
    OpenFiles,
    OpenDiff,
    OpenUsage,
    FocusComposer,
    Help,
}

impl Action {
    pub(crate) const ALL: [Self; 13] = [
        Self::ToggleSidebar,
        Self::OpenMore,
        Self::NewSession,
        Self::NewWorkspace,
        Self::ClosePane,
        Self::SplitRight,
        Self::SplitDown,
        Self::OpenTerminal,
        Self::OpenFiles,
        Self::OpenDiff,
        Self::OpenUsage,
        Self::FocusComposer,
        Self::Help,
    ];

    /// Dictionary key for the action's human-readable name.
    pub(crate) fn label(self) -> Text {
        match self {
            Self::ToggleSidebar => Text::ShortcutToggleSidebar,
            Self::OpenMore => Text::ShortcutOpenMore,
            Self::NewSession => Text::ShortcutNewSession,
            Self::NewWorkspace => Text::ShortcutNewWorkspace,
            Self::ClosePane => Text::ShortcutClosePane,
            Self::SplitRight => Text::ShortcutSplitRight,
            Self::SplitDown => Text::ShortcutSplitDown,
            Self::OpenTerminal => Text::ShortcutOpenTerminal,
            Self::OpenFiles => Text::ShortcutOpenFiles,
            Self::OpenDiff => Text::ShortcutOpenDiff,
            Self::OpenUsage => Text::ShortcutOpenUsage,
            Self::FocusComposer => Text::ShortcutFocusComposer,
            Self::Help => Text::ShortcutHelpAction,
        }
    }
}

/// One persisted binding. The key is stored by [`egui::Key::name`] so the record
/// survives egui enum reordering and stays readable in the session JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct KeyBindingRecord {
    pub action: Action,
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Binding {
    const fn new(key: Key, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self {
            key,
            ctrl,
            shift,
            alt,
        }
    }

    fn matches(self, modifiers: &Modifiers) -> bool {
        // `command` is the platform's primary modifier (Cmd on macOS); Ziel binds
        // Ctrl everywhere, but accepting either keeps the same record portable.
        (modifiers.ctrl || modifiers.command) == self.ctrl
            && modifiers.shift == self.shift
            && modifiers.alt == self.alt
    }

    pub(crate) fn label(self) -> String {
        let mut label = String::new();
        if self.ctrl {
            label.push_str("Ctrl+");
        }
        if self.shift {
            label.push_str("Shift+");
        }
        if self.alt {
            label.push_str("Alt+");
        }
        label.push_str(self.key.name());
        label
    }

    fn record(self, action: Action) -> KeyBindingRecord {
        KeyBindingRecord {
            action,
            key: self.key.name().to_owned(),
            ctrl: self.ctrl,
            shift: self.shift,
            alt: self.alt,
        }
    }
}

/// The editable shortcut table. `capture` is the action waiting for its next key.
pub(crate) struct Keymap {
    bindings: Vec<(Action, Binding)>,
    capture: Option<Action>,
    changed: bool,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            bindings: defaults(),
            capture: None,
            changed: false,
        }
    }
}

impl Keymap {
    /// Defaults overlaid with saved records. Unknown key names and unknown actions
    /// are ignored, so a stale session file cannot disable the whole map.
    pub(crate) fn from_records(records: &[KeyBindingRecord]) -> Self {
        let mut keymap = Self::default();
        for record in records {
            let Some(key) = Key::from_name(&record.key) else {
                continue;
            };
            if let Some((_, binding)) = keymap
                .bindings
                .iter_mut()
                .find(|(action, _)| *action == record.action)
            {
                *binding = Binding::new(key, record.ctrl, record.shift, record.alt);
            }
        }
        keymap
    }

    pub(crate) fn records(&self) -> Vec<KeyBindingRecord> {
        self.bindings
            .iter()
            .map(|&(action, binding)| binding.record(action))
            .collect()
    }

    pub(crate) fn binding(&self, action: Action) -> Binding {
        self.bindings
            .iter()
            .find(|(candidate, _)| *candidate == action)
            .map_or(
                Binding::new(Key::F1, false, false, false),
                |(_, binding)| *binding,
            )
    }

    pub(crate) fn is_capturing(&self) -> bool {
        self.capture.is_some()
    }

    pub(crate) fn begin_capture(&mut self, action: Action) {
        self.capture = Some(action);
    }

    pub(crate) fn reset(&mut self) {
        self.bindings = defaults();
        self.capture = None;
        self.changed = true;
    }

    /// Takes the "a binding changed" flag for persistence.
    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Pairs of actions that would fire together. The UI warns but still allows
    /// the assignment; the first action in [`Action::ALL`] order wins on dispatch.
    pub(crate) fn conflicts(&self) -> Vec<(Action, Action)> {
        let mut conflicts = Vec::new();
        for (index, (action, binding)) in self.bindings.iter().enumerate() {
            for (other, other_binding) in self.bindings.iter().skip(index + 1) {
                if binding == other_binding {
                    conflicts.push((*action, *other));
                }
            }
        }
        conflicts
    }

    /// Assigns the next key press to a captured action. Returns the action that
    /// already owned the combination, if any. Escape cancels without changing.
    fn capture_next(&mut self, ctx: &egui::Context) -> Option<Action> {
        let action = self.capture.take()?;
        let mut captured = None;
        let mut cancelled = false;
        ctx.input_mut(|input| {
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    if *key == Key::Escape {
                        cancelled = true;
                    } else {
                        captured = Some((*key, *modifiers));
                    }
                    break;
                }
            }
            if captured.is_some() || cancelled {
                input
                    .events
                    .retain(|event| !matches!(event, egui::Event::Key { pressed: true, .. }));
            }
        });
        let (key, modifiers) = captured?;
        let binding = Binding::new(
            key,
            modifiers.ctrl || modifiers.command,
            modifiers.shift,
            modifiers.alt,
        );
        let mut previous = None;
        for (candidate, current) in &mut self.bindings {
            if *current == binding && *candidate != action {
                previous = Some(*candidate);
            }
        }
        if let Some((_, slot)) = self.bindings.iter_mut().find(|(item, _)| *item == action) {
            *slot = binding;
            self.changed = true;
        }
        previous
    }

    /// Resolves shortcuts for this frame and removes their key events so focused
    /// text widgets do not also see them. Returns at most one action per binding,
    /// in [`Action::ALL`] order.
    pub(crate) fn resolve(&mut self, ctx: &egui::Context) -> Vec<Action> {
        if self.is_capturing() {
            let _ = self.capture_next(ctx);
            return Vec::new();
        }
        let mut actions = Vec::new();
        ctx.input_mut(|input| {
            let mut matched_keys = Vec::new();
            for event in &input.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                if let Some((action, _)) = self
                    .bindings
                    .iter()
                    .find(|(_, binding)| binding.key == *key && binding.matches(modifiers))
                    && !actions.contains(action)
                {
                    actions.push(*action);
                    matched_keys.push(*key);
                }
            }
            if !matched_keys.is_empty() {
                input.events.retain(|event| {
                    !matches!(
                        event,
                        egui::Event::Key {
                            key,
                            pressed: true,
                            ..
                        } if matched_keys.contains(key)
                    )
                });
            }
        });
        actions.sort_by_key(|action| Action::ALL.iter().position(|item| item == action));
        actions
    }
}

fn defaults() -> Vec<(Action, Binding)> {
    vec![
        (
            Action::ToggleSidebar,
            Binding::new(Key::B, true, false, false),
        ),
        (
            Action::OpenMore,
            Binding::new(Key::Comma, true, false, false),
        ),
        (Action::NewSession, Binding::new(Key::N, true, false, false)),
        (
            Action::NewWorkspace,
            Binding::new(Key::N, true, true, false),
        ),
        (Action::ClosePane, Binding::new(Key::W, true, false, false)),
        (
            Action::SplitRight,
            Binding::new(Key::ArrowRight, true, true, false),
        ),
        (
            Action::SplitDown,
            Binding::new(Key::ArrowDown, true, true, false),
        ),
        (
            Action::OpenTerminal,
            Binding::new(Key::T, true, true, false),
        ),
        (Action::OpenFiles, Binding::new(Key::E, true, true, false)),
        (Action::OpenDiff, Binding::new(Key::D, true, true, false)),
        (Action::OpenUsage, Binding::new(Key::U, true, true, false)),
        (
            Action::FocusComposer,
            Binding::new(Key::M, true, true, false),
        ),
        (Action::Help, Binding::new(Key::F1, false, false, false)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(keymap: &mut Keymap, events: Vec<egui::Event>) -> Vec<Action> {
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640., 480.),
                )),
                events,
                ..Default::default()
            },
            |ui| actions = keymap.resolve(ui.ctx()),
        );
        output.textures_delta.clear();
        actions
    }

    fn key(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn shortcuts_match_the_exact_modifier_set() {
        let mut keymap = Keymap::default();
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            resolve(&mut keymap, vec![key(Key::N, ctrl)]),
            [Action::NewSession]
        );
        assert_eq!(
            resolve(&mut keymap, vec![key(Key::N, ctrl_shift)]),
            [Action::NewWorkspace]
        );
        // A plain key is not a shortcut even when it shares the bound key.
        assert!(resolve(&mut keymap, vec![key(Key::N, Modifiers::NONE)]).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn resolving_removes_the_shortcut_event_before_a_text_edit_sees_it() {
        let ctx = egui::Context::default();
        let mut keymap = Keymap::default();
        let event = key(
            Key::B,
            Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        );
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640., 480.),
                )),
                events: vec![event],
                ..Default::default()
            },
            |ui| {
                actions = keymap.resolve(ui.ctx());
                assert!(ui.input(|input| input.events.is_empty()));
            },
        );
        output.textures_delta.clear();
        assert_eq!(actions, [Action::ToggleSidebar]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn captured_binding_replaces_the_key_and_round_trips_through_records() {
        let mut keymap = Keymap::default();
        keymap.begin_capture(Action::OpenFiles);
        let bound = resolve(
            &mut keymap,
            vec![key(
                Key::F2,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Modifiers::NONE
                },
            )],
        );
        assert!(
            bound.is_empty(),
            "capture must not also fire the new binding"
        );
        assert_eq!(
            keymap.binding(Action::OpenFiles),
            Binding::new(Key::F2, true, true, false)
        );
        let mut restored = Keymap::from_records(&keymap.records());
        assert_eq!(
            restored.binding(Action::OpenFiles),
            keymap.binding(Action::OpenFiles)
        );
        assert_eq!(
            resolve(
                &mut restored,
                vec![key(
                    Key::F2,
                    Modifiers {
                        ctrl: true,
                        shift: true,
                        ..Modifiers::NONE
                    },
                )]
            )
            .len(),
            1
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn defaults_have_no_conflicts_and_capture_reports_a_taken_binding() {
        let mut keymap = Keymap::default();
        assert!(keymap.conflicts().is_empty());
        keymap.begin_capture(Action::OpenFiles);
        resolve(
            &mut keymap,
            vec![key(
                Key::N,
                Modifiers {
                    ctrl: true,
                    ..Modifiers::NONE
                },
            )],
        );
        assert_eq!(
            keymap.conflicts(),
            [(Action::NewSession, Action::OpenFiles)]
        );
        keymap.reset();
        assert!(keymap.conflicts().is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn escape_cancels_capture_without_changing_the_binding() {
        let mut keymap = Keymap::default();
        let before = keymap.binding(Action::OpenFiles);
        keymap.begin_capture(Action::OpenFiles);
        resolve(&mut keymap, vec![key(Key::Escape, Modifiers::NONE)]);
        assert_eq!(keymap.binding(Action::OpenFiles), before);
        assert!(!keymap.is_capturing());
    }
}
