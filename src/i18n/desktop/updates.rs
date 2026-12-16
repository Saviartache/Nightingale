use crate::i18n::Language;
use crate::updater::Error;

impl Error {
    pub(crate) fn message(self, lang: Language) -> &'static str {
        match self {
            Self::Unsupported => lang.pick(
                "Для этой платформы нет обновлений",
                "Updates are unavailable on this platform",
            ),
            Self::Network => lang.pick(
                "Не удалось получить обновление с GitHub. Повторите позже",
                "Couldn’t reach GitHub for updates. Try again later",
            ),
            Self::Metadata => lang.pick(
                "В релизе нет подходящего файла с контрольной суммой",
                "The release has no matching file with a valid checksum",
            ),
            Self::Integrity => lang.pick(
                "Файл обновления не прошёл проверку. Установка отменена",
                "The update file failed verification. Installation cancelled",
            ),
            Self::Write => lang.pick(
                "Не удалось записать обновление. Проверьте место и права на папку плеера",
                "Couldn’t save the update. Check disk space and folder permissions",
            ),
            Self::Busy => lang.pick(
                "Другая копия Nightingale уже обновляется",
                "Another copy of Nightingale is updating",
            ),
            Self::Restart => lang.pick(
                "Не удалось запустить обновление. Сохранена прежняя версия",
                "Couldn’t launch the update. The previous version was kept",
            ),
            Self::Rollback => lang.pick(
                "Не удалось вернуть прежнюю версию. Скачайте Nightingale с GitHub",
                "Couldn’t restore the previous version. Download Nightingale from GitHub",
            ),
        }
    }
}
