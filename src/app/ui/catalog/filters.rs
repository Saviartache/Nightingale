use super::*;
use crate::app::catalog::{Filter, Rule, Sort};
use iced::widget::column;
use uikit::widgets::Selectable;

pub(super) fn summary(model: &Model) -> View<'static> {
    let total = model.rows().len();
    let count = model.row_count();
    let badge = Badge::accent(if count == total {
        total.to_string()
    } else {
        format!("{count} / {total}")
    });
    let save = matches!(model.catalog.page, Page::Favorites | Page::Playlist(..)).then(|| {
        Button::secondary(model.config.language.smart_playlist())
            .hug()
            .on_press(Msg::Dialog(Some(Dialog::SmartPlaylist)))
    });
    row![badge, save].align_y(Center).spacing(gap::SM).into()
}

pub(super) fn bar(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let rule = &model.catalog.filters.rule;
    let artist = row![
        icons::mark(icons::ACCOUNT_MUSIC, font::ICON_SIZE),
        label(
            rule.artist.as_deref().unwrap_or(lang.all_artists()),
            size::LEAD,
            LabelTone::Inherit
        ),
    ]
    .align_y(Center)
    .spacing(gap::SM);
    let choices = [
        Choice(lang.position(), Sort::Position),
        Choice(lang.title(), Sort::Title),
        Choice(lang.artist(), Sort::Artist),
        Choice(lang.album(), Sort::Album),
        Choice(lang.duration(), Sort::Duration),
    ];
    let current = choices.iter().find(|c| c.1 == rule.sort).copied();
    let sort = select(choices, current, CONTROL_HEIGHT, |Choice(_, sort)| {
        Msg::Filter(Filter::Sort(sort))
    });
    let arrow = if rule.descending {
        glyph::ARROW_DOWN
    } else {
        glyph::ARROW_UP
    };
    row![
        TextInput::new(lang.search_list(), &rule.query)
            .on_input(|s| Msg::Filter(Filter::Query(s)))
            .width(Fill),
        Button::new(artist)
            .width(Fill)
            .variant(selected(rule.artist.is_some()))
            .on_press(Msg::Filter(Filter::OpenArtists)),
        container(sort).width(134),
        icons::button(arrow).on_press(Msg::Filter(Filter::Reverse)),
        icons::button(icons::STAR)
            .variant(selected(rule.favorites))
            .on_press(Msg::Filter(Filter::Favorites)),
        tool(
            glyph::CLOSE,
            (*rule != Rule::default()).then_some(Msg::Filter(Filter::Reset))
        ),
    ]
    .align_y(Center)
    .spacing(gap::SM)
    .into()
}

pub(in crate::app::ui) fn artists(model: &Model) -> View<'_> {
    let picker = &model.catalog.filters.picker;
    let mut input = TextInput::new("", &picker.query)
        .id("playlist-artist")
        .on_input(|s| Msg::Filter(Filter::FindArtist(s)));
    if let Some(&first) = picker.matches.first() {
        input = input.on_submit(Msg::Filter(Filter::Artist(Some(
            picker.names[first].1.clone(),
        ))));
    }
    let height = (CONTROL_HEIGHT + gap::XS) * picker.names.len().clamp(1, 7) as f32;
    column![input, container(artist_rows(model)).height(height)]
        .spacing(gap::SM)
        .into()
}

fn artist_rows(model: &Model) -> View<'_> {
    const ROW: f32 = CONTROL_HEIGHT + gap::XS;
    let state = &model.catalog.filters;
    let picker = &state.picker;
    let count = picker.matches.len();
    if count == 0 {
        return muted(model.config.language.no_artists()).into();
    }
    let first = picker.first.min(count.saturating_sub(picker.visible));
    let range = first.saturating_sub(2)..(first + picker.visible + 2).min(count);
    let mut list = viewport::virtual_rows(
        &range,
        ROW,
        (picker.first, picker.visible),
        |first, visible| Msg::Filter(Filter::ScrollArtists(first, visible)),
    );
    for &slot in &picker.matches[range.clone()] {
        let name = &picker.names[slot].1;
        let entry = Selectable::new(label(name, size::TITLE, LabelTone::Normal))
            .selected(state.rule.artist.as_ref() == Some(name))
            .on_press(Msg::Filter(Filter::Artist(Some(name.clone()))));
        list = list.push(container(entry).height(ROW));
    }
    list = list.push(Space::new().height((count - range.end) as f32 * ROW));
    scrollable(list.padding(iced::padding::right(scrollbar::SAFE_PADDING)))
        .id("artist-rows")
        .direction(scrollbar::vertical())
        .style(scrollbar::style())
        .height(ROW * count.min(7) as f32)
        .into()
}
