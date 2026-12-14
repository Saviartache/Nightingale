use super::*;
use crate::core::queue::Repeat;
use crate::platform::MediaKey;
use iced::widget::column;
use uikit::Sizable;
use uikit::widgets::Slider;

fn key(key: MediaKey) -> Msg {
    Msg::Player(Player::Key(key))
}

fn controls(model: &Model) -> View<'_> {
    let player = &model.player;
    let queue = &player.queue;
    let (symbol, label) = if player.starting() {
        (icons::PAUSE, "Отменить запуск")
    } else if player.playing {
        (icons::PAUSE, "Пауза")
    } else {
        (icons::PLAY, "Воспроизвести")
    };
    let play = Button::icon(symbol)
        .variant(ButtonVariant::Primary)
        .on_press_maybe(queue.current().map(|_| key(MediaKey::Toggle)));
    let (repeat, mode) = match queue.repeat {
        Repeat::One => (icons::REPEAT_ONCE, "Повтор трека"),
        Repeat::All => (icons::REPEAT, "Повтор очереди"),
        Repeat::Off => (icons::REPEAT, "Повтор выключен"),
    };
    let shuffle = Button::icon(icons::SHUFFLE)
        .variant(selected(queue.shuffle))
        .on_press(key(MediaKey::Shuffle(!queue.shuffle)));
    let repeat = Button::icon(repeat)
        .variant(selected(queue.repeat != Repeat::Off))
        .on_press(Msg::Player(Player::Repeat));
    row![
        hint(shuffle, "Перемешать"),
        tool(icons::SKIP_PREVIOUS, "Предыдущий", key(MediaKey::Previous)),
        hint(play, label),
        tool(icons::SKIP_NEXT, "Следующий", key(MediaKey::Next)),
        hint(repeat, mode),
    ]
    .spacing(gap::XS)
    .align_y(Center)
    .into()
}

fn now(model: &Model) -> View<'_> {
    let current = model.player.queue.current();
    let title = current.map_or("Нет трека", |t| t.title.as_str());
    let subtitle = current.map_or("Добавьте музыку в очередь", |t| {
        artist(model, t)
    });
    let labels = column![
        text(title).size(size::TITLE).wrapping(text::Wrapping::None),
        muted(subtitle).wrapping(text::Wrapping::None),
    ]
    .spacing(gap::XS);
    row![
        cover(model, current, 44.0),
        container(labels).clip(true).width(Fill)
    ]
    .spacing(gap::MD)
    .align_y(Center)
    .width(Fill)
    .into()
}

fn timeline(model: &Model) -> View<'_> {
    let player = &model.player;
    let total = player.duration;
    let position = player.position.min(total);
    let progress: View<'_> = if total > 0 {
        Slider::new(0.0..=total as f64, position as f64, |v| {
            key(MediaKey::Seek(v as u64))
        })
        .step(250.0)
        .h(16.0)
        .into()
    } else {
        uikit::widgets::ProgressBar::new(0.0).into()
    };
    let clock = |ms| text(time(ms)).size(size::BODY).font(font::MONO);
    row![clock(position), progress, clock(total)]
        .align_y(Center)
        .spacing(gap::MD)
        .into()
}

fn volume(model: &Model) -> View<'_> {
    row![
        icon(icons::VOLUME_HIGH)
            .size(font::ICON_SIZE)
            .line_height(text::LineHeight::Relative(1.0)),
        Slider::new(0.0..=1.0, model.config.volume, |v| key(MediaKey::Volume(v)))
            .step(0.01)
            .w(94.0),
    ]
    .spacing(gap::SM)
    .align_y(Center)
    .into()
}

pub(super) fn bar(model: &Model) -> View<'_> {
    let mut actions = Row::new().align_y(Center).spacing(gap::SM);
    if model
        .player
        .queue
        .current()
        .is_some_and(|t| t.local_path.is_some() && model.providers.can_stream(t))
    {
        actions = actions
            .push(tool(
                glyph::LINK,
                "Слушать онлайн",
                Msg::Player(Player::Switch(true)),
            ))
            .push(tool(
                glyph::FILE,
                "Локальный файл",
                Msg::Player(Player::Switch(false)),
            ));
    }
    let actions = actions
        .push(volume(model))
        .push(tool(
            icons::PLAYLIST_PLAY,
            "Очередь",
            Msg::Navigate(Page::Queue),
        ))
        .push(tool(icons::ARROW_COLLAPSE, "Мини-плеер", Msg::Mini));
    Card::new(
        column![
            row![
                now(model),
                controls(model),
                container(actions).align_right(Fill)
            ]
            .align_y(Center),
            timeline(model),
        ]
        .spacing(gap::SM),
    )
    .padding([gap::MD, gap::LG])
    .width(Fill)
    .into()
}

pub(super) fn mini(model: &Model) -> View<'_> {
    let expand = tool(icons::ARROW_EXPAND, "Полное окно", Msg::Mini);
    container(
        column![
            row![now(model), expand].align_y(Center),
            timeline(model),
            row![controls(model), Space::new().width(Fill), volume(model)].align_y(Center),
        ]
        .spacing(gap::SM),
    )
    .padding(gap::MD)
    .center(Fill)
    .into()
}
