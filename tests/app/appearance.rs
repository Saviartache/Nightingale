use super::*;
use futures::StreamExt;
use iced_runtime::{Action, task::into_stream, window::Action::GetOldest};

fn idle() -> Appearance {
    Appearance {
        projects: None,
        selected: ThemeType::default(),
        palette: ThemeType::default().to_iced_theme(),
        writing: false,
        exiting: false,
    }
}

#[tokio::test]
async fn exit_closes_the_window_instead_of_stopping_the_event_loop() {
    let mut appearance = idle();
    let mut actions = into_stream(appearance.exit()).expect("exit must produce a task");
    assert!(matches!(
        actions.next().await,
        Some(Action::Window(GetOldest(_)))
    ));
    assert!(appearance.exiting);
}

#[test]
fn exit_waits_for_a_pending_theme_write() {
    let mut appearance = Appearance {
        writing: true,
        ..idle()
    };
    assert!(into_stream(appearance.exit()).is_none());
    assert!(appearance.exiting);
}
