use super::*;
use crate::app::mini::ROW;
use uikit::layout::gap;

struct Geometry<'a> {
    containers: Vec<Rectangle>,
    label: &'a str,
    bounds: Option<Rectangle>,
}

impl Operation for Geometry<'_> {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn container(&mut self, _: Option<&Id>, bounds: Rectangle) {
        self.containers.push(bounds);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        if text == self.label {
            self.bounds = Some(bounds);
        }
    }
}

fn measure(
    renderer: &Renderer,
    mut panel: View<'_>,
    area: Size,
    label: &str,
) -> (Rectangle, Vec<Rectangle>) {
    let mut tree = Tree::new(panel.as_widget());
    let widget = panel.as_widget_mut();
    let node = widget.layout(&mut tree, renderer, &Limits::new(Size::ZERO, area));
    let mut geometry = Geometry {
        containers: Vec::new(),
        label,
        bounds: None,
    };
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut geometry);
    (geometry.bounds.expect("missing label"), geometry.containers)
}

#[tokio::test]
async fn missing_artwork_centers_the_note_in_the_whole_cover() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.push(remote_track());
    let symbol = icons::MUSIC_NOTE.to_string();
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (window, area) = opened(size);
        let (note, boxes) = measure(&renderer, view(&model, &window), area, &symbol);
        let cover = boxes
            .iter()
            .find(|r| r.width == r.height && r.contains(note.center()))
            .expect("square cover");
        assert_eq!(note.center(), cover.center());
    }
}

#[tokio::test]
async fn focused_band_has_inset_rail_and_keeps_its_label_outside() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.equalizer_focus = Some(4);
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (window, area) = opened(size);
        let (label, boxes) = measure(&renderer, view(&model, &window), area, "500");
        let focus = boxes
            .iter()
            .find(|r| {
                (r.center_x() - label.center_x()).abs() < 0.1
                    && r.width < gap::XL
                    && r.height > r.width
                    && r.y + r.height <= label.y - gap::XS
            })
            .expect("narrow focus above the frequency");
        let click = |y| {
            let target = Target("500 Hz", Some(Point::new(label.center_x(), y)));
            interact(&renderer, view(&model, &window), target, Button::Left, area)
        };
        for edge in [focus.y, focus.y + focus.height - gap::XS] {
            let (_, captured, messages) = click(edge + gap::XS / 2.0);
            assert!(!captured && messages.is_empty());
        }
        assert!(matches!(
            click(focus.y + gap::XS + 1.0).2.as_slice(),
            [Msg::Equalizer(Eq::Gain(4, 12))]
        ));
        let target = Target("500 Hz", Some(focus.center()));
        let (_, captured, messages) = interact(
            &renderer,
            view(&model, &window),
            target,
            Button::Right,
            area,
        );
        assert!(captured);
        assert!(matches!(
            messages.as_slice(),
            [Msg::Equalizer(Eq::Gain(4, 0))]
        ));
    }
}

#[tokio::test]
async fn errors_stay_in_one_queue_row_above_the_footer_without_hiding_track_details() {
    let renderer = renderer().await;
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (_temp, mut model) = model();
        model.player.queue.tracks = vec![remote_track(); 20];
        model.player.duration = 123_000;
        let (mut window, area) = opened(size);
        let bounds =
            |model: &Model, label: &str| measure(&renderer, view(model, &window), area, label).0;
        let clock = bounds(&model, "2:03");
        let trash = glyph::TRASH.to_string();
        let footer = bounds(&model, &trash);
        let caption = bounds(&model, "Очередь");
        let reason = "Соединение прервано";
        model.notice = Some((true, reason.into()));
        let error = bounds(&model, reason);
        assert!(error.y > caption.y && error.y + error.height <= footer.y);
        assert_eq!(error.height, caption.height);
        assert_eq!(bounds(&model, "2:03"), clock);

        model.notice = Some((true, reason.repeat(20)));
        let symbol = glyph::CLOSE.to_string();
        let (close, boxes) = measure(&renderer, view(&model, &window), area, &symbol);
        let row = boxes
            .iter()
            .find(|r| r.width == area.width && r.height == ROW && r.center_y() == close.center_y())
            .expect("error row");
        assert!(error.is_within(row) && row.y + row.height <= footer.y);
        assert_eq!(bounds(&model, &trash), footer);
        let target = Target("dismiss", Some(close.center()));
        let (_, dismiss) = press(&renderer, &model, &window, area, target);
        assert!(matches!(dismiss, Msg::Dismiss));
        let _ = model.mini_update(&mut window, dismiss);
        assert!(model.notice.is_none());
    }
}

#[tokio::test]
async fn empty_queue_keeps_the_file_picker_visible_above_an_error() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let (window, area) = opened(MINI_MIN_SIZE);
    let caption = "Перетащите файлы сюда";
    let bounds =
        |model: &Model, label: &str| measure(&renderer, view(model, &window), area, label).0;
    let original = bounds(&model, caption);
    model.notice = Some((false, "Готово".into()));
    assert_eq!(bounds(&model, caption), original);
    let reason = "Не удалось открыть файл";
    model.notice = Some((true, reason.into()));
    let picker = bounds(&model, caption);
    assert_eq!(picker.height, original.height);
    assert!(picker.y + picker.height <= bounds(&model, reason).y);
    let (_, pick) = press(&renderer, &model, &window, area, Target(caption, None));
    assert!(matches!(pick, Msg::Library(Library::Pick)));
}

#[tokio::test]
async fn queue_highlight_and_clicks_reach_all_four_corners() {
    let mut renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 2];
    model.player.queue.tracks[0].duration_ms = 123_000;
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let (window, area) = opened(size);
        let panel = || view(&model, &window);
        let (time, _) = measure(&renderer, panel(), area, "2:03");
        assert!((area.width - time.x - time.width - gap::SM).abs() < 0.01);
        let frame = render::snapshot(&mut renderer, panel(), area, &uikit::Theme::Dark, 1);
        let top = (time.center_y() - ROW / 2.0) as u32;
        let next = top + ROW as u32;
        let fill = frame[(frame.width() / 2, time.center_y() as u32)];
        assert_ne!(fill, frame[(frame.width() / 2, next)]);
        let click = |x, y, button| {
            let point = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let target = Target("queue row", Some(point));
            interact(&renderer, panel(), target, button, area).2
        };
        for x in [0, frame.width() - 1] {
            for y in [top, next - 1] {
                assert_eq!(frame[(x, y)], fill);
                assert!(matches!(
                    click(x, y, Button::Left).as_slice(),
                    [Msg::Player(Player::Key(MediaKey::Toggle))]
                ));
                assert!(matches!(
                    click(x, y, Button::Right).as_slice(),
                    [Msg::Player(Player::Remove(0))]
                ));
            }
        }
        assert!(matches!(
            click(frame.width() - 1, next, Button::Left).as_slice(),
            [Msg::Player(Player::SelectQueued(1))]
        ));
    }
}

#[tokio::test]
async fn queue_scrollbar_stays_inside_the_window_and_never_acts_on_a_track() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    model.player.queue.tracks = vec![remote_track(); 100];
    let (window, area) = opened(MINI_MIN_SIZE);
    let (rank, _) = measure(&renderer, view(&model, &window), area, "2");
    let rail = Point::new(area.width - gap::XS, rank.center_y());
    for button in [Button::Left, Button::Right] {
        let target = Target("scrollbar", Some(rail));
        let (_, captured, messages) =
            interact(&renderer, view(&model, &window), target, button, area);
        assert!(messages.is_empty());
        if button == Button::Left {
            assert!(captured);
        }
    }
}
