use super::*;
use crate::app::catalog::{Filter, Rule, Sort};
use uikit::widgets::{Choice, ChoiceList};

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
    action_row![badge, save].into()
}

pub(super) fn bar(model: &Model) -> View<'_> {
    let lang = model.config.language;
    let rule = &model.catalog.filters.rule;
    let artist = action_row![
        Icon::new(icons::ACCOUNT_MUSIC),
        Ellipsis::new(
            rule.artist.as_deref().unwrap_or(lang.all_artists()),
            size::LEAD,
            LabelTone::Inherit
        ),
    ];
    let choices = [
        (Sort::Position, lang.position()),
        (Sort::Title, lang.title()),
        (Sort::Artist, lang.artist()),
        (Sort::Album, lang.album()),
        (Sort::Duration, lang.duration()),
    ];
    let sort = Select::keyed(choices, Some(rule.sort), |sort| {
        Msg::Filter(Filter::Sort(sort))
    });
    let arrow = if rule.descending {
        glyph::ARROW_DOWN
    } else {
        glyph::ARROW_UP
    };
    action_row![
        TextInput::new(lang.search_list(), &rule.query)
            .on_input(|s| Msg::Filter(Filter::Query(s)))
            .width(Fill),
        Button::new(artist)
            .width(Fill)
            .variant(ButtonVariant::selected(rule.artist.is_some()))
            .on_press(Msg::Filter(Filter::OpenArtists)),
        container(sort).width(134),
        Button::icon(arrow).on_press(Msg::Filter(Filter::Reverse)),
        Button::icon(icons::STAR)
            .variant(ButtonVariant::selected(rule.favorites))
            .on_press(Msg::Filter(Filter::Favorites)),
        Button::tool(
            glyph::CLOSE,
            (*rule != Rule::default()).then_some(Msg::Filter(Filter::Reset))
        ),
    ]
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
    ChoiceList::virtualized(
        picker.matches.len(),
        picker.names.len().clamp(1, 7),
        (picker.first, picker.visible),
        |first, visible| Msg::Filter(Filter::ScrollArtists(first, visible)),
        |rank| {
            let name = &picker.names[picker.matches[rank]].1;
            Choice::option(
                name,
                model.catalog.filters.rule.artist.as_ref() == Some(name),
            )
            .on_press_with(move || Msg::Filter(Filter::Artist(Some(name.clone()))))
        },
    )
    .id("artist-rows")
    .empty_message(model.config.language.no_artists())
    .filtered(input)
}
