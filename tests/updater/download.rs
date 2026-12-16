use super::*;
use std::fs;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

#[test]
fn only_signed_github_asset_hosts_are_allowed() {
    let host = "release-assets.githubusercontent.com";
    assert!(asset_redirect(&format!("https://{host}/release?signature=value")).is_ok());
    for location in [
        format!("http://{host}/file"),
        format!("https://{host}.example.org/file"),
        format!("https://{host}@example.org/file"),
        format!("https://user@{host}/file"),
        format!("https://{host}:444/file"),
        "https://127.0.0.1/file".into(),
        "/relative".into(),
    ] {
        assert!(asset_redirect(&location).is_err());
    }
}

async fn serve(body: &'static [u8]) -> String {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/file", socket.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = socket.accept().await.unwrap();
        let mut input = [0; 1024];
        assert_ne!(stream.read(&mut input).await.unwrap(), 0);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        stream.write_all(body).await.unwrap();
    });
    url
}

async fn fixture(bytes: &'static [u8], target: PathBuf) -> Result<Prepared, Error> {
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let update = Release {
        url: serve(bytes).await,
        size: 3,
        digest: Sha256::digest(b"new").into(),
        ..Release::fixture()
    };
    stage(&client, &update, target).await
}

#[tokio::test]
async fn corrupted_short_and_oversized_downloads_leave_the_old_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("player");
    fs::write(&target, b"old").unwrap();
    for bytes in [b"bad".as_slice(), b"ne", b"new!"] {
        let result = fixture(bytes, target.clone()).await;
        assert!(matches!(result, Err(Error::Integrity)));
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}

#[tokio::test]
async fn staging_is_exclusive_and_cancelling_cleans_up_without_installing() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("player");
    fs::write(&target, b"old").unwrap();
    let staged = fixture(b"new", target.clone()).await.unwrap();
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    let second = Prepared::create(target.clone(), "1.0.0".into());
    assert!(matches!(second, Err(Error::Busy)));
    drop(staged);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    assert_eq!(fs::read(&target).unwrap(), b"old");
}

impl Prepared {
    pub(crate) async fn fixture(target: PathBuf) -> Self {
        fs::write(&target, b"old").unwrap();
        fixture(b"new", target).await.unwrap()
    }
}
