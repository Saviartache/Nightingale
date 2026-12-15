use super::{Bootstrap, Message, Model, Page, fetch, opened_catalog};
use crate::app::{chrome, ui};
use iced::advanced::widget::{Id, Operation, Tree};
use iced::advanced::{Layout, layout::Limits, renderer::Headless};
use iced::{Pixels, Rectangle, Size};
use iced_renderer::Renderer;
use std::sync::Arc;

const CREATE: &str = "Новый плейлист";

#[derive(Default)]
struct Shortcuts(Vec<String>);

impl Operation for Shortcuts {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&Id>, _: Rectangle, text: &str) {
        if text.starts_with("Mix ") || text == CREATE {
            self.0.push(text.into());
        }
    }
}

fn shortcuts(model: &Model, renderer: &Renderer) -> Vec<String> {
    let window = chrome::Window::default();
    let mut view = ui::view(model, &window);
    let widget = view.as_widget_mut();
    let mut tree = Tree::new(&*widget);
    let limits = Limits::new(Size::ZERO, Size::new(1200.0, 1000.0));
    let node = widget.layout(&mut tree, renderer, &limits);
    let mut labels = Shortcuts::default();
    widget.operate(&mut tree, Layout::new(&node), renderer, &mut labels);
    labels.0
}

async fn open(model: &mut Model, page: Page) {
    let _ = model.update(Message::Navigate(page.clone()));
    let data = fetch(model.db.clone(), model.providers.clone(), page, 0).await;
    let _ = model.loaded(model.catalog.generation, Ok(data.unwrap()));
}

#[tokio::test]
async fn quick_access_only_remembers_five_successfully_opened_playlists() {
    let (_temp, mut model) = opened_catalog().await;
    let mut ids = Vec::new();
    for i in 1..=6 {
        let name = format!("Mix {i}");
        let id = model.db.create_playlist(name.clone()).await.unwrap();
        open(&mut model, Page::Playlist(id, name)).await;
        ids.push(id);
    }
    let expected = [ids[5], ids[4], ids[3], ids[2], ids[1]];
    assert_eq!(model.config.recent_playlists, expected);

    let page = Page::Playlist(ids[0], "Mix 1".into());
    let _ = model.update(Message::Navigate(page.clone()));
    let stale = model.catalog.generation;
    let result = fetch(model.db.clone(), model.providers.clone(), page.clone(), 0).await;
    open(&mut model, Page::Library).await;
    let _ = model.loaded(stale, result);
    assert_eq!(model.config.recent_playlists, expected);

    let _ = model.update(Message::Navigate(page));
    let ticket = model.catalog.generation;
    let _ = model.update(Message::ShowLoading(ticket));
    let _ = model.loaded(ticket, Err("offline".into()));
    assert_eq!(model.config.recent_playlists, expected);
}

#[tokio::test]
async fn quick_access_shows_recent_playlists_first_and_create_last() {
    let renderer =
        <Renderer as Headless>::new(uikit::font::NERD_FONT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("software renderer for quick access layout");
    let (_temp, mut model) = opened_catalog().await;
    assert_eq!(shortcuts(&model, &renderer), [CREATE]);
    for i in 1..=7 {
        model.db.create_playlist(format!("Mix {i}")).await.unwrap();
    }
    open(&mut model, Page::Library).await;
    let library = model.catalog.playlists.clone();
    for index in [0, 1, 0] {
        let (id, name) = &library[index];
        open(&mut model, Page::Playlist(*id, name.clone())).await;
    }
    open(&mut model, Page::Home).await;
    assert_eq!(model.catalog.playlists, library);
    let expected = ["Mix 1", "Mix 2", "Mix 7", "Mix 6", "Mix 5", CREATE];
    assert_eq!(shortcuts(&model, &renderer), expected);

    model.storage.save_config(&model.config).unwrap();
    let storage = model.storage.clone();
    drop(model);
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    open(&mut model, Page::Home).await;
    assert_eq!(shortcuts(&model, &renderer), expected);

    model.db.delete_playlist(library[0].0).await.unwrap();
    open(&mut model, Page::Home).await;
    assert_eq!(
        shortcuts(&model, &renderer),
        ["Mix 2", "Mix 7", "Mix 6", "Mix 5", "Mix 4", CREATE]
    );
}
