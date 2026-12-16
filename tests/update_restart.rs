#![cfg(feature = "desktop")]

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn replacement_confirms_its_version_and_waits_before_opening_the_library() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_Nightingale"))
        .arg("--after-update")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = child.stdout.take().unwrap();
    let expected = concat!("Nightingale/", env!("CARGO_PKG_VERSION"), "\n");
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut bytes = vec![0; expected.len()];
        output.read_exact(&mut bytes).unwrap();
        tx.send(bytes).unwrap();
    });
    let ready = rx.recv_timeout(Duration::from_secs(15));
    let running = child.try_wait().unwrap().is_none();
    if running {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    reader.join().unwrap();
    assert!(running);
    assert_eq!(ready.unwrap(), expected.as_bytes());
}
