use super::{Button, ButtonVariant, Msg, font, glyph};
use iced::{Fill, Pixels, padding, widget::text};
use uikit::control::CONTROL_HEIGHT;

// Glyphs from the UI kit's ZedMono Nerd Font Mono.
pub(super) const HOME: char = '\u{f02dc}';
pub(super) const MUSIC_BOX_MULTIPLE: char = '\u{f0333}';
pub(super) const STAR: char = '\u{f04ce}';
pub(super) const HISTORY: char = '\u{f02da}';
pub(super) const QUEUE: char = glyph::LIST_UL;
pub(super) const PLAYLIST_PLAY: char = '\u{f0411}';
pub(super) const PLAYLIST_PLUS: char = '\u{f0412}';
pub(super) const PLAYLIST_MINUS: char = '\u{f0410}';
pub(super) const PLAYLIST_REMOVE: char = '\u{f0413}';
pub(super) const CLOUD_DOWNLOAD: char = '\u{f0162}';
pub(super) const DOWNLOAD_CIRCLE: char = '\u{f1464}';
pub(super) const PLAYLIST_MUSIC: char = '\u{f0cb8}';
pub(super) const COG: char = '\u{f0493}';
pub(super) const THEME_LIGHT_DARK: char = '\u{f050e}';
pub(super) const DATABASE_EXPORT: char = '\u{f095e}';
pub(super) const DATABASE_IMPORT: char = '\u{f095d}';
pub(super) const BROOM: char = '\u{f00e2}';

pub(super) const ACCOUNT_MUSIC: char = '\u{f0803}';
pub(super) const ALBUM: char = '\u{f0025}';
pub(super) const MUSIC_NOTE: char = '\u{f0387}';
pub(super) const PLAY: char = '\u{f040a}';
pub(super) const PAUSE: char = '\u{f03e4}';
pub(super) const SKIP_PREVIOUS: char = '\u{f04ae}';
pub(super) const SKIP_NEXT: char = '\u{f04ad}';
pub(super) const SHUFFLE: char = '\u{f049d}';
pub(super) const REPEAT: char = '\u{f0456}';
pub(super) const REPEAT_ONCE: char = '\u{f0458}';
pub(super) const VOLUME_HIGH: char = '\u{f057e}';
pub(super) const VOLUME_OFF: char = '\u{f0581}';
pub(super) const ARROW_COLLAPSE: char = '\u{f0615}';
pub(super) const ARROW_EXPAND: char = '\u{f0616}';

pub(super) const COMPACT: f32 = 24.0;
const FILE_MUSIC: char = '\u{f0223}';
const BANK: char = '\u{f0070}';
const DELTA: char = '\u{f01c2}';
const SOUNDCLOUD: char = '\u{f1be}';
const LEVELS: char = '\u{f00e9}';
const RADIO: char = '\u{f0439}';
const CHART: char = '\u{f201}';
const SIGNAL: char = '\u{f012}';
const DIAMOND: char = '\u{f219}';

pub(super) fn mark(symbol: char, size: f32) -> text::Text<'static> {
    fitted_mark(symbol, size, size)
}

pub(super) fn fitted_mark(symbol: char, size: f32, height: f32) -> text::Text<'static> {
    // Most ZedMono icons span half an em. Balance tall outlines and wide, shallow marks.
    let scale = match symbol {
        glyph::FILE | glyph::BOLT => 0.75,
        PLAY | FILE_MUSIC | '\u{f1d6}' => 0.8,
        PAUSE | glyph::TRASH | glyph::COPY | glyph::PAPERCLIP | '\u{f0510}' => 0.86,
        REPEAT | REPEAT_ONCE => 0.9,
        BANK => 0.91,
        SOUNDCLOUD => 1.06,
        '\u{f04b}' => 1.08,
        '\u{f05f5}' | '\u{f8d9}' => 0.69,
        RADIO => 0.95,
        _ => 1.0,
    };
    let mark = font::icon(symbol)
        .size(size * scale)
        .wrapping(text::Wrapping::None)
        .center();
    let adjustment = match symbol {
        DELTA | RADIO | CHART | SIGNAL => 0.1,
        LEVELS => 0.18,
        DIAMOND => -0.08,
        _ => 0.0,
    };
    if adjustment != 0.0 {
        // Balance the ink without moving the label or changing the row height.
        mark.height(height)
            .line_height(Pixels(height - size * adjustment))
            .align_y(iced::Top)
    } else {
        mark.line_height(Pixels(height))
    }
}

pub(super) fn button(symbol: char) -> Button<'static, Msg> {
    square(symbol, CONTROL_HEIGHT, font::ICON_SIZE)
}

pub(super) fn square(symbol: char, side: f32, size: f32) -> Button<'static, Msg> {
    // The triangle and the short bottom row of the playlist pull the ink left and up.
    let inset = size * 0.05;
    let padding = match symbol {
        PLAY => padding::left(inset),
        PLAYLIST_PLAY => padding::top(inset).left(inset),
        glyph::CHEVRON_DOWN => padding::bottom(inset),
        _ => iced::Padding::ZERO,
    };
    Button::new(mark(symbol, size).width(Fill))
        .width(side.into())
        .height(side)
        .padding(padding)
        .variant(ButtonVariant::Secondary)
}
