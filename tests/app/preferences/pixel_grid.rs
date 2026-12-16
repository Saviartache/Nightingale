use super::*;
use futures::StreamExt;
use iced_runtime::{Action::Output, task::into_stream};
use tokio::time::{Duration, Instant, advance};

fn change(grid: PixelGrid) -> Message {
    Message::Preference(Action::PixelGrid(grid))
}

async fn output(task: Task<Message>) -> Message {
    assert_eq!(task.units(), 1);
    let mut events = into_stream(task).unwrap();
    let Some(Output(message)) = events.next().await else {
        panic!("missing task output");
    };
    message
}

async fn complete_write(model: &mut Model, write: Task<Message>) {
    let saved = output(write).await;
    assert!(matches!(saved, Message::ConfigSaved(Ok(()))));
    assert_eq!(model.update(saved).units(), 0);
}

#[tokio::test(start_paused = true)]
async fn rapid_changes_save_the_last_mix_after_300_ms_of_inactivity() {
    let (_temp, mut model, _startup) = isolated();
    let original = model.config.pixel_grid;
    let mut grid = original;
    grid.speed = 0.0;
    grid.glow = 1.5;
    grid.effects.thickness = 1.75;
    grid.effects.spacing = 0.0;
    grid.effects.vertical_gap = 0.65;
    grid.effects.detail = 0.5;
    grid.effects.prism = 0.75;
    grid.effects.echo = 0.3;
    grid.effects.delay_ms = 250;
    let started = Instant::now();
    let mut first = Box::pin(output(model.update(change(grid))));
    assert!(futures::poll!(&mut first).is_pending());
    assert_eq!(model.config.pixel_grid, grid);
    for (index, offset) in [-0.12, 0.08, 0.15].into_iter().enumerate() {
        advance(Duration::from_millis(60)).await;
        grid.effects.lines[index].offset = offset;
        assert_eq!(model.update(change(grid)).units(), 0);
    }
    let last_edit = Instant::now();
    let wake = first.await;
    assert_eq!(started.elapsed(), Duration::from_millis(300));
    let mut next = Box::pin(output(model.update(wake)));
    assert!(futures::poll!(&mut next).is_pending());
    advance(Duration::from_millis(179)).await;
    assert!(futures::poll!(&mut next).is_pending());
    assert_eq!(model.config.pixel_grid, grid);
    assert_eq!(model.storage.config().unwrap().pixel_grid, original);
    let due = next.await;
    assert_eq!(last_edit.elapsed(), Duration::from_millis(300));
    let write = model.update(due);
    complete_write(&mut model, write).await;
    assert_eq!(model.storage.config().unwrap().pixel_grid, grid);
}

#[tokio::test(start_paused = true)]
async fn other_config_writes_share_the_grid_timer_and_keep_the_latest_mix() {
    let (_temp, mut model, _startup) = isolated();
    let mut grid = model.config.pixel_grid;
    assert_eq!(model.update(change(grid)).units(), 0);
    grid.effects.blur = 0.4;
    let timer = model.update(change(grid));
    let language = Message::Preference(Action::Language(Language::En));
    let first_write = model.update(language);
    advance(Duration::from_millis(100)).await;
    grid.effects.blur = 0.8;
    assert_eq!(model.update(change(grid)).units(), 0);
    let next = model.update(output(timer).await);
    // The language change is still being written when the second edit settles.
    assert_eq!(model.update(output(next).await).units(), 0);
    let pending = model.update(output(first_write).await);
    complete_write(&mut model, pending).await;
    let saved = model.storage.config().unwrap();
    assert_eq!(saved.language, Language::En);
    assert_eq!(saved.pixel_grid, grid);
}

#[tokio::test(start_paused = true)]
async fn a_custom_mix_and_its_reset_survive_restart_without_a_close_event() {
    let (_temp, mut model, _startup) = isolated();
    let storage = model.storage.clone();
    let original = model.config.pixel_grid;
    let mut grid = original;
    grid.effects.bloom = 0.8;
    grid.effects.lines[1].speed = 2.25;
    for expected in [grid, original] {
        let due = output(model.update(change(expected))).await;
        let write = model.update(due);
        complete_write(&mut model, write).await;
        drop(model);
        let boot = Bootstrap::isolated(storage.clone()).unwrap();
        (model, _) = Arc::new(boot).start().unwrap();
        assert_eq!(model.config.pixel_grid, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn invalid_settings_do_not_change_the_grid_or_schedule_a_write() {
    let (_temp, mut model, _startup) = isolated();
    let mut grid = model.config.pixel_grid;
    grid.speed = 0.0;
    let due = output(model.update(change(grid))).await;
    let write = model.update(due);
    complete_write(&mut model, write).await;
    let mut invalid = [grid; 5];
    invalid[0].effects.thickness = f32::NAN;
    invalid[1].effects.spacing = f32::NEG_INFINITY;
    invalid[2].effects.detail = f32::INFINITY;
    invalid[3].density = f32::NAN;
    invalid[4].effects.lines[2].amplitude = 2.1;
    let strengths = [f32::NAN, f32::INFINITY, -0.1, 1.1].map(|strength| {
        let mut invalid = grid;
        invalid.effects.prism = strength;
        invalid
    });
    for rejected in invalid.into_iter().chain(strengths) {
        assert_eq!(model.update(change(rejected)).units(), 0);
        assert_eq!(model.config.pixel_grid, grid);
    }
    advance(Duration::from_secs(1)).await;
    assert_eq!(model.storage.config().unwrap().pixel_grid, grid);
}
