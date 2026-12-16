use super::*;
use crate::app::equalizer::PREAMP;
use crate::app::ui::buttons;
use crate::core::equalizer::Preset;
use crate::platform::desktop::{MINI_MIN_SIZE, MINI_SIZE};
use uikit::Size;
use uikit::testing::{Layout, layout::Limits, widget::Tree};

#[tokio::test]
async fn mini_toolbar_keeps_both_selectors_aligned_with_room_for_the_gain() {
    let renderer = buttons::renderer().await;
    let (_temp, mut model) = buttons::model();
    model.player.speed = 125;
    model.config.equalizer.select(Preset::Acoustic);
    model.equalizer_focus = Some(PREAMP);
    for size in [MINI_SIZE, MINI_MIN_SIZE] {
        let bounds = Size::new(size.width - 2.0 * gap::XS, CONTROL);
        let mut bar = toolbar(&model, -12);
        let mut tree = Tree::new(bar.as_widget());
        let node =
            bar.as_widget_mut()
                .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, bounds));
        let layout = Layout::new(&node);
        assert_eq!(layout.bounds().size(), bounds);
        let controls = layout
            .children()
            .map(|item| item.bounds())
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), 4);
        for control in &controls {
            assert_eq!(control.center_y(), bounds.height / 2.0);
            assert!(control.is_within(&layout.bounds()));
        }
        assert!(controls[1].width >= 3.0 * size::BODY * 0.6);
        assert!(controls[2].width >= 100.0 && controls[3].width >= 100.0);
    }
}
