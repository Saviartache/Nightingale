use super::{Msg, View, font, ink};
use iced::advanced::text::{Paragraph as _, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Layout, Text, Widget, layout, mouse, renderer, text};
use iced::{Element, Fill, Length, Rectangle, Renderer, Size, Theme};
use unicode_segmentation::UnicodeSegmentation;

#[cfg(test)]
#[path = "../../../tests/app/ellipsis.rs"]
mod tests;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

#[derive(Default)]
struct State {
    original: String,
    width: f32,
    paragraph: Paragraph,
}

pub(super) enum Tone {
    Normal,
    Inherit,
    Muted,
    Accent,
}

pub(super) fn label(value: &str, size: f32, tone: Tone) -> View<'_> {
    sized(value, size, tone, Fill)
}

pub(super) fn sized(value: &str, size: f32, tone: Tone, width: Length) -> View<'_> {
    Element::new(Label {
        value,
        size,
        tone,
        width,
    })
}

pub(super) fn link<'a>(
    value: &'a str,
    size: f32,
    tone: Tone,
    on_press: impl Fn() -> Msg + 'a,
) -> View<'a> {
    let text = sized(value, size, tone, Length::Shrink);
    iced::widget::button(text)
        .padding(0)
        .style(uikit::button::tab(false))
        .on_press_with(on_press)
        .into()
}

struct Label<'a> {
    value: &'a str,
    size: f32,
    tone: Tone,
    width: Length,
}

impl Widget<Msg, Theme, Renderer> for Label<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let width = limits.max().width;
        if state.width != width
            || state.original != self.value
            || state.paragraph.size().0 != self.size
        {
            self.value.clone_into(&mut state.original);
            state.width = width;
            state.paragraph = truncate(self.value, |content| {
                let paragraph = Paragraph::with_text(Text {
                    content,
                    bounds: Size::INFINITE,
                    size: self.size.into(),
                    line_height: text::LineHeight::default(),
                    font: font::NERD_FONT,
                    align_x: text::Alignment::Left,
                    align_y: iced::alignment::Vertical::Top,
                    shaping: text::Shaping::Auto,
                    wrapping: text::Wrapping::None,
                });
                (paragraph.min_width() <= width).then_some(paragraph)
            });
        }
        let height = text::LineHeight::default().to_absolute(self.size.into()).0;
        let intrinsic = Size::new(state.paragraph.min_width().ceil(), height);
        layout::Node::new(limits.resolve(self.width, height, intrinsic))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(clip) = viewport.intersection(&layout.bounds()) else {
            return;
        };
        let palette = theme.palette();
        let color = match self.tone {
            Tone::Normal => palette.text,
            Tone::Inherit => style.text_color,
            Tone::Muted => ink::level(&palette, ink::SECONDARY),
            Tone::Accent => uikit::color::mix(palette.text, palette.primary, ink::SECONDARY),
        };
        let state = tree.state.downcast_ref::<State>();
        renderer.fill_paragraph(&state.paragraph, layout.position(), color, clip);
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.text(None, layout.bounds(), self.value);
    }
}

fn truncate<T: Default>(value: &str, mut fit: impl FnMut(&str) -> Option<T>) -> T {
    let cleaned;
    let value = if value.contains(char::is_control) {
        cleaned = value.replace(char::is_control, " ");
        cleaned.as_str()
    } else {
        value
    };
    if let Some(full) = fit(value) {
        return full;
    }
    let Some(mut best) = fit("...") else {
        return T::default();
    };
    let cuts: Vec<_> = value.grapheme_indices(true).map(|(i, _)| i).collect();
    let mut candidate = String::new();
    let (mut low, mut high) = (0, cuts.len());
    while high > low + 1 {
        let keep = low.midpoint(high);
        candidate.clear();
        candidate.push_str(&value[..cuts[keep.div_ceil(2)]]);
        candidate.push_str("...");
        if keep >= 2 {
            candidate.push_str(&value[cuts[cuts.len() - keep / 2]..]);
        }
        if let Some(fitted) = fit(&candidate) {
            best = fitted;
            low = keep;
        } else {
            high = keep;
        }
    }
    best
}
