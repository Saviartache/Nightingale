use super::*;
use std::fs;

fn isolated() -> (tempfile::TempDir, AccountGrant) {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let grant = AccountGrant::testing(&storage, "yandex");
    (temp, grant)
}

fn example() -> Zeroizing<Vec<u8>> {
    Zeroizing::new(b"example-value-for-storage-regression".to_vec())
}

#[tokio::test]
async fn only_authenticated_ciphertext_is_written_and_the_key_is_separate() {
    let (_temp, grant) = isolated();
    let storage = &grant.storage;
    let file = storage.resolve(FILE).unwrap();
    assert!(available(storage).unwrap().is_empty());
    assert!(!file.exists());
    grant.save(example()).await.unwrap();
    let first = fs::read(&file).unwrap();
    let raw = example();
    assert!(!first.windows(raw.len()).any(|s| s == raw.as_slice()));
    let key = grant.test_key.as_ref().unwrap();
    assert!(!first.windows(32).any(|s| s == key.as_slice()));
    assert_eq!(available(storage).unwrap(), ["yandex"]);
    assert_eq!(grant.load().await.unwrap(), example());
    let nonce = || {
        Connection::open(&file)
            .unwrap()
            .query_row("SELECT nonce FROM accounts", [], |row| {
                row.get::<_, Vec<u8>>(0)
            })
            .unwrap()
    };
    let before = nonce();
    grant.save(example()).await.unwrap();
    assert_ne!(before, nonce());
    assert_eq!(grant.load().await.unwrap(), example());
    let mut other = grant.clone();
    other.provider = "spotify";
    Connection::open(file)
        .unwrap()
        .execute("UPDATE accounts SET provider='spotify'", [])
        .unwrap();
    assert!(other.load().await.is_err());
}

#[tokio::test]
async fn corrupted_or_oversized_session_is_rejected_without_leaking_its_contents() {
    let (_temp, grant) = isolated();
    assert!(grant.save(Zeroizing::new(vec![])).await.is_err());
    assert!(
        grant
            .save(Zeroizing::new(vec![1; MAX_BYTES + 1]))
            .await
            .is_err()
    );
    grant.save(example()).await.unwrap();
    let different = AccountGrant::testing(&grant.storage, "yandex");
    assert!(different.load().await.is_err());
    let db = Connection::open(grant.storage.resolve(FILE).unwrap()).unwrap();
    db.execute("UPDATE accounts SET ciphertext=zeroblob(48)", [])
        .unwrap();
    assert_eq!(grant.load().await.unwrap_err(), UNREADABLE);
}

#[tokio::test]
async fn logout_cannot_be_undone_by_an_inflight_save_or_delete_a_new_login() {
    let (_temp, mut slot) = isolated();
    let session = slot.renew();
    session.save(example()).await.unwrap();
    let logout = slot.renew();
    logout.erase().await.unwrap();
    assert!(available(&slot.storage).unwrap().is_empty());
    assert!(session.save(example()).await.is_err());
    let current = slot.renew();
    current.save(example()).await.unwrap();
    assert!(logout.erase().await.is_err());
    assert_eq!(current.load().await.unwrap(), example());
}
