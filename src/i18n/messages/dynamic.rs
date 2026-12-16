use crate::i18n::Language;

pub(super) fn english(value: &str) -> Option<String> {
    if let Some(detail) = value.strip_prefix("вход выполнен до перезапуска. ")
    {
        let error = super::english(detail).unwrap_or(detail);
        return Some(format!("signed in until restart. {error}"));
    }
    if let Some(action) = value.strip_suffix("» в настройках провайдеров") {
        let (verb, name) = action.split_once(" «")?;
        let verb = match verb {
            "Включите" => "Enable",
            "Войдите в" => "Sign in to",
            _ => return None,
        };
        let name = Language::En.provider(name);
        return Some(format!("{verb} {name} in provider settings"));
    }
    if let Some(id) = value.strip_prefix("Нет провайдера ") {
        return Some(format!("Provider {id} not found"));
    }
    if let Some(status) = value.strip_prefix("Сервер отклонил запрос ") {
        return Some(format!("The server rejected the request {status}"));
    }
    if let Some(reason) = value.strip_prefix("Системные медиаклавиши недоступны ")
    {
        return Some(format!("System media keys are unavailable {reason}"));
    }
    if let Some(code) = value.strip_prefix("YouTube отклонил запрос SABR (код ") {
        return Some(format!("YouTube rejected the SABR request (code {code}"));
    }
    counts(value).or_else(|| network(value))
}

fn counts(value: &str) -> Option<String> {
    if let Some(count) = value.strip_suffix(" байт") {
        let unit = if count == "1" { "byte" } else { "bytes" };
        return Some(format!("{count} {unit}"));
    }
    if let Some(count) = value.strip_prefix("Выберите от 1 до ") {
        let limit = count.strip_suffix(" треков")?;
        return Some(format!("Select 1 to {limit} tracks"));
    }
    if let Some(count) = value.strip_prefix("Показаны первые ") {
        let limit = count.strip_suffix(" треков. Уточните поиск")?;
        return Some(format!(
            "Showing the first {limit} tracks. Refine your search"
        ));
    }
    if let Some(count) = value.strip_prefix("Обработано файлов ") {
        let (processed, total) = count.split_once(" из ")?;
        return Some(format!("Files processed · {processed} of {total}"));
    }
    if let Some(count) = value.strip_prefix("Добавлено в плейлист ") {
        let (added, total) = count.split_once(" из ")?;
        return Some(format!("Added to playlist · {added} of {total}"));
    }
    None
}

fn network(value: &str) -> Option<String> {
    let lang = Language::En;
    if let Some(source) = value.strip_prefix("Не удалось подключиться к ") {
        return Some(format!("Couldn’t connect to {}", lang.provider(source)));
    }
    if let Some(source) = value.strip_prefix("Истекло время ожидания ответа ")
    {
        return Some(format!("Timed out waiting for {}", lang.provider(source)));
    }
    if let Some(source) = value.strip_prefix("Превышен допустимый размер ответа ")
    {
        return Some(format!(
            "The response from {} exceeds the size limit",
            lang.provider(source)
        ));
    }
    if let Some(source) = value.strip_prefix("Не удалось прочитать ответ ") {
        return Some(format!(
            "Couldn’t read the response from {}",
            lang.provider(source)
        ));
    }
    let source = value
        .strip_prefix("Ответ ")?
        .strip_suffix(" имеет неверную кодировку")?;
    Some(format!(
        "Invalid response encoding from {}",
        lang.provider(source)
    ))
}
