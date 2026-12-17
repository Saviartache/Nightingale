use super::En;
use std::path::Path;

#[test]
fn application_and_provider_messages_have_english_translations() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut missing = Vec::new();
    check(&root.join("src"), &mut missing);
    check(&root.join("android/native/src"), &mut missing);
    assert!(missing.is_empty(), "Missing translations: {missing:#?}");
}

fn check(dir: &Path, missing: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() && entry.file_name() != "i18n" {
            check(&path, missing);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                if line.trim_start().starts_with("//") || line.contains("lang.pick(") {
                    continue;
                }
                for literal in line.split('"').skip(1).step_by(2) {
                    // Track metadata tags are matched in both languages in every locale.
                    if (path.ends_with("lyrics/matching.rs") || path.ends_with("artists/title.rs"))
                        && matches!(
                            literal,
                            "клип"
                                | "текст песни"
                                | "официальн"
                                | "ремастер"
                                | "перевод"
                                | "ремикс"
                                | "версия"
                        )
                    {
                        continue;
                    }
                    if !covered(literal) {
                        missing.push(format!("{}: {literal}", path.display()));
                    }
                }
            }
        }
    }
}

fn covered(literal: &str) -> bool {
    let cyrillic = |c| matches!(c, 'А'..='я' | 'ё' | 'Ё');
    if !literal.contains(cyrillic) {
        return true;
    }
    // Search terms, artist separators, quality units and the original metadata for a link.
    if matches!(
        literal,
        "хиты" | " и " | " И " | "неизвестный исполнитель" | "Яндекс Музыка · {id}"
    ) {
        return true;
    }
    if literal.contains("кбит/с") || literal.ends_with("Гц") {
        let sample = literal
            .replace("{kbps}", "128")
            .replace("{hz}", "44100")
            .replace("{rate}", "128")
            .replace("{v}", "128")
            .replace("{}", "128");
        return matches!(literal, "Гц" | "кбит/с")
            || !En.quality(&sample).to_string().contains(cyrillic);
    }
    if matches!(literal, "Включите" | "Войдите в") {
        return !En
            .message(&format!("{literal} «Hitmo» в настройках провайдеров"))
            .contains(cyrillic);
    }
    let sample = literal.replace("{action}", "Войдите в");
    !En.message(&sample).contains(cyrillic)
}
