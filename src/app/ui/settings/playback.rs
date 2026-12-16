use super::*;
use crate::app::preferences::State;
use crate::platform::MediaKey;
use uikit::widget::column;
use uikit::widgets::Slider;

fn toggle(label: &'static str, enabled: bool, action: fn(bool) -> Action) -> Toggle<'static, Msg> {
    Toggle::new(enabled)
        .label(label)
        .on_toggle(move |on| Msg::Preference(action(on)))
}

fn autostart(state: &State, lang: Language) -> View<'_> {
    let label = lang.autostart();
    match state {
        State::Checking => muted(lang.checking_autostart()).into(),
        State::Ready(enabled) => toggle(label, *enabled, Action::Autostart).into(),
        State::Updating(enabled) => Toggle::new(*enabled).label(label).into(),
        State::Unavailable(error) => row![
            muted(lang.message(error))
                .width(Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
            icons::button(glyph::REFRESH)
                .variant(ButtonVariant::Neutral)
                .on_press(Msg::Preference(Action::Retry)),
        ]
        .spacing(gap::SM)
        .align_y(Center)
        .into(),
    }
}

pub(super) fn startup(model: &Model) -> View<'_> {
    let config = &model.config;
    let lang = config.language;
    column![
        section(lang.startup()),
        autostart(&model.preferences, lang),
        toggle(lang.start_mini(), config.start_mini, Action::StartMini),
        toggle(
            lang.restore_queue(),
            config.restore_queue,
            Action::RestoreQueue
        ),
        toggle(
            lang.show_artwork(),
            config.show_artwork,
            Action::ShowArtwork
        ),
    ]
    .spacing(gap::MD)
    .into()
}

pub(super) fn queue(model: &Model) -> View<'static> {
    let config = &model.config;
    let lang = config.language;
    let mut preload =
        Toggle::new(config.preload_next && config.auto_advance).label(lang.preload_next());
    if config.auto_advance {
        preload = preload.on_toggle(|on| Msg::Preference(Action::PreloadNext(on)));
    }
    column![
        section(lang.playback()),
        toggle(
            lang.auto_advance(),
            config.auto_advance,
            Action::AutoAdvance
        ),
        preload,
        Toggle::new(model.player.queue.shuffle)
            .label(lang.shuffle())
            .on_toggle(|on| Msg::Player(Player::Key(MediaKey::Shuffle(on)))),
        toggle(
            lang.record_history(),
            config.record_history,
            Action::RecordHistory
        ),
    ]
    .spacing(gap::MD)
    .into()
}

pub(super) fn network(model: &Model) -> View<'static> {
    let config = &model.config;
    let lang = config.language;
    let limit = config.download_limit as u8;
    let limits = column![
        row![
            text(lang.download_limit()).size(size::LEAD).width(Fill),
            Badge::accent(limit.to_string()),
        ]
        .align_y(Center),
        Slider::new(1..=8u8, limit, |n| Msg::Limit(n.into())),
    ]
    .width(Fill)
    .spacing(gap::XS);
    let filters = (!model.filters.is_empty()).then(|| {
        let blocking = Toggle::new(config.block_ads)
            .label(lang.block_ads())
            .on_toggle(Msg::Block);
        row![
            container(blocking).width(Fill),
            tool(glyph::REFRESH, Msg::RefreshRules),
        ]
        .spacing(gap::SM)
        .align_y(Center)
    });
    let downloads = column![
        Toggle::new(!config.ask_quality)
            .label(lang.one_click())
            .on_toggle(|on| Msg::Preference(Action::AskQuality(!on))),
        filters,
    ]
    .width(Fill)
    .spacing(gap::SM);
    column![
        section(lang.network()),
        row![limits, downloads].spacing(gap::XL),
    ]
    .spacing(gap::SM)
    .into()
}
