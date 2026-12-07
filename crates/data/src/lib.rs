//! Данные о лодках: ТТХ из источников, ни одной строки геометрии.
//!
//! Правило проекта: число попадает сюда только вместе со ссылкой в `sources`.
//! Всё, что «примерно так», помечается `provisional: true` и в игру не идёт.
//! Так «LEGO-лодки» из прототипа не вернутся: обводы берутся из чертежа и
//! Blender, а не из чисел в этом файле.

use serde::{Deserialize, Serialize};

pub mod sections;

/// Полное описание лодки.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoatSpec {
    /// Машинный идентификатор: `holland_vi`, `u1_1906`.
    pub id: String,
    /// Название в оригинале.
    pub name: String,
    /// Название по-русски (как в справочниках).
    pub name_ru: String,
    /// Класс/тип.
    pub class: String,
    /// Год закладки.
    pub laid_down: u32,
    /// Числа не сверены с первоисточником: такую лодку нельзя ставить в игру.
    #[serde(default)]
    pub provisional: bool,
    /// Корпус и водоизмещение.
    pub hull: HullSpec,
    /// Цистерны главного балласта и дифферентные.
    #[serde(default)]
    pub ballast: BallastSpec,
    /// Ход и дальность.
    #[serde(default)]
    pub propulsion: PropulsionSpec,
    /// Файлы сцены, снятые с чертежа в Blender.
    #[serde(default)]
    pub scenes: Scenes,
    /// Ссылки на источники. Пустой список — повод не пускать лодку в игру.
    #[serde(default)]
    pub sources: Vec<String>,
}

/// Обводы, водоизмещение, глубина.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HullSpec {
    /// Длина по корпусу, м.
    pub length_m: f32,
    /// Ширина наибольшая, м.
    pub beam_m: f32,
    /// Высота корпуса (киль — верх прочного корпуса), м.
    pub hull_height_m: f32,
    /// Осадка в надводном положении, м.
    pub draft_surface_m: f32,
    /// Водоизмещение в надводном положении, т.
    pub displacement_surface_t: f32,
    /// Водоизмещение в подводном положении, т.
    pub displacement_submerged_t: f32,
    /// Рабочая глубина погружения, м.
    pub test_depth_m: f32,
    /// Предельная (расчётная) глубина, м.
    pub crush_depth_m: f32,
}

/// Балласт: без него лодка не ныряет, а падает.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BallastSpec {
    /// Объём цистерн главного балласта, м³.
    pub main_tanks_m3: f32,
    /// Суммарный объём дифферентных цистерн, м³.
    pub trim_tanks_m3: f32,
    /// Время заполнения главного балласта, с.
    pub flood_time_s: f32,
    /// Время продувания главного балласта, с.
    pub blow_time_s: f32,
}

impl Default for BallastSpec {
    fn default() -> Self {
        Self {
            main_tanks_m3: 0.0,
            trim_tanks_m3: 0.0,
            flood_time_s: 20.0,
            blow_time_s: 20.0,
        }
    }
}

/// Ход и дальность.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropulsionSpec {
    /// Скорость в надводном положении, узлы.
    pub speed_surface_kn: f32,
    /// Скорость под водой, узлы.
    pub speed_submerged_kn: f32,
    /// Дальность в надводном положении, мили.
    pub range_surface_nm: f32,
    /// Дальность под водой, мили.
    pub range_submerged_nm: f32,
}

/// Файлы сцены. Путь — относительно корня `assets/`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scenes {
    /// Внешний корпус (`.glb` из Blender).
    pub exterior_glb: Option<String>,
    /// Интерьер: отсеки, механизмы, приборы.
    pub interior_glb: Option<String>,
    /// Таблица сечений, снятая `tools_hull` с внешнего корпуса.
    pub sections_ron: Option<String>,
}

impl BoatSpec {
    /// Разобрать RON-файл лодки.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    /// Сериализовать обратно в RON (для правок инструментами).
    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    /// Полное водоизмещение под водой в кубометрах — то, что должно совпасть
    /// с объёмом корпуса, посчитанным по сечениям.
    pub fn submerged_volume_m3(&self) -> f32 {
        self.hull.displacement_submerged_t * 1000.0 / 1025.0
    }

    /// Проверка физической непротиворечивости.
    ///
    /// Возвращает список замечаний; пустой список — данные годятся.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let h = &self.hull;

        if self.id.trim().is_empty() {
            issues.push("ошибка: пустой id".to_owned());
        }
        if h.length_m <= 0.0 || h.beam_m <= 0.0 || h.hull_height_m <= 0.0 {
            issues.push("ошибка: размерения корпуса должны быть положительными".to_owned());
        }
        if h.beam_m >= h.length_m {
            issues.push(format!(
                "ошибка: ширина {:.1} м не меньше длины {:.1} м",
                h.beam_m, h.length_m
            ));
        }
        if h.displacement_submerged_t <= h.displacement_surface_t {
            issues.push(format!(
                "ошибка: подводное водоизмещение {:.1} т не больше надводного {:.1} т",
                h.displacement_submerged_t, h.displacement_surface_t
            ));
        }
        if h.test_depth_m > h.crush_depth_m {
            issues.push(format!(
                "ошибка: рабочая глубина {:.0} м больше предельной {:.0} м",
                h.test_depth_m, h.crush_depth_m
            ));
        }
        if h.draft_surface_m >= h.hull_height_m {
            issues.push(format!(
                "ошибка: осадка {:.1} м не меньше высоты корпуса {:.1} м",
                h.draft_surface_m, h.hull_height_m
            ));
        }
        if self.ballast.main_tanks_m3 + self.ballast.trim_tanks_m3 <= 0.0 {
            issues.push("предупреждение: нет цистерн — лодка не сможет погружаться".to_owned());
        }
        if self.sources.is_empty() && !self.provisional {
            issues.push("ошибка: нет источников, а лодка не помечена provisional".to_owned());
        }
        if self.scenes.sections_ron.is_none() && !self.provisional {
            issues.push("ошибка: нет таблицы сечений — плавучесть считать не по чему".to_owned());
        }

        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLLAND: &str = r#"
BoatSpec(
    id: "holland_vi",
    name: "Holland VI",
    name_ru: "Холланд VI",
    class: "Holland",
    laid_down: 1896,
    hull: (
        length_m: 16.4,
        beam_m: 3.1,
        hull_height_m: 3.3,
        draft_surface_m: 2.6,
        displacement_surface_t: 64.0,
        displacement_submerged_t: 74.0,
        test_depth_m: 23.0,
        crush_depth_m: 45.0,
    ),
    ballast: (main_tanks_m3: 3.0, trim_tanks_m3: 0.6, flood_time_s: 18.0, blow_time_s: 22.0),
    scenes: (sections_ron: Some("sections/holland_vi.ron")),
    sources: ["https://en.wikipedia.org/wiki/USS_Holland_(SS-1)"],
)
"#;

    #[test]
    fn parses_a_real_boat() {
        let spec = BoatSpec::from_ron(HOLLAND).expect("RON должен разбираться");
        assert_eq!(spec.id, "holland_vi");
        assert!(!spec.provisional);
        assert_eq!(spec.hull.length_m, 16.4);
        assert_eq!(spec.ballast.trim_tanks_m3, 0.6);
    }

    #[test]
    fn valid_boat_has_no_issues() {
        let spec = BoatSpec::from_ron(HOLLAND).unwrap();
        let issues = spec.validate();
        assert!(issues.is_empty(), "замечания: {issues:?}");
    }

    #[test]
    fn catches_inverted_displacement() {
        let mut spec = BoatSpec::from_ron(HOLLAND).unwrap();
        spec.hull.displacement_submerged_t = 60.0;
        let issues = spec.validate();
        assert!(
            issues.iter().any(|i| i.contains("подводное водоизмещение")),
            "замечания: {issues:?}"
        );
    }

    #[test]
    fn catches_missing_sections() {
        let mut spec = BoatSpec::from_ron(HOLLAND).unwrap();
        spec.scenes.sections_ron = None;
        let issues = spec.validate();
        assert!(
            issues.iter().any(|i| i.contains("таблицы сечений")),
            "замечания: {issues:?}"
        );
    }

    #[test]
    fn ron_roundtrip() {
        let spec = BoatSpec::from_ron(HOLLAND).unwrap();
        let text = spec.to_ron().unwrap();
        let again = BoatSpec::from_ron(&text).unwrap();
        assert_eq!(again.id, spec.id);
        assert_eq!(
            again.hull.displacement_submerged_t,
            spec.hull.displacement_submerged_t
        );
    }
}
