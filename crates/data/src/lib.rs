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
    /// Отсеки прочного корпуса: по ним строится разрез (M4) и затопление (M9).
    #[serde(default)]
    pub compartments: Vec<Compartment>,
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

/// Назначение отсека: цвет на разрезе и роль при затоплении (M9).
///
/// Вид отсека — не подпись на картинке. Дизельный отсек — это машина, жилой —
/// люди, торпедный — боезапас: при затоплении (M9) они ведут себя по-разному,
/// поэтому назначение живёт в данных рядом с границами по длине.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CompartmentKind {
    /// Торпедный: аппараты и стеллажи торпед.
    Torpedo,
    /// Аккумуляторный: ямы с элементами батареи.
    Battery,
    /// Центральный пост: управление, перископы, клапаны.
    Control,
    /// Жилой: каюты, камбуз, гальюн.
    Living,
    /// Дизельный: главные двигатели и компрессоры.
    Diesel,
    /// Электромоторный: гребные электромоторы.
    Motor,
}

impl CompartmentKind {
    /// Подпись по-русски — для инструментов и подписей на разрезе.
    pub fn label(self) -> &'static str {
        match self {
            Self::Torpedo => "торпедный",
            Self::Battery => "аккумуляторный",
            Self::Control => "центральный пост",
            Self::Living => "жилой",
            Self::Diesel => "дизельный",
            Self::Motor => "электромоторный",
        }
    }
}

/// Отсек прочного корпуса: границы по длине, назначение и оборудование.
///
/// Границы — в тех же координатах, что у сечений (`-Z` — нос), поэтому отсек
/// можно сразу приложить к обводам и проверить, что он внутри корпуса.
/// Оборудование — имена будущих узлов (M5): список нужен уже сейчас, иначе
/// отсек останется «раскрашенной коробкой» без содержимого.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Compartment {
    /// Машинное имя: `torpedo_bow`, `diesel`, `motor`.
    pub name: String,
    /// Подпись на разрезе.
    pub label: String,
    /// Назначение — цвет на разрезе и роль при затоплении.
    pub kind: CompartmentKind,
    /// Носовая граница, м.
    pub z_from: f32,
    /// Кормовая граница, м.
    pub z_to: f32,
    /// Оборудование отсека: имена узлов из M5.
    #[serde(default)]
    pub equipment: Vec<String>,
}

impl Compartment {
    /// Длина отсека по корпусу, м.
    pub fn length_m(&self) -> f32 {
        self.z_to - self.z_from
    }

    /// Середина отсека по длине, м: там встаёт подпись на разрезе.
    pub fn centre_z(&self) -> f32 {
        0.5 * (self.z_from + self.z_to)
    }
}

/// Самый короткий отсек, который ещё отсек, а не переборка, м.
pub const MIN_COMPARTMENT_M: f32 = 0.5;
/// Допуск на стык двух отсеков, м: границы берутся из данных, и щель в
/// сантиметры — это не щель, а округление.
pub const COMPARTMENT_JOIN_M: f32 = 0.05;
/// Допуск на покрытие прочного корпуса, м — он же приёмочный: сумма длин
/// отсеков должна сойтись с длиной прочного корпуса в эти пределы.
pub const HULL_COVER_TOLERANCE_M: f32 = 0.5;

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

    /// Проверить отсеки против фактических границ прочного корпуса.
    ///
    /// `hull_z` — `(нос, корма)` прочного корпуса в метрах: длина берётся из
    /// **обводов**, а не из ТТХ. Иначе отсеки «сходились» бы со справочником и
    /// не сходились с корпусом, который видно в кадре.
    ///
    /// Что проверяется (это же приёмка M4):
    /// * список не пуст и каждый отсек не короче [`MIN_COMPARTMENT_M`];
    /// * отсеки идут по порядку и стыкуются без щелей ([`COMPARTMENT_JOIN_M`]);
    /// * отсеки покрывают прочный корпус от носа до кормы
    ///   ([`HULL_COVER_TOLERANCE_M`] — те самые ±0,5 м);
    /// * имена не повторяются, подписи не пустые.
    pub fn validate_compartments(&self, hull_z: (f32, f32)) -> Vec<String> {
        let mut issues = Vec::new();
        if self.compartments.is_empty() {
            issues.push("ошибка: нет списка отсеков — разрез строить не из чего".to_owned());
            return issues;
        }

        let mut names = std::collections::HashSet::new();
        for (index, part) in self.compartments.iter().enumerate() {
            if !names.insert(part.name.as_str()) {
                issues.push(format!("ошибка: имя отсека `{}` повторяется", part.name));
            }
            if part.label.trim().is_empty() {
                issues.push(format!("ошибка: у отсека `{}` пустая подпись", part.name));
            }
            if part.length_m() < MIN_COMPARTMENT_M {
                issues.push(format!(
                    "ошибка: отсек `{}` пуст: z {:.2}…{:.2} м",
                    part.name, part.z_from, part.z_to
                ));
            }
            if index > 0 {
                let previous = &self.compartments[index - 1];
                let gap = part.z_from - previous.z_to;
                if gap.abs() > COMPARTMENT_JOIN_M {
                    issues.push(format!(
                        "ошибка: между `{}` и `{}` {:+.2} м (стык не сходится)",
                        previous.name, part.name, gap
                    ));
                }
            }
        }

        let (nose, stern) = (
            self.compartments[0].z_from,
            self.compartments.last().unwrap().z_to,
        );
        let covered = stern - nose;
        let hull_length = hull_z.1 - hull_z.0;
        if (covered - hull_length).abs() > HULL_COVER_TOLERANCE_M {
            issues.push(format!(
                "ошибка: отсеки покрывают {covered:.2} м, прочный корпус — {hull_length:.2} м"
            ));
        }
        for (name, edge, expected) in [("нос", nose, hull_z.0), ("корму", stern, hull_z.1)]
        {
            if (edge - expected).abs() > HULL_COVER_TOLERANCE_M {
                issues.push(format!(
                    "ошибка: отсеки не доходят до {name}: {edge:.2} м против {expected:.2} м"
                ));
            }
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

    const VIIB: &str = include_str!("../../../assets/boats/type_viib.ron");
    const VIIB_SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");

    /// Лодка и границы её прочного корпуса — то, с чем сверяются отсеки.
    fn viib() -> (BoatSpec, (f32, f32)) {
        let spec = BoatSpec::from_ron(VIIB).expect("данные VIIB должны разбираться");
        let sections = crate::sections::HullShape::from_ron(VIIB_SHAPE)
            .expect("обводы VIIB должны разбираться")
            .generate()
            .expect("обводы VIIB должны достраиваться");
        (spec, sections.hull_span())
    }

    #[test]
    fn type_viib_compartments_cover_the_pressure_hull() {
        // Приёмка M4: отсеки строятся из данных и покрывают прочный корпус.
        // Сверка идёт с обводами (55,1 м), а не с ТТХ (66,5 м): внутри
        // лёгкого корпуса и штевней отсеков нет.
        let (spec, hull) = viib();
        let issues = spec.validate_compartments(hull);
        assert!(issues.is_empty(), "отсеки: {issues:?}");

        assert_eq!(
            spec.compartments.len(),
            7,
            "отсеки: {:?}",
            spec.compartments
        );
        let covered: f32 = spec.compartments.iter().map(Compartment::length_m).sum();
        assert!(
            (covered - 55.1).abs() < 0.05,
            "отсеки покрывают {covered:.2} м при корпусе {:.2} м",
            hull.1 - hull.0
        );
        // Оборудование задано у каждого отсека: иначе отсек — пустая коробка.
        assert!(spec.compartments.iter().all(|p| !p.equipment.is_empty()));
        // Внутри есть узлы, которых нет снаружи (они появятся в M5).
        assert!(
            spec.compartments
                .iter()
                .flat_map(|part| part.equipment.iter())
                .any(|name| name == "valve_ballast_bow")
        );
    }

    #[test]
    fn a_gap_between_compartments_is_caught() {
        let (mut spec, hull) = viib();
        spec.compartments[2].z_from += 1.0;
        let issues = spec.validate_compartments(hull);
        assert!(
            issues.iter().any(|issue| issue.contains("стык")),
            "щель не поймана: {issues:?}"
        );
    }

    #[test]
    fn an_empty_compartment_is_caught() {
        let (mut spec, hull) = viib();
        let part = &mut spec.compartments[3];
        part.z_to = part.z_from;
        let issues = spec.validate_compartments(hull);
        assert!(
            issues.iter().any(|issue| issue.contains("пуст")),
            "пустой отсек не пойман: {issues:?}"
        );
    }

    #[test]
    fn compartments_that_stop_short_of_the_stern_are_caught() {
        let (mut spec, hull) = viib();
        spec.compartments.pop();
        let issues = spec.validate_compartments(hull);
        assert!(
            issues.iter().any(|issue| issue.contains("покрывают")),
            "недокрытие корпуса не поймано: {issues:?}"
        );
        assert!(
            issues.iter().any(|issue| issue.contains("корму")),
            "отсеки не доходят до кормы, а это не сказано: {issues:?}"
        );
    }

    #[test]
    fn a_boat_without_compartments_says_so() {
        // Holland VI отсеков пока не имеет: это не повод падать, но и не
        // «всё хорошо» — разрез по такой лодке строить не из чего.
        let spec = BoatSpec::from_ron(HOLLAND).unwrap();
        let issues = spec.validate_compartments((0.0, 10.0));
        assert_eq!(issues.len(), 1, "замечания: {issues:?}");
        assert!(issues[0].contains("нет списка отсеков"));
    }
}
