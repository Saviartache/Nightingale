use reqwest::Response;

#[cfg(any(
    feature = "archive",
    feature = "audius",
    feature = "services",
    feature = "soundcloud",
    feature = "yandex",
    feature = "zaycev"
))]
pub(super) async fn fetch(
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
    mut response: Response,
    service: &str,
    limit: usize,
) -> Result<String, String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{service} · HTTP {status}"));
    }
    let too_large = || format!("Превышен допустимый размер ответа {service}");
    let expected = response.content_length().unwrap_or_default();
    if expected > limit as u64 {
        return Err(too_large());
    }
    let mut data = Vec::with_capacity(expected as usize);
    while let Some(bytes) = response
        .chunk()
        .await
        .map_err(|_| format!("Не удалось прочитать ответ {service}"))?
    {
        if bytes.len() > limit - data.len() {
            return Err(too_large());
        }
        data.extend_from_slice(&bytes);
    }
    String::from_utf8(data).map_err(|_| format!("Ответ {service} имеет неверную кодировку"))
}

#[cfg(any(
    feature = "archive",
    feature = "audius",
    feature = "soundcloud",
    feature = "spotify",
    feature = "yandex",
    feature = "zaycev"
))]
pub(super) async fn open(url: reqwest::Url) -> Result<(), String> {
    if super::registry::parse_url(url.as_str()).is_none() {
        return Err("Недопустимый адрес сервиса".into());
    }
    tokio::task::spawn_blocking(move || open::that_detached(url.as_str()))
        .await
        .map_err(|_| "Сбой запуска браузера")?
        .map_err(|_| "Не удалось открыть системный браузер".into())
}
