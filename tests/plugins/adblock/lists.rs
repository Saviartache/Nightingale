use super::{Duration, MAX_BYTES, fetch};
use crate::network::gzip::tests::{compressed, request};

async fn download(encoding: &str, body: &[u8]) -> Result<String, String> {
    request(encoding, body, async |client, url| {
        fetch(&client, url, Duration::from_secs(5)).await
    })
    .await
}

#[tokio::test]
async fn reading_missing_lists_leaves_the_profile_clean_until_the_first_save() {
    let temp = tempfile::tempdir().unwrap();
    let storage = crate::storage::Storage::at(temp.path().join("store")).unwrap();
    assert!(super::cached(&storage).await.unwrap().is_none());
    assert!(!storage.root.join("filters").exists());
    let path = storage.resolve("filters/easylist.txt").unwrap();
    super::save(&path, b"rules").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"rules");
}

#[tokio::test]
async fn compressed_and_identity_responses_produce_the_same_rules() {
    let list = format!(
        "[Adblock Plus 2.0]\n! {}\n||ads.example^\n",
        "x".repeat(1024)
    );
    let gzip = compressed(list.as_bytes());
    assert!(gzip.len() < 1024);
    assert_eq!(download("gzip", &gzip).await.unwrap(), list);
    for encoding in ["", "identity"] {
        assert_eq!(download(encoding, list.as_bytes()).await.unwrap(), list);
    }
}

#[tokio::test]
async fn rejects_incorrect_encoding_and_invalid_or_oversized_decoded_lists() {
    let mut list = b"[Adblock Plus 2.0]\n".to_vec();
    assert!(download("gzip", &compressed(&list)).await.is_err());
    list.resize(1024, b'x');
    assert!(download("gzip", &list).await.is_err());
    assert!(download("br", &list).await.is_err());
    list.resize(MAX_BYTES + 1, b'x');
    assert!(download("gzip", &compressed(&list)).await.is_err());
}
