use super::http::{Access, Route, route};
use super::state::{Report, State};
use super::{Control, Event, PlaybackEvent, launch};
use crate::core::Track;
use serde_json::{Value, json};

fn report(generation: u64, event: &str) -> Report {
    serde_json::from_value(json!({
        "generation":generation, "event":event, "position":1234, "duration":6789
    }))
    .unwrap()
}

fn commands(state: &mut State, generation: u64, event: &str) -> Value {
    let response = state.sync(report(generation, event));
    serde_json::to_value(response.reply).unwrap()["commands"].take()
}

#[test]
fn controls_are_coalesced_and_ready_is_the_first_command_delivery_point() {
    let mut state = State::new("abcdefghijk", 1, 2000, 0.25).unwrap();
    state.control(Control::Volume(0.5)).unwrap();
    state.control(Control::Seek(3045)).unwrap();
    assert_eq!(commands(&mut state, 0, "init"), json!([]));
    assert_eq!(commands(&mut state, 1, "position"), json!([]));
    assert_eq!(
        commands(&mut state, 1, "ready"),
        json!([
            {"action":"volume","value":0.5},
            {"action":"seek","value":3045},
            {"action":"play"}
        ])
    );
    assert_eq!(commands(&mut state, 1, "ready"), json!([]));
    state.control(Control::Pause).unwrap();
    assert_eq!(
        commands(&mut state, 1, "position"),
        json!([{"action":"pause"}])
    );
    assert!(state.control(Control::Volume(f32::NAN)).is_err());
}

#[test]
fn stale_iframe_can_only_discover_current_generation_and_cannot_end_next_song() {
    let mut state = State::new("abcdefghijk", 2, 0, 1.0).unwrap();
    let stale = state.sync(report(1, "ended"));
    let response = serde_json::to_value(stale.reply).unwrap();
    assert_eq!(response["id"], "abcdefghijk");
    assert_eq!(response["generation"], 2);
    assert_eq!(response["commands"], json!([]));
    assert!(stale.events.is_empty());
    state.sync(report(2, "ready"));
    let first = state.sync(report(2, "playing"));
    assert!(
        first
            .events
            .contains(&Event::Audio(PlaybackEvent::Started(6789)))
    );
    assert!(first.events.contains(&Event::Playing(true)));
    let next = state.sync(report(2, "playing"));
    assert!(
        !next
            .events
            .contains(&Event::Audio(PlaybackEvent::Started(6789)))
    );
    let ended = state.sync(report(2, "ended"));
    assert_eq!(ended.events, [Event::Audio(PlaybackEvent::Ended)]);
    assert!(state.sync(report(2, "ended")).events.is_empty());
}

#[test]
fn terminal_pause_does_not_prevent_queue_advance_and_stop_does_not_advance_it() {
    let mut state = State::new("abcdefghijk", 1, 0, 0.9).unwrap();
    state.sync(report(1, "ready"));
    state.sync(report(1, "playing"));
    let pause = state.sync(report(1, "paused"));
    assert!(pause.events.contains(&Event::Playing(false)));
    let ended = state.sync(report(1, "ended"));
    assert_eq!(
        ended.events,
        [Event::Playing(true), Event::Audio(PlaybackEvent::Ended)]
    );
    let mut state = State::new("ABCDEFGHIJK", 2, 0, 0.5).unwrap();
    state.sync(report(2, "ready"));
    state.sync(report(2, "playing"));
    state.control(Control::Stop).unwrap();
    assert_eq!(
        commands(&mut state, 2, "position"),
        json!([{"action":"stop"}])
    );
    assert!(state.sync(report(2, "ended")).events.is_empty());
}

#[test]
fn loopback_routes_require_exact_host_same_origin_and_private_header() {
    let access = Access::new("127.0.0.1:4321".into()).unwrap();
    let url = access.url();
    assert_eq!(url.query(), None);
    let key = url.fragment().unwrap();
    assert!(key.len() >= 43);
    let good = format!(
        "POST /sync HTTP/1.1\r\nHost: 127.0.0.1:4321\r\nOrigin: http://127.0.0.1:4321\r\nX-Nightingale: {key}\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n"
    );
    assert_eq!(route(&access, good.as_bytes()), Some(Route::Sync(12)));
    let watch = good
        .replace("/sync", "/watch")
        .replace("Length: 12", "Length: 2");
    assert_eq!(route(&access, watch.as_bytes()), Some(Route::Watch));
    for bad in [
        watch.replace(key, "wrong"),
        watch.replace("Length: 2", "Length: 3"),
        watch.replace("Origin: http://127.0.0.1:4321", "Origin: null"),
        good.replace(key, "wrong"),
        good.replace(
            "Origin: http://127.0.0.1:4321",
            "Origin: https://example.net",
        ),
        good.replace("Host: 127.0.0.1:4321", "Host: example.net"),
        good.replace("Length: 12", "Length: 9999"),
        good.replace("Length: 12", "Length: 0\r\nContent-Length: 12"),
        good.replace("Length: 12", "Length: 12\r\nTransfer-Encoding: chunked"),
        good.replace("/sync", "/sync?q=private"),
        good.replace("POST", "OPTIONS"),
    ] {
        assert_eq!(route(&access, bad.as_bytes()), None);
    }
}

#[test]
fn load_validates_track_and_generation_without_polling_or_opening_browser() {
    assert!(launch(&Track::default(), 0, 0.5).is_err());
    let track = super::super::bookmark("abcdefghijk");
    let (mut player, stream) = launch(&track, 0, 0.5).unwrap();
    assert_eq!(player.generation(), 1);
    assert!(player.load(&Track::default(), 0, 0.5).is_err());
    assert_eq!(player.generation(), 1);
    player.load(&track, 0, 0.5).unwrap();
    assert_eq!(player.generation(), 2);
    player.control(Control::Stop).unwrap();
    drop(stream);
    assert!(player.control(Control::Resume).is_err());
}

#[tokio::test]
async fn loopback_serves_assets_and_synchronizes_playback_without_a_browser() {
    playback_session(false).await;
}

#[tokio::test]
async fn dropping_a_player_closes_the_watch_socket_without_waiting_for_a_poll() {
    playback_session(true).await;
}

async fn playback_session(cancel_while_playing: bool) {
    use futures::{StreamExt, channel::mpsc};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let access = Access::new(listener.local_addr().unwrap().to_string()).unwrap();
    let page = access.url();
    let key = page.fragment().unwrap();
    let origin = page.origin().ascii_serialization();
    let state = Arc::new(Mutex::new(
        State::new("abcdefghijk", 1, 2000, 0.25).unwrap(),
    ));
    let (alive, cancel) = tokio::sync::oneshot::channel();
    let player = super::Player {
        generation: 1,
        state: state.clone(),
        alive,
    };
    let (mut output, mut events) = mpsc::channel(16);
    let service = async {
        tokio::select! {
            _ = cancel => Ok(()),
            result = super::serve(listener, &access, &state, &mut output) => result,
        }
    };
    let browser = async {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        for path in ["/", "/player.js"] {
            let response = client.get(page.join(path).unwrap()).send().await.unwrap();
            assert!(response.status().is_success());
            assert_eq!(response.headers()["Cache-Control"], "no-store");
            let body = response.text().await.unwrap();
            assert!(!body.contains(key));
            assert!(!body.is_empty());
        }
        let watch = client
            .post(page.join("/watch").unwrap())
            .header("Origin", &origin)
            .header("Content-Type", "application/json")
            .header("X-Nightingale", key)
            .body("{}")
            .send()
            .await
            .unwrap();
        assert!(watch.status().is_success());
        assert_eq!(watch.content_length(), None);
        for (generation, event) in [(0, "init"), (1, "ready"), (1, "playing"), (1, "closed")] {
            if event == "closed" && cancel_while_playing {
                break;
            }
            let body = json!({"event":event, "generation":generation, "duration":6789});
            let response = client
                .post(page.join("/sync").unwrap())
                .header("Origin", &origin)
                .header("Content-Type", "application/json")
                .header("X-Nightingale", key)
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            assert!(response.status().is_success());
            let value: Value = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
            assert_eq!(value["id"], "abcdefghijk");
            assert_eq!(value["generation"], 1);
            assert_eq!(
                value["commands"].as_array().unwrap().is_empty(),
                event != "ready"
            );
        }
        let mut body = Box::pin(watch.text());
        if cancel_while_playing {
            assert!(futures::poll!(&mut body).is_pending());
            drop(player);
        }
        let message = tokio::time::timeout(Duration::from_secs(1), body)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(message, ": open\n\n");
    };
    let (result, ()) = tokio::join!(service, browser);
    result.unwrap();
    drop(output);
    assert_eq!(
        events.next().await,
        Some((1, Event::Audio(PlaybackEvent::Started(6789))))
    );
    assert_eq!(events.next().await, Some((1, Event::Playing(true))));
}
