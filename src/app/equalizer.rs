use super::{Message, Model, Task, dispatch};
use crate::core::engine::{Control, PlaybackEngine};
use crate::core::equalizer::{Equalizer, FREQUENCIES, Preset};
use uikit::keyboard::{Event, Key, Modifiers, key::Named};

#[cfg(test)]
#[path = "../../tests/app/equalizer.rs"]
mod tests;

pub(super) const PREAMP: usize = FREQUENCIES.len();

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Toggle,
    Bypass,
    Select(Preset),
    Cycle(bool),
    Focus(isize),
    Adjust(i8),
    Gain(usize, i8),
    Auto(bool),
}

pub(super) fn shortcut(event: Event) -> Option<Message> {
    if let Event::KeyPressed {
        key,
        modifiers,
        repeat,
        ..
    } = &event
        && (modifiers.is_empty()
            || (*modifiers == Modifiers::SHIFT
                && matches!(key.as_ref(), Key::Character("+" | "="))))
    {
        let action = match key.as_ref() {
            Key::Named(Named::ArrowLeft) => Action::Focus(-1),
            Key::Named(Named::ArrowRight) => Action::Focus(1),
            Key::Character("-") => Action::Adjust(-1),
            Key::Character("+" | "=") => Action::Adjust(1),
            Key::Named(Named::PageUp) => Action::Cycle(false),
            Key::Named(Named::PageDown) => Action::Cycle(true),
            Key::Named(Named::Home) => Action::Select(Preset::Flat),
            Key::Named(Named::Enter) if !repeat => Action::Bypass,
            _ => return dispatch::shortcut(event),
        };
        return Some(Message::Equalizer(action));
    }
    dispatch::shortcut(event)
}

impl Model {
    pub(super) fn equalizer(&mut self, action: Action) -> Task<Message> {
        if matches!(action, Action::Toggle) {
            if self.equalizer_focus.take().is_some() || self.dialog.is_some() {
                return Task::none();
            }
            self.equalizer_focus = Some(0);
            // Release text inputs underneath the panel before handling EQ shortcuts.
            return uikit::widgets::operation::focus(uikit::widgets::Id::unique());
        }
        let Some(focus) = &mut self.equalizer_focus else {
            return Task::none();
        };
        let mut eq = self.config.equalizer;
        apply(&mut eq, focus, action, self.native.sample_rate());
        let curve = eq.output();
        if self.config.equalizer.output() != curve
            && let Err(error) = self.native.control(Control::Equalizer(curve))
        {
            return self.error(error);
        }
        self.config.equalizer = eq;
        Task::none()
    }
}

fn apply(eq: &mut Equalizer, focus: &mut usize, action: Action, rate: Option<u32>) {
    let gain = match action {
        Action::Gain(index, gain) if index <= PREAMP => {
            *focus = index;
            gain
        }
        Action::Adjust(delta) => {
            let curve = eq.curve();
            let value = curve
                .gains
                .get(*focus)
                .copied()
                .unwrap_or_else(|| curve.level(rate));
            value.saturating_add(delta)
        }
        Action::Focus(step) => {
            *focus = focus.saturating_add_signed(step).min(PREAMP);
            return;
        }
        Action::Bypass => {
            eq.enabled = !eq.enabled;
            return;
        }
        Action::Select(preset) => return eq.select(preset),
        Action::Cycle(forward) => {
            let presets = Preset::ALL;
            let index = presets.iter().position(|p| *p == eq.preset).unwrap_or(0);
            let step = if forward { 1 } else { presets.len() - 1 };
            return eq.select(presets[(index + step) % presets.len()]);
        }
        Action::Auto(auto) => return eq.set_preamp((!auto).then(|| eq.curve().level(rate))),
        _ => return,
    };
    if *focus == PREAMP {
        eq.set_preamp(Some(gain));
    } else {
        eq.set_band(*focus, gain);
    }
}
