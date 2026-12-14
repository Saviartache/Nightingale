use super::*;
use futures::{FutureExt, StreamExt};
use std::time::Instant;

fn paused(position: u64) -> Clock {
    Clock {
        position,
        playing: false,
        at: Instant::now(),
    }
}

#[tokio::test]
async fn paused_frames_wait_for_audio_and_discard_late_images() {
    let (clock, mut rx) = watch::channel(paused(100));
    let (mut output, mut received) = mpsc::channel(1);
    present(&mut rx, &mut output, 0, Vec::new()).await.unwrap();
    assert!(received.next().now_or_never().is_none());
    let pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    let mut frame = std::pin::pin!(present(&mut rx, &mut output, 200, pixels));
    assert!(frame.as_mut().now_or_never().is_none());
    clock.send_replace(paused(200));
    frame.await.unwrap();
    assert!(matches!(received.next().await, Some(Handle::Rgba { .. })));
}

#[cfg(feature = "desktop-test")]
#[tokio::test]
async fn decoder_reads_fragmented_h264_with_seek_or_reports_missing_ffmpeg() {
    let program = match executable() {
        Ok(path) => path,
        Err(reason) => {
            assert!(std::env::var_os("NIGHTINGALE_FFMPEG").is_none(), "{reason}");
            assert!(reason.contains("FFmpeg"));
            return;
        }
    };
    let fixture = Command::new(&program)
        .args(["-v", "error", "-f", "lavfi", "-i", "color=red:s=64x36:r=24"])
        .args([
            "-frames:v",
            "6",
            "-c:v",
            "libx264",
            "-movflags",
            "frag_keyframe+empty_moov",
        ])
        .args(["-f", "mp4", "pipe:1"])
        .output()
        .await
        .unwrap();
    assert!(fixture.status.success());
    let mut decoder = open(program, 125).unwrap();
    let mut input = decoder.stdin.take().unwrap();
    input.write_all(&fixture.stdout).await.unwrap();
    drop(input);
    let (clock, rx) = watch::channel(paused(125));
    let (out, mut frames_rx) = mpsc::channel(1);
    let stdout = decoder.stdout.take().unwrap();
    let feed = frames(stdout, 125, rx, out);
    let check = async {
        for ms in [125, 166, 208] {
            clock.send_replace(paused(ms));
            let Some(Handle::Rgba { pixels, .. }) = frames_rx.next().await else {
                panic!("expected a decoded video frame");
            };
            assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
            assert!(pixels[0] > 220 && pixels[1] < 30 && pixels[2] < 30);
        }
        assert!(frames_rx.next().await.is_none());
    };
    let (result, ()) = timeout(Duration::from_secs(8), async { tokio::join!(feed, check) })
        .await
        .unwrap();
    result.unwrap();
    assert!(decoder.wait().await.unwrap().success());
}
