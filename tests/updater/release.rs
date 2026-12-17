use super::*;
use serde_json::json;

const HASH: &str = "sha256:e062e698daf3fd30a7a4d9110493895046317606071ef720bc8baa6655cf8044";

fn release() -> serde_json::Value {
    json!({
        "tag_name": "v0.10.0",
        "draft": false,
        "prerelease": false,
        "assets": [
            {"name": "other", "state": "uploaded", "size": 1, "digest": null},
            {"name": "Nightingale.exe", "state": "uploaded", "size": 42, "digest": HASH}
        ]
    })
}

fn check(value: serde_json::Value) -> Result<Option<Release>, Error> {
    parse(
        &serde_json::to_vec(&value).unwrap(),
        "0.9.9",
        "Nightingale.exe",
    )
}

impl Release {
    pub(crate) fn fixture() -> Self {
        check(release()).unwrap().unwrap()
    }
}

#[test]
fn only_newer_stable_versions_are_offered_in_numeric_order() {
    let update = check(release()).unwrap().unwrap();
    assert_eq!(update.version, "0.10.0");
    assert_eq!(update.size, 42);
    assert_eq!(
        update.url,
        "https://github.com/Saviartache/Nightingale/releases/download/v0.10.0/Nightingale.exe"
    );
    for tag in ["v0.9.9", "v0.8.11"] {
        let mut data = release();
        data["tag_name"] = json!(tag);
        assert!(check(data).unwrap().is_none());
    }
    for flag in ["draft", "prerelease"] {
        let mut data = release();
        data[flag] = json!(true);
        assert!(check(data).unwrap().is_none());
    }
}

#[test]
fn rejects_malformed_versions_and_ambiguous_or_unverified_assets() {
    for tag in [
        "1.0.0",
        "v1.0",
        "v01.0.0",
        "v+1.0.0",
        "v1.0.0-rc",
        "v1.0.0/../x",
        "v18446744073709551616.0.0",
    ] {
        let mut data = release();
        data["tag_name"] = json!(tag);
        assert!(check(data).is_err(), "{tag}");
    }
    for (field, invalid) in [
        ("digest", json!(null)),
        ("digest", json!("sha256:abc")),
        ("digest", json!(HASH.replace('e', "z"))),
        ("digest", json!(HASH.replace("sha256", "md5"))),
        ("size", json!(0)),
        ("size", json!(MAX_BINARY + 1)),
        ("state", json!("open")),
        ("name", json!("Nightingale.exe.zip")),
    ] {
        let mut data = release();
        data["assets"][1][field] = invalid;
        assert!(check(data).is_err(), "{field}");
    }
    let mut data = release();
    data["assets"][0] = data["assets"][1].clone();
    assert!(check(data).is_err());
}

#[test]
fn platform_names_match_the_release_workflow() {
    let workflow = include_str!("../../.github/workflows/desktop.yml");
    for (os, arch, name) in [
        ("windows", "x86_64", "Nightingale.exe"),
        ("linux", "x86_64", "Nightingale-linux-x64.tar.gz"),
        ("macos", "aarch64", "Nightingale-macos-arm64.zip"),
    ] {
        assert_eq!(package(os, arch), Ok(name));
        assert!(workflow.contains(&format!("file: {name} ")));
    }
    assert_eq!(package("linux", "aarch64"), Err(Error::Unsupported));
    assert_eq!(package("macos", "x86_64"), Err(Error::Unsupported));
    assert!(!workflow.contains("macos-x64"));
}
