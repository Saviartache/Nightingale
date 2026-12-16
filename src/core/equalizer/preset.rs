use super::{Curve, FREQUENCIES};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    #[default]
    Flat,
    Custom,
    Rock,
    Metal,
    Pop,
    Indie,
    Electronic,
    Dance,
    HipHop,
    Rnb,
    Jazz,
    Classical,
    Acoustic,
    Vocal,
    Bass,
    Speech,
}

impl std::fmt::Display for Preset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Flat => "Нейтральный",
            Self::Custom => "Свой",
            Self::Rock => "Рок",
            Self::Metal => "Метал",
            Self::Pop => "Поп",
            Self::Indie => "Инди",
            Self::Electronic => "Электроника",
            Self::Dance => "Танцевальная",
            Self::HipHop => "Хип-хоп",
            Self::Rnb => "R&B",
            Self::Jazz => "Джаз",
            Self::Classical => "Классика",
            Self::Acoustic => "Акустика",
            Self::Vocal => "Вокал",
            Self::Bass => "Усиление баса",
            Self::Speech => "Речь и подкасты",
        })
    }
}

impl Preset {
    pub const ALL: [Self; 16] = [
        Self::Flat,
        Self::Custom,
        Self::Rock,
        Self::Metal,
        Self::Pop,
        Self::Indie,
        Self::Electronic,
        Self::Dance,
        Self::HipHop,
        Self::Rnb,
        Self::Jazz,
        Self::Classical,
        Self::Acoustic,
        Self::Vocal,
        Self::Bass,
        Self::Speech,
    ];

    pub(super) fn curve(self, custom: Curve) -> Curve {
        let gains = match self {
            Self::Flat => [0; FREQUENCIES.len()],
            Self::Custom => return custom,
            Self::Rock => [2, 4, 3, 0, -2, -1, 2, 3, 2, 1],
            Self::Metal => [2, 3, 1, -2, -3, 0, 3, 4, 1, 0],
            Self::Pop => [0, 2, 2, -1, 0, 2, 3, 2, 1, 2],
            Self::Indie => [-1, 1, 2, 1, 0, 1, 2, 1, 2, 0],
            Self::Electronic => [4, 4, 1, -2, -1, 0, 1, 2, 3, 3],
            Self::Dance => [2, 5, 3, -1, -2, 0, 1, 3, 3, 1],
            Self::HipHop => [5, 5, 2, 0, -2, 0, 2, 1, 2, 0],
            Self::Rnb => [3, 3, 2, 1, -1, 1, 2, 0, 1, 1],
            Self::Jazz => [0, 2, 2, 1, 0, 1, 1, 0, 2, 2],
            Self::Classical => [1, 1, 0, 0, -1, 0, 1, 1, 1, 2],
            Self::Acoustic => [-2, 0, 1, 2, 1, 0, 2, 2, 1, 1],
            Self::Vocal => [-3, -2, -1, 0, 1, 2, 3, 2, 0, -1],
            Self::Bass => [6, 5, 3, 1, 0, 0, 0, 0, 0, 0],
            Self::Speech => [-8, -6, -3, -1, 0, 2, 3, 2, -1, -4],
        };
        Curve {
            gains,
            preamp: None,
        }
    }
}
