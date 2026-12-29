use super::{Bulk, Dialog, Msg, Progress, Status, Transfer, glyph, icons, view};
use crate::app::ui::buttons::{click, model, renderer};
use uikit::mouse::Button;

fn progress(id: &str, status: Status) -> Progress {
    Progress {
        id: id.into(),
        provider: "hitmo".into(),
        title: id.into(),
        downloaded: 0,
        total: None,
        bytes_per_second: 0,
        eta_seconds: None,
        status,
    }
}

#[tokio::test]
async fn bulk_buttons_follow_the_state_of_the_downloads() {
    let renderer = renderer().await;
    let (_temp, mut model) = model();
    let press = |model: &_, label: &str| {
        let (_, messages) = click(&renderer, view(model), label, Button::Left);
        let [message]: [Msg; 1] = messages.try_into().expect("one action per click");
        message
    };
    let lang = model.config.language;
    model
        .downloads
        .insert(progress("failed", Status::Failed("HTTP".into())));
    let retry = press(&model, lang.retry_failed());
    assert!(matches!(retry, Msg::Transfer(Transfer::All(Bulk::Retry))));
    let single = press(&model, &glyph::REFRESH.to_string());
    assert!(matches!(single, Msg::Transfer(Transfer::Resume(id)) if id == "failed"));
    let cancel = press(&model, &glyph::TRASH.to_string());
    assert!(matches!(cancel, Msg::Dialog(Some(Dialog::CancelDownloads))));

    model.downloads.remove("failed");
    model.downloads.insert(progress("queued", Status::Queued));
    let pause = press(&model, &icons::PAUSE.to_string());
    assert!(matches!(pause, Msg::Transfer(Transfer::All(Bulk::Pause))));

    model.downloads.insert(progress("queued", Status::Paused));
    let resume = press(&model, &icons::PLAY.to_string());
    assert!(matches!(resume, Msg::Transfer(Transfer::All(Bulk::Resume))));

    model.downloads.insert(progress("queued", Status::Complete));
    let clear = press(&model, &icons::BROOM.to_string());
    let _ = model.update(clear);
    assert!(model.downloads.is_empty());
}
