use crate::core::Track;
use crate::downloads::Download;
use crate::i18n::Language;
use crate::plugins::providers::ProviderRegistry;

pub(super) const MAX_TRACKS: usize = 512;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Quality {
    format: String,
    quality: String,
}

impl Quality {
    fn matches(&self, source: &Download) -> bool {
        self.format == source.track.format && self.quality == source.track.quality
    }

    pub(super) fn label(&self, lang: Language) -> String {
        let format = self.format.to_uppercase();
        if self.quality.is_empty() {
            format!("{format} · {}", lang.original())
        } else {
            format!("{format} · {}", lang.quality(&self.quality))
        }
    }
}

pub struct Selection {
    items: Vec<Vec<Download>>,
    pub(super) common: Vec<Quality>,
}

impl Selection {
    pub(super) async fn resolve(
        providers: ProviderRegistry,
        tracks: Vec<Track>,
    ) -> Result<Self, String> {
        if tracks.is_empty() || tracks.len() > MAX_TRACKS {
            return Err(format!("Выберите от 1 до {MAX_TRACKS} треков"));
        }
        let group = tracks.len() > 1;
        let mut items = Vec::with_capacity(tracks.len());
        for track in tracks {
            let provider = providers.get(&track.provider)?;
            let caps = provider.capabilities();
            if !caps.download {
                return Err("Провайдер не разрешает скачивание".into());
            }
            let mut bookmark = provider.bookmark(&track);
            if caps.temporary_urls
                && bookmark
                    .artwork
                    .as_ref()
                    .is_some_and(|s| s.starts_with("https://"))
            {
                bookmark.artwork = None;
            }
            if group && caps.temporary_urls {
                bookmark.format.clear();
                bookmark.quality.clear();
                items.push(vec![Download::temporary(bookmark)?]);
                continue;
            }
            let sources = Download::sources(provider, track).await?;
            let mut variants = Vec::with_capacity(sources.len());
            for source in sources {
                let mut selected = bookmark.clone();
                selected.format = source.format;
                selected.quality = source.quality;
                variants.push(if caps.temporary_urls {
                    Download::temporary(selected)?
                } else {
                    Download::new(selected, &source.download.ok_or("Загрузка недоступна")?)?
                });
            }
            items.push(variants);
        }
        Ok(Self::new(items))
    }

    fn new(items: Vec<Vec<Download>>) -> Self {
        let mut common = Vec::new();
        for source in &items[0] {
            if source.track.format.is_empty() {
                continue;
            }
            let option = Quality {
                format: source.track.format.clone(),
                quality: source.track.quality.clone(),
            };
            if !common.contains(&option)
                && items[1..]
                    .iter()
                    .all(|sources| sources.iter().any(|s| option.matches(s)))
            {
                common.push(option);
            }
        }
        Self { items, common }
    }

    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) fn batch(&self, index: Option<usize>) -> Result<Vec<Download>, String> {
        let profile = index
            .map(|i| self.common.get(i).ok_or("Недоступное качество"))
            .transpose()?;
        self.items
            .iter()
            .map(|sources| {
                sources
                    .iter()
                    .find(|s| profile.is_none_or(|p| p.matches(s)))
                    .cloned()
                    .ok_or_else(|| "Нет подходящего формата".to_owned())
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../../tests/downloads/quality.rs"]
mod tests;
