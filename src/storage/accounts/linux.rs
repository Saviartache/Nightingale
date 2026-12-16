use super::{LOCKED, SERVICE, Zeroizing};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn start(name: &str, write: bool) -> Result<Child, String> {
    let mut command = Command::new("/usr/bin/secret-tool");
    if write {
        command
            .args(["store", "--label=Nightingale"])
            .stdin(Stdio::piped());
    } else {
        command.arg("lookup").stdin(Stdio::null());
    }
    command
        .args(["application", SERVICE, "profile", name])
        .stderr(Stdio::null())
        .stdout(if write { Stdio::null() } else { Stdio::piped() })
        .spawn()
        .map_err(|_| "Для сохранения входа нужен Secret Service и secret-tool".into())
}

fn wait(child: &mut Child) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return status.success().then_some(()).ok_or_else(|| LOCKED.into()),
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(LOCKED.into())
}

pub(super) fn store(name: &str, key: &str) -> Result<(), String> {
    let mut child = start(name, true)?;
    let written = child
        .stdin
        .take()
        .ok_or(LOCKED)
        .and_then(|mut pipe| pipe.write_all(key.as_bytes()).map_err(|_| LOCKED));
    wait(&mut child)?;
    written.map_err(Into::into)
}

pub(super) fn read(name: &str) -> Result<Zeroizing<String>, String> {
    let mut child = start(name, false)?;
    wait(&mut child)?;
    let mut result = Zeroizing::new(String::with_capacity(66));
    child
        .stdout
        .take()
        .ok_or(LOCKED)?
        .take(66)
        .read_to_string(&mut result)
        .map_err(|_| LOCKED)?;
    Ok(result)
}
