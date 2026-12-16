use crate::storage::{Storage, write_json};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::sync::{Arc, LazyLock};
use tokio::sync::{Mutex, watch};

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
        }
    }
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
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let style: Style = serde_json::from_slice(bytes).ok()?;
    let valid = style.len() == RULES.fields.len()
        && RULES.fields.iter().all(|field| {
            style
                .get(&field.key)
                .is_some_and(|value| field.kind.valid(value))
        });
    valid.then_some(style)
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
    parse(&bytes)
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
