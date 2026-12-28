use crate::network::{BodyError, read_body};
use reqwest::Response;

#[cfg(any(
    feature = "desktop",
    feature = "soundcloud",
    feature = "yandex",
    feature = "zaycev"
))]
pub(crate) async fn fetch(
    request: reqwest::RequestBuilder,
    service: &str,
    limit: usize,
) -> Result<String, String> {
    let receive = async {
        let response = crate::network::get(request)
            .await
            .map_err(|_| format!("Не удалось подключиться к {service}"))?;
        body(response, service, limit).await
    };
    tokio::time::timeout(std::time::Duration::from_secs(18), receive)
        .await
        .map_err(|_| format!("Истекло время ожидания ответа {service}"))?
}

pub(super) async fn body(
    response: Response,
    service: &str,
    limit: usize,
) -> Result<String, String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{service} · HTTP {status}"));
    }
    let data = read_body(response, limit)
        .await
        .map_err(|error| match error {
            BodyError::TooLarge => format!("Превышен допустимый размер ответа {service}"),
            BodyError::Transport(_) => format!("Не удалось прочитать ответ {service}"),
        })?;
    String::from_utf8(data).map_err(|_| format!("Ответ {service} имеет неверную кодировку"))
}

pub(crate) async fn open(url: reqwest::Url) -> Result<(), String> {
    if super::registry::parse_url(url.as_str()).is_none() {
        return Err("Недопустимый адрес сервиса".into());
    }
    tokio::task::spawn_blocking(move || open::that_detached(url.as_str()))
        .await
        .map_err(|_| "Сбой запуска браузера")?
        .map_err(|_| "Не удалось открыть системный браузер".into())
}
