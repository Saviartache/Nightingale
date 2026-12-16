use crate::storage::{Storage, write_json};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::sync::{Arc, LazyLock};
use tokio::sync::{Mutex, watch};

#[cfg(test)]
#[path = "../../../tests/app/obs/style.rs"]
mod tests;

pub(super) const SCHEMA: &str = include_str!("../../../assets/obs/schema.json");
// Two 32 KiB text fields, including worst-case JSON escaping, and the control values.
pub(super) const MAX_BYTES: usize = 512 * 1024;
const FILE: &str = "obs.json";
pub(super) type Style = Map<String, Value>;
// A blocking write can outlive a disconnected browser or a listener restart.
static FILE_ACCESS: Mutex<()> = Mutex::const_new(());

#[derive(Deserialize)]
struct Schema {
    fields: Vec<Field>,
}

#[derive(Deserialize)]
struct Field {
    key: String,
    default: Value,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
enum Kind {
    Boolean,
    Number {
        min: i64,
        max: i64,
        step: Option<i64>,
    },
    Select {
        options: Vec<String>,
    },
    Color,
    Text {
        max_length: usize,
    },
    Transforms,
}

impl Kind {
    fn valid(&self, value: &Value) -> bool {
        match self {
            Self::Boolean => value.is_boolean(),
            Self::Number { min, max, step } => value
                .as_i64()
                .is_some_and(|n| (*min..=*max).contains(&n) && (n - min) % step.unwrap_or(1) == 0),
            Self::Select { options } => value
                .as_str()
                .is_some_and(|s| options.iter().any(|option| option == s)),
            Self::Color => value.as_str().is_some_and(|s| {
                s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
            }),
            Self::Text { max_length } => value
                .as_str()
                .is_some_and(|s| s.encode_utf16().count() <= *max_length && !s.contains('\0')),
            Self::Transforms => value.as_object().is_some_and(|nodes| {
                nodes.len() <= 256 && nodes.iter().all(|(id, values)| valid_transform(id, values))
            }),
        }
    }
}

fn valid_transform(id: &str, values: &Value) -> bool {
    let Some([x, y, sx, sy]) = values.as_array().map(Vec::as_slice) else {
        return false;
    };
    (1..=16).contains(&id.len())
        && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && [x, y]
            .iter()
            .all(|v| v.as_i64().is_some_and(|n| (-7680..=7680).contains(&n)))
        && [sx, sy]
            .iter()
            .all(|v| v.as_i64().is_some_and(|n| (5..=1000).contains(&n)))
}

static RULES: LazyLock<Schema> =
    LazyLock::new(|| serde_json::from_str(SCHEMA).expect("embedded OBS style schema"));

pub(super) fn defaults() -> Style {
    RULES
        .fields
        .iter()
        .map(|field| (field.key.clone(), field.default.clone()))
        .collect()
}

pub(super) fn parse(bytes: &[u8]) -> Option<Style> {
    decode(bytes, false)
}

fn decode(bytes: &[u8], from_disk: bool) -> Option<Style> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut style: Style = serde_json::from_slice(bytes).ok()?;
    if from_disk && !style.contains_key("htmlTransforms") {
        restore_legacy_layout(&mut style)?;
    }
    let valid = style.len() == RULES.fields.len()
        && RULES.fields.iter().all(|field| {
            style
                .get(&field.key)
                .is_some_and(|value| field.kind.valid(value))
        });
    valid.then_some(style)
}

fn restore_legacy_layout(style: &mut Style) -> Option<()> {
    for field in &RULES.fields {
        let value = match field.key.as_str() {
            "durationX" => style.get("timeX")?,
            "durationY" => style.get("timeY")?,
            "htmlTransforms" => &field.default,
            key if key.ends_with("ScaleX") || key.ends_with("ScaleY") => &field.default,
            _ => continue,
        };
        // A legacy file contains none of the new controls. Never overwrite partial values.
        if style.insert(field.key.clone(), value.clone()).is_some() {
            return None;
        }
    }
    Some(())
}

fn read(storage: &Storage) -> Option<Style> {
    let file = match File::open(storage.resolve(FILE).ok()?) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Some(defaults()),
        Err(_) => return None,
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    decode(&bytes, true)
}

pub(super) struct Styles {
    storage: Storage,
    current: watch::Sender<Arc<Style>>,
}

impl Styles {
    pub(super) async fn load(storage: Storage) -> (Self, bool) {
        let source = storage.clone();
        let guard = FILE_ACCESS.lock().await;
        let saved = tokio::task::spawn_blocking(move || {
            let _guard = guard;
            read(&source)
        })
        .await
        .ok()
        .flatten();
        let failed = saved.is_none();
        let current = watch::Sender::new(Arc::new(saved.unwrap_or_else(defaults)));
        (Self { storage, current }, failed)
    }

    pub(super) fn subscribe(&self) -> watch::Receiver<Arc<Style>> {
        self.current.subscribe()
    }

    pub(super) async fn save(&self, style: Style) -> Result<(), ()> {
        let guard = FILE_ACCESS.lock().await;
        let storage = self.storage.clone();
        let current = self.current.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let path = storage.resolve(FILE).map_err(|_| ())?;
            write_json(&path, &style).map_err(|_| ())?;
            current.send_replace(Arc::new(style));
            Ok(())
        })
        .await
        .map_err(|_| ())?
    }
}
