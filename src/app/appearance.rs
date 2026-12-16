use super::{App, Message};
use crate::storage::theme;
use std::path::PathBuf;
use uikit::ThemeType;
use uikit::{Task, Theme};

pub(super) struct Appearance {
    projects: Option<PathBuf>,
    selected: ThemeType,
    pub(super) palette: Theme,
    writing: bool,
    exiting: bool,
}

impl Appearance {
    pub(super) fn load(projects: Option<PathBuf>) -> Self {
        let selected = match projects.as_deref().map(theme::load) {
            Some(Ok(theme)) => theme,
            _ => {
                eprintln!(r#"{{"event":"theme_load_failed"}}"#);
                ThemeType::default()
            }
        };
        Self {
            projects,
            selected,
            palette: selected.to_iced_theme(),
            writing: false,
            exiting: false,
        }
    }

    pub(super) fn next(&mut self) -> Task<Message> {
        if self.exiting {
            return Task::none();
        }
        self.selected = self.selected.next();
        self.palette = self.selected.to_iced_theme();
        if self.writing {
            return Task::none();
        }
        self.save()
    }

    fn save(&mut self) -> Task<Message> {
        self.writing = true;
        let theme = self.selected;
        let projects = self.projects.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    projects.is_some_and(|root| theme::save(&root, theme).is_ok())
                })
                .await
                .unwrap_or(false)
            },
            move |ok| Message::ThemeSaved(theme, ok),
        )
    }

    pub(super) fn exit(&mut self) -> Task<Message> {
        self.exiting = true;
        if self.writing {
            Task::none()
        } else {
            uikit::exit()
        }
    }
}

impl App {
    pub(super) fn theme_saved(&mut self, saved: ThemeType, ok: bool) -> Task<Message> {
        let state = &mut self.appearance;
        if !ok {
            eprintln!(r#"{{"event":"theme_save_failed"}}"#);
            if let Some(model) = &mut self.model {
                model.notify(Err("Не удалось сохранить общую тему".into()));
            }
        }
        // While one write was running the user may have cycled through several themes.
        if state.selected != saved {
            return state.save();
        }
        state.writing = false;
        if state.exiting {
            uikit::exit()
        } else {
            Task::none()
        }
    }
}
