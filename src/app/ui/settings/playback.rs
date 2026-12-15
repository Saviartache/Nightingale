use super::*;
use crate::app::preferences::State;
use crate::platform::MediaKey;
use iced::widget::column;
use uikit::widgets::Slider;

fn toggle(label: &'static str, enabled: bool, action: fn(bool) -> Action) -> Toggle<'static, Msg> {
    Toggle::new(enabled)
        .label(label)
        .on_toggle(move |on| Msg::Preference(action(on)))
}

fn autostart(state: &State) -> View<'_> {
    let label = "Автозапуск при входе в систему";
    match state {
        State::Checking => muted("Проверяем автозапуск…").into(),
        State::Ready(enabled) => toggle(label, *enabled, Action::Autostart).into(),
        State::Updating(enabled) => Toggle::new(*enabled).label(label).into(),
        State::Unavailable(error) => row![
            muted(error)
                .width(Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
            Button::icon(glyph::REFRESH)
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
    column![
        section(glyph::BOLT, "Запуск и интерфейс"),
        autostart(&model.preferences),
        toggle(
            "Начинать с мини-плеера",
            config.start_mini,
            Action::StartMini
        ),
        toggle(
            "Восстанавливать очередь",
            config.restore_queue,
            Action::RestoreQueue
        ),
        toggle(
            "Загружать обложки",
            config.show_artwork,
            Action::ShowArtwork
        ),
    ]
    .spacing(gap::MD)
    .into()
}

pub(super) fn queue(model: &Model) -> View<'static> {
    let config = &model.config;
    let mut preload = Toggle::new(config.preload_next && config.auto_advance)
        .label("Загружать следующий трек заранее");
    if config.auto_advance {
        preload = preload.on_toggle(|on| Msg::Preference(Action::PreloadNext(on)));
    }
    column![
        section(icons::PLAYLIST_PLAY, "Воспроизведение"),
        toggle(
            "Автопереход к следующему треку",
            config.auto_advance,
            Action::AutoAdvance
        ),
        preload,
        Toggle::new(model.player.queue.shuffle)
            .label("Перемешивать очередь")
            .on_toggle(|on| Msg::Player(Player::Key(MediaKey::Shuffle(on)))),
        toggle(
            "Запоминать историю",
            config.record_history,
            Action::RecordHistory
        ),
    ]
    .spacing(gap::MD)
    .into()
}

pub(super) fn network(model: &Model) -> View<'static> {
    let config = &model.config;
    let limit = config.download_limit as u8;
    let mut limits = column![
        row![
            text("Одновременных загрузок").size(size::LEAD).width(Fill),
            Badge::accent(limit.to_string()),
        ]
        .align_y(Center),
        Slider::new(1..=8u8, limit, |n| Msg::Limit(n.into())),
    ]
    .width(Fill)
    .spacing(gap::XS);
    if !model.filters.is_empty() {
        limits = limits.push(
            row![
                Toggle::new(config.block_ads)
                    .label("Блокировать рекламу и трекеры")
                    .on_toggle(Msg::Block),
                tool(glyph::REFRESH, Msg::RefreshRules),
            ]
            .spacing(gap::SM)
            .align_y(Center),
        );
    }
    let downloads = column![
        Toggle::new(!config.ask_quality)
            .label("Скачивать трек в один клик")
            .on_toggle(|on| Msg::Preference(Action::AskQuality(!on))),
        muted("Включая опцию, я подтверждаю право на скачивание. Плеер выберет лучшее качество. Для нескольких треков нужно подтверждение."),
    ]
    .width(Fill)
    .spacing(gap::SM);
    #[cfg(feature = "youtube")]
    let downloads = downloads.push(toggle(
        "Автозагрузка FFmpeg для видео",
        config.auto_ffmpeg,
        Action::AutoFfmpeg,
    ));
    column![
        section(glyph::CLOUD_DOWNLOAD, "Сеть и загрузки"),
        row![limits, downloads].spacing(gap::XL),
    ]
    .spacing(gap::SM)
    .into()
}
