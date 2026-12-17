use quick_xml::Reader;
use quick_xml::escape::resolve_html5_entity;
use quick_xml::events::{BytesStart, Event};

const MAX_BYTES: usize = 64 * 1024;
const MAX_LINES: usize = 1500;

pub(super) fn extract(html: &str) -> Option<String> {
    let mut text = String::new();
    let mut consumed = 0;
    for (index, _) in html.match_indices("data-lyrics-container").take(64) {
        if index < consumed {
            continue;
        }
        let start = html.ceil_char_boundary(index.saturating_sub(4096));
        let Some(offset) = html[start..index].rfind('<') else {
            continue;
        };
        let tag = start + offset;
        if !html[tag..].starts_with("<div") || html[tag..index].contains('>') {
            continue;
        }
        let mut reader = Reader::from_str(&html[tag..]);
        reader.config_mut().check_end_names = false;
        reader.config_mut().allow_dangling_amp = true;
        let Event::Start(open) = reader.read_event().ok()? else {
            continue;
        };
        if open
            .html_attributes()
            .with_checks(false)
            .flatten()
            .any(|a| a.key.as_ref() == b"data-lyrics-container" && a.value.as_ref() == b"true")
        {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            container(&mut reader, &mut text)?;
            consumed = tag + reader.buffer_position() as usize;
        }
    }
    let mut lyrics = String::with_capacity(text.len());
    for line in text.trim().lines() {
        if !lyrics.is_empty() && !lyrics.ends_with("\n\n") {
            lyrics.push('\n');
        }
        lyrics.push_str(line.trim());
    }
    (!lyrics.is_empty() && lyrics.lines().count() <= MAX_LINES).then_some(lyrics)
}

fn skip(tag: &BytesStart<'_>) -> bool {
    matches!(
        tag.name().as_ref(),
        b"script" | b"style" | b"button" | b"svg"
    ) || tag
        .html_attributes()
        .with_checks(false)
        .flatten()
        .any(|attr| match attr.key.as_ref() {
            b"data-exclude-from-selection" | b"aria-hidden" => attr.value.as_ref() == b"true",
            b"class" => attr.value.windows(12).any(|s| s == b"LyricsHeader"),
            _ => false,
        })
}

fn container(reader: &mut Reader<&[u8]>, text: &mut String) -> Option<()> {
    let mut depth = 1;
    while text.len() <= MAX_BYTES {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) if tag.name().as_ref() == b"br" => {
                text.push('\n');
            }
            Event::Start(tag) if skip(&tag) => {
                reader.read_to_end(tag.name()).ok()?;
            }
            Event::Start(tag) if tag.name().as_ref() == b"div" => depth += 1,
            Event::End(tag) if tag.name().as_ref() == b"div" => {
                depth -= 1;
                if depth == 0 {
                    return Some(());
                }
            }
            Event::Text(value) => {
                if value.len() > MAX_BYTES - text.len() {
                    return None;
                }
                text.extend(value.decode().ok()?.chars().filter(|c| !c.is_control()));
            }
            Event::GeneralRef(entity) => {
                if let Some(ch) = entity.resolve_char_ref().ok()? {
                    text.push(ch);
                } else {
                    let value = resolve_html5_entity(&entity.decode().ok()?)?;
                    text.push_str(if value == "\u{a0}" { " " } else { value });
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
    None
}
