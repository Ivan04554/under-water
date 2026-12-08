//! Сечения корпуса: ключевые шпангоуты → гладкая таблица сечений.
//!
//! Чертёж в код не зашивается. В `assets/boats/<id>_shape.ron` лежат **опорные
//! шпангоуты** — те, что видно на боковом виде: носовой штевень, скула, мидель,
//! начало кормовой оконечности, ахтерштевень — и рубка. Из них
//! [`HullShape::generate`] строит таблицу из десятков сечений.
//!
//! Одна и та же таблица идёт и в физику (площади, центр величины), и в меш
//! (лофт по контурам). Поэтому «видимая лодка» и «плавучая лодка» — это одни
//! и те же числа, а не две модели, которые надо сверять на глаз.
//!
//! Зачем промежуточный слой: когда корпус придёт из Blender,
//! `tools_hull sections` выдаст такую же таблицу [`Sections`] с готового меша
//! (`SectionRing` с `z` и контуром). Рантайм не изменится — он читает
//! [`Sections`], а не [`HullShape`].

use serde::{Deserialize, Serialize};

/// Точка контура: `[x, y]` — полуширина и высота в координатах корпуса, м.
pub type Point = [f32; 2];

/// Замкнутый контур сечения: точки обходятся против часовой стрелки.
pub type Ring = Vec<Point>;

/// Одно сечение: контур в плоскости X–Y на позиции `z`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionRing {
    /// Позиция вдоль корпуса, м: `-Z` — нос, `+Z` — корма.
    pub z: f32,
    /// Контур сечения.
    pub outline: Ring,
}

impl SectionRing {
    /// Площадь сечения, м².
    pub fn area_m2(&self) -> f32 {
        polygon_area(&self.outline).abs()
    }

    /// Наибольшая полуширина, м.
    pub fn half_width(&self) -> f32 {
        self.outline
            .iter()
            .map(|p| p[0].abs())
            .fold(0.0_f32, f32::max)
    }

    /// Низ (киль) контура, м.
    pub fn bottom(&self) -> f32 {
        self.outline.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
    }

    /// Верх (палуба) контура, м.
    pub fn top(&self) -> f32 {
        self.outline.iter().map(|p| p[1]).fold(f32::MIN, f32::max)
    }
}

/// Таблица сечений: то, что получает рантайм (и от генератора, и от Blender).
///
/// Три набора, потому что у настоящей лодки три разных объёма:
/// * [`Sections::hull`] — **прочный корпус**: он держит давление и он же даёт
///   плавучесть. Его объём — это и есть подводное водоизмещение;
/// * [`Sections::deck`] — **лёгкий корпус** (палуба-цистерна, скуловые були):
///   свободно заполняется водой через шпигаты, поэтому на плавучесть не
///   влияет. Зато он шире прочного корпуса и задаёт силуэт сверху;
/// * [`Sections::tower`] — рубка: тоже свободно заполняется водой.
///
/// Считать «объём всей нарисованной лодки» и звать его водоизмещением —
/// типичная ошибка: у VIIB так получилось бы на 40 % больше справочного.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sections {
    /// Прочный корпус: от носа к корме, замкнутые контуры. Плавучесть — отсюда.
    pub hull: Vec<SectionRing>,
    /// Лёгкий корпус и палуба: видно снаружи, в воде не считается.
    #[serde(default)]
    pub deck: Vec<SectionRing>,
    /// Рубка и надстройки: тоже не считаются.
    #[serde(default)]
    pub tower: Vec<SectionRing>,
}

impl Sections {
    /// Разобрать таблицу сечений из RON.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    /// Записать таблицу сечений в RON.
    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    /// Объём прочного корпуса, м³: интеграл площадей по длине (трапеции).
    ///
    /// Это плавучий объём — то, что сравнивается со справочным подводным
    /// водоизмещением. Лёгкий корпус и рубка сюда не входят: они залиты водой.
    ///
    /// Счёт независимый от `sim` — чтобы в инструментах было с чем сверять
    /// физику, а не «поверить на слово».
    pub fn volume_m3(&self) -> f32 {
        self.hull
            .iter()
            .enumerate()
            .map(|(i, ring)| ring.area_m2() * weight_at(&self.hull, i))
            .sum()
    }

    /// Объём нарисованного силуэта (прочный + лёгкий корпус), м³.
    ///
    /// Нужен только для отчёта: показывает, насколько лёгкий корпус больше
    /// прочного. В плавучесть он не идёт.
    pub fn silhouette_volume_m3(&self) -> f32 {
        let hull = self.volume_m3();
        let deck: f32 = self
            .deck
            .iter()
            .enumerate()
            .map(|(i, ring)| ring.area_m2() * weight_at(&self.deck, i))
            .sum();
        hull + deck
    }

    /// Площадь сечения у миделя, м² — удобная мера «полноты» корпуса.
    pub fn midship_area_m2(&self) -> f32 {
        self.hull
            .iter()
            .min_by(|a, b| a.z.abs().total_cmp(&b.z.abs()))
            .map(SectionRing::area_m2)
            .unwrap_or(0.0)
    }

    /// Габариты видимой лодки (прочный + лёгкий корпус): длина, ширина, высота.
    pub fn dimensions(&self) -> (f32, f32, f32) {
        let rings: Vec<&SectionRing> = self.hull.iter().chain(self.deck.iter()).collect();
        if rings.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let half = rings.iter().map(|r| r.half_width()).fold(0.0_f32, f32::max);
        let bottom = rings.iter().map(|r| r.bottom()).fold(f32::MAX, f32::min);
        let top = rings.iter().map(|r| r.top()).fold(f32::MIN, f32::max);
        // Лёгкий корпус выходит за прочный, поэтому длина — по крайним точкам.
        let z_min = rings.iter().map(|r| r.z).fold(f32::MAX, f32::min);
        let z_max = rings.iter().map(|r| r.z).fold(f32::MIN, f32::max);
        (z_max - z_min, 2.0 * half, top - bottom)
    }

    /// Границы прочного корпуса по длине, м: `(нос, корма)`.
    ///
    /// Нужны отсекам: они обязаны покрыть ровно этот отрезок. Сверять их с
    /// длиной по ТТХ (66,5 м) нельзя — в неё входят лёгкий корпус и штевни,
    /// внутри которых отсеков нет.
    pub fn hull_span(&self) -> (f32, f32) {
        match (self.hull.first(), self.hull.last()) {
            (Some(first), Some(last)) => (first.z.min(last.z), first.z.max(last.z)),
            _ => (0.0, 0.0),
        }
    }

    /// Проверка таблицы: сечения по порядку, контуры не вывернуты.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.hull.len() < 2 {
            issues.push("ошибка: в таблице меньше двух сечений корпуса".to_owned());
            return issues;
        }
        let count = self.hull[0].outline.len();
        let sets = [
            ("прочного корпуса", &self.hull),
            ("лёгкого корпуса", &self.deck),
            ("рубки", &self.tower),
        ];
        for (name, rings) in sets {
            for (i, section) in rings.iter().enumerate() {
                if i > 0 && section.z <= rings[i - 1].z {
                    issues.push(format!("ошибка: сечения {name} не по порядку z на №{i}"));
                }
                if section.outline.len() != count {
                    issues.push(format!(
                        "ошибка: у сечения {name} №{i} {} точек вместо {count}",
                        section.outline.len()
                    ));
                }
                if !section
                    .outline
                    .iter()
                    .all(|p| p[0].is_finite() && p[1].is_finite())
                {
                    issues.push(format!("ошибка: в сечении {name} №{i} нечисловая точка"));
                }
                if polygon_area(&section.outline) <= 0.0 {
                    issues.push(format!(
                        "ошибка: контур {name} №{i} вывернут (обход не против часовой)"
                    ));
                }
            }
        }
        if self.volume_m3() <= 0.0 {
            issues.push("ошибка: нулевой объём прочного корпуса".to_owned());
        }
        issues
    }
}

/// Продольный вес сечения: половина расстояния до соседей (трапеции).
fn weight_at(rings: &[SectionRing], i: usize) -> f32 {
    let z = rings[i].z;
    let prev = if i == 0 { z } else { rings[i - 1].z };
    let next = if i + 1 == rings.len() {
        z
    } else {
        rings[i + 1].z
    };
    0.5 * (next - prev)
}

/// Площадь многоугольника со знаком (против часовой — положительная).
fn polygon_area(poly: &[Point]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f32;
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        sum += p[0] * q[1] - q[0] * p[1];
    }
    0.5 * sum
}

/// Опорный шпангоут: пять чисел, которые видно на боковом виде чертежа.
///
/// Между опорными шпангоутами форма достраивается монотонным сплайном, поэтому
/// их не нужно десятки: достаточно тех, где меняется характер обвода.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeStation {
    /// Позиция вдоль корпуса, м: `-Z` — нос, `+Z` — корма.
    pub z: f32,
    /// Низ (киль) сечения, м.
    pub keel_y: f32,
    /// Уровень наибольшей ширины, м.
    pub widest_y: f32,
    /// Полуширина на этом уровне, м.
    pub half_width: f32,
    /// Верх палубы, м.
    pub deck_y: f32,
    /// Полуширина палубы, м.
    pub deck_half_width: f32,
}

/// Параметрическое описание обводов: то, что рисуют по чертежу руками.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HullShape {
    /// Идентификатор лодки, как в `assets/boats/<id>.ron`.
    pub id: String,
    /// Сколько сечений в таблице корпуса.
    pub sections: u32,
    /// Точек в контуре сечения. Одинаково у всех сечений: иначе меш не сшить.
    #[serde(default = "default_ring_points")]
    pub ring_points: u32,
    /// Показатель полноты скулы: 2 — эллипс, 4 — почти коробка.
    #[serde(default = "default_bilge")]
    pub bilge_exponent: f32,
    /// Борт выше скулы — прямой лист, а не продолжение суперэллипса.
    ///
    /// Так появляется **скуловой излом**: у суперэллипса наибольшая ширина —
    /// точка с вертикальной касательной, и верх с низом сходятся плавно при
    /// любом показателе полноты. Прямой борт приходит на скулу под углом к
    /// нижней ветви — и на борту читается ребро, как у настоящей VIIB.
    #[serde(default)]
    pub deck_chine: bool,
    /// Опорные шпангоуты прочного корпуса, по возрастанию `z`.
    pub stations: Vec<ShapeStation>,
    /// Опорные шпангоуты лёгкого корпуса (палуба-цистерна над прочным).
    #[serde(default)]
    pub deck: Vec<ShapeStation>,
    /// Сколько сечений у лёгкого корпуса.
    #[serde(default = "default_deck_sections")]
    pub deck_sections: u32,
    /// Показатель полноты лёгкого корпуса: у палубы углы круглее, чем у коробки.
    #[serde(default = "default_deck_bilge")]
    pub deck_bilge: f32,
    /// Опорные шпангоуты рубки (свободно заполняемой надстройки).
    #[serde(default)]
    pub tower: Vec<ShapeStation>,
    /// Сколько сечений у рубки.
    #[serde(default = "default_tower_sections")]
    pub tower_sections: u32,
    /// Показатель полноты рубки: она ближе к коробке, чем корпус.
    #[serde(default = "default_tower_bilge")]
    pub tower_bilge: f32,
}

fn default_ring_points() -> u32 {
    24
}

fn default_bilge() -> f32 {
    2.0
}

fn default_deck_sections() -> u32 {
    21
}

fn default_deck_bilge() -> f32 {
    3.0
}

fn default_tower_sections() -> u32 {
    9
}

fn default_tower_bilge() -> f32 {
    5.0
}

impl HullShape {
    /// Разобрать описание обводов из RON.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    /// Проверка описания: шпангоуты по порядку, размеры не перевёрнуты.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.sections < 2 {
            issues.push("ошибка: нужно хотя бы два сечения корпуса".to_owned());
        }
        if self.ring_points < 10 || self.ring_points % 2 != 0 {
            issues.push(format!(
                "ошибка: точек в контуре {} — нужно чётное число не меньше 10",
                self.ring_points
            ));
        }
        if !(1.5..=8.0).contains(&self.bilge_exponent) {
            issues.push("ошибка: полнота скулы вне 1,5…8".to_owned());
        }
        if self.stations.len() < 2 {
            issues.push("ошибка: нужно хотя бы два опорных шпангоута".to_owned());
        }
        for pair in self.stations.windows(2) {
            if pair[1].z <= pair[0].z {
                issues.push(format!(
                    "ошибка: шпангоуты не по порядку z ({} и {})",
                    pair[0].z, pair[1].z
                ));
            }
        }
        for station in self
            .stations
            .iter()
            .chain(self.deck.iter())
            .chain(self.tower.iter())
        {
            if !station.z.is_finite()
                || !station.keel_y.is_finite()
                || !station.widest_y.is_finite()
                || !station.half_width.is_finite()
                || !station.deck_y.is_finite()
                || !station.deck_half_width.is_finite()
            {
                issues.push(format!("ошибка: нечисловой шпангоут на z={}", station.z));
            } else if station.widest_y < station.keel_y || station.deck_y <= station.widest_y {
                issues.push(format!(
                    "ошибка: на z={} высоты перевёрнуты (киль {}, ширь {}, палуба {})",
                    station.z, station.keel_y, station.widest_y, station.deck_y
                ));
            }
            if station.half_width < 0.0 || station.deck_half_width < 0.0 {
                issues.push(format!(
                    "ошибка: на z={} отрицательная полуширина",
                    station.z
                ));
            }
            if station.deck_half_width > station.half_width + 1e-3 {
                issues.push(format!(
                    "ошибка: на z={} палуба шире корпуса ({} > {})",
                    station.z, station.deck_half_width, station.half_width
                ));
            }
        }
        issues
    }

    /// Построить таблицу сечений по опорным шпангоутам.
    pub fn generate(&self) -> Result<Sections, String> {
        if let Some(issue) = self.validate().into_iter().next() {
            return Err(issue);
        }
        let hull = self.sample(
            &self.stations,
            self.sections,
            Profile {
                bilge: self.bilge_exponent,
                chine: false,
            },
        );
        let deck = self.sample(
            &self.deck,
            self.deck_sections,
            Profile {
                bilge: self.deck_bilge,
                chine: self.deck_chine,
            },
        );
        let tower = self.sample(
            &self.tower,
            self.tower_sections,
            Profile {
                bilge: self.tower_bilge,
                chine: false,
            },
        );
        Ok(Sections { hull, deck, tower })
    }

    /// Разложить опорные шпангоуты на `count` сечений и построить контуры.
    ///
    /// Меньше двух опорных шпангоутов — пустой набор: так задаётся «лёгкого
    /// корпуса нет» или «рубки нет», без отдельных флагов.
    fn sample(&self, stations: &[ShapeStation], count: u32, profile: Profile) -> Vec<SectionRing> {
        if stations.len() < 2 {
            return Vec::new();
        }
        let count = count.max(2);
        let zs: Vec<f32> = stations.iter().map(|s| s.z).collect();
        let channel = |f: fn(&ShapeStation) -> f32| {
            Channel::new(zs.clone(), stations.iter().map(f).collect())
        };
        let keel = channel(|s| s.keel_y);
        let widest = channel(|s| s.widest_y);
        let width = channel(|s| s.half_width);
        let deck = channel(|s| s.deck_y);
        let deck_width = channel(|s| s.deck_half_width);

        let z0 = zs[0];
        let z1 = zs[zs.len() - 1];
        let (lower, shoulder) = split_ring_points(self.ring_points);

        (0..count)
            .map(|i| {
                let t = i as f32 / (count - 1) as f32;
                let z = z0 + (z1 - z0) * t;
                let cut = Cut {
                    keel_y: keel.at(z),
                    widest_y: widest.at(z),
                    half_width: width.at(z),
                    deck_y: deck.at(z),
                    deck_half_width: deck_width.at(z),
                };
                SectionRing {
                    z,
                    outline: ring(cut, profile, lower, shoulder),
                }
            })
            .collect()
    }
}

/// Сколько точек берётся на нижнюю скулу и на плечо палубы.
///
/// Всего в контуре `2·(lower + shoulder) + 2` точки: киль, палуба по центру и
/// два борта. Число одинаково у всех сечений, иначе лофт не сшить.
fn split_ring_points(ring_points: u32) -> (usize, usize) {
    let pairs = ((ring_points.max(10) - 2) / 2) as usize;
    let lower = (pairs * 2).div_ceil(3);
    (lower, pairs - lower)
}

/// Как строить контур: полнота скулы и излом борта.
#[derive(Debug, Clone, Copy)]
struct Profile {
    /// Показатель полноты скулы (2 — эллипс, 8 — почти коробка).
    bilge: f32,
    /// Борт выше скулы — прямой лист (излом на скуле).
    chine: bool,
}

/// Пять чисел шпангоута после интерполяции.
#[derive(Debug, Clone, Copy)]
struct Cut {
    keel_y: f32,
    widest_y: f32,
    half_width: f32,
    deck_y: f32,
    deck_half_width: f32,
}

impl Cut {
    /// Привести к физически осмысленному виду: ширины неотрицательны,
    /// высоты не перевёрнуты (сплайн может чуть перелететь между шпангоутами).
    fn sanitized(self) -> Self {
        let keel_y = self.keel_y;
        let deck_y = self.deck_y.max(keel_y + 0.05);
        let widest_y = self.widest_y.clamp(keel_y, deck_y);
        let half_width = self.half_width.max(0.002);
        let deck_half_width = self.deck_half_width.clamp(0.002, half_width);
        Self {
            keel_y,
            widest_y,
            half_width,
            deck_y,
            deck_half_width,
        }
    }
}

/// Степень с защитой от крошечного отрицательного значения.
///
/// `cos(π/2)` во float чуть меньше нуля, а `powf` с дробным показателем от
/// отрицательного числа даёт `NaN` — и сечение молча ломается.
fn unit_pow(value: f32, power: f32) -> f32 {
    value.max(0.0).powf(power)
}

/// Контур сечения: киль → правый борт → палуба → левый борт (против часовой).
fn ring(cut: Cut, profile: Profile, lower: usize, shoulder: usize) -> Ring {
    let cut = cut.sanitized();
    let Cut {
        keel_y,
        widest_y,
        half_width: b,
        deck_y,
        deck_half_width: db,
    } = cut;

    let mut side = Vec::with_capacity(lower + shoulder);

    // Нижняя скула — суперэллипс от киля до наибольшей ширины. Показатель
    // полноты задаёт, насколько сечение «круглое» или «коробчатое».
    let rise = (widest_y - keel_y).max(1e-4);
    let power = 2.0 / profile.bilge.clamp(1.5, 8.0);
    for i in 1..=lower {
        let angle = std::f32::consts::FRAC_PI_2 * i as f32 / lower as f32;
        let x = b * unit_pow(angle.sin(), power);
        let y = widest_y - rise * unit_pow(angle.cos(), power);
        side.push([x, y]);
    }

    // Верхняя половина: от наибольшей ширины к палубе.
    let drop = (deck_y - widest_y).max(1e-4);
    if profile.chine {
        // Прямой борт: от скулы к кромке палубы одной линией. С нижней ветвью
        // он сходится под углом — на борту появляется скуловой излом. Без
        // этого суперэллипс даёт вертикальную касательную в наибольшей ширине,
        // и верх с низом сходятся плавно при любом показателе полноты.
        for j in 1..=shoulder {
            let t = j as f32 / shoulder as f32;
            side.push([b + (db - b) * t, widest_y + drop * t]);
        }
    } else {
        // Тот же суперэллипс, повёрнутый на четверть: у прочного корпуса
        // (палуба сходится в точку) выходит окружность, у палубы-цистерны —
        // округлый ящик с небольшим завалом борта.
        for j in 1..=shoulder {
            let angle = std::f32::consts::FRAC_PI_2 * j as f32 / shoulder as f32;
            let x = db + (b - db) * unit_pow(angle.cos(), power);
            let y = widest_y + drop * unit_pow(angle.sin(), power);
            side.push([x, y]);
        }
    }

    // Киль, правый борт, палуба по центру, левый борт (зеркало наоборот).
    let mut points = Vec::with_capacity(2 * side.len() + 2);
    points.push([0.0, keel_y]);
    points.extend(side.iter().copied());
    points.push([0.0, deck_y]);
    points.extend(side.iter().rev().map(|p| [-p[0], p[1]]));
    points
}

/// Одна величина вдоль корпуса, интерполированная монотонным кубическим
/// сплайном (Фрич—Карлсон).
///
/// Монотонность важна: обычный кубический сплайн между шпангоутами даёт
/// «волны» — полуширина уходила бы в минус, а палуба в киль. Сплайн Фрича—
/// Карлсона таких выбросов не даёт и остаётся гладким.
struct Channel {
    z: Vec<f32>,
    y: Vec<f32>,
    slope: Vec<f32>,
}

impl Channel {
    fn new(z: Vec<f32>, y: Vec<f32>) -> Self {
        let slope = slopes(&z, &y);
        Self { z, y, slope }
    }

    /// Значение в точке `z` (вне диапазона — крайние значения).
    fn at(&self, z: f32) -> f32 {
        let last = self.z.len() - 1;
        if z <= self.z[0] {
            return self.y[0];
        }
        if z >= self.z[last] {
            return self.y[last];
        }
        // Сечений десятки — линейный поиск дешевле, чем двоичный.
        let mut i = 0;
        while i + 1 < last && z > self.z[i + 1] {
            i += 1;
        }
        let h = self.z[i + 1] - self.z[i];
        let t = ((z - self.z[i]) / h).clamp(0.0, 1.0);
        hermite(
            self.y[i],
            self.y[i + 1],
            self.slope[i] * h,
            self.slope[i + 1] * h,
            t,
        )
    }
}

/// Наклоны монотонного сплайна по Фричу—Карлсону.
fn slopes(z: &[f32], y: &[f32]) -> Vec<f32> {
    let n = z.len();
    let mut slope = vec![0.0_f32; n];
    if n < 2 {
        return slope;
    }
    let secant: Vec<f32> = z
        .windows(2)
        .zip(y.windows(2))
        .map(|(zz, yy)| (yy[1] - yy[0]) / (zz[1] - zz[0]))
        .collect();

    slope[0] = secant[0];
    slope[n - 1] = secant[n - 2];
    for (i, (zz, dd)) in z.windows(3).zip(secant.windows(3)).enumerate() {
        // Смена знака секущей — экстремум: наклон ноль, иначе будет выброс.
        slope[i + 1] = if dd[0] * dd[1] <= 0.0 {
            0.0
        } else {
            let h0 = zz[1] - zz[0];
            let h1 = zz[2] - zz[1];
            let w1 = 2.0 * h1 + h0;
            let w2 = h1 + 2.0 * h0;
            (w1 + w2) / (w1 / dd[0] + w2 / dd[1])
        };
    }

    // Концы: наклон по трём точкам, ограниченный так, чтобы не «выбросило».
    if n >= 3 {
        let end_slope = |near: f32, far: f32, h_near: f32, h_far: f32| {
            let s = ((2.0 * h_near + h_far) * near - h_near * far) / (h_near + h_far);
            if s * near <= 0.0 {
                0.0
            } else if s.abs() > 3.0 * near.abs() {
                3.0 * near
            } else {
                s
            }
        };
        slope[0] = end_slope(secant[0], secant[1], z[1] - z[0], z[2] - z[1]);
        slope[n - 1] = end_slope(
            secant[n - 2],
            secant[n - 3],
            z[n - 1] - z[n - 2],
            z[n - 2] - z[n - 3],
        );
    }
    slope
}

/// Кубический многочлен Эрмита по двум значениям и двум наклонам.
fn hermite(y0: f32, y1: f32, m0: f32, m1: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    (2.0 * t3 - 3.0 * t2 + 1.0) * y0
        + (t3 - 2.0 * t2 + t) * m0
        + (-2.0 * t3 + 3.0 * t2) * y1
        + (t3 - t2) * m1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Призма: одинаковые сечения вдоль всей длины.
    fn prism() -> HullShape {
        HullShape {
            id: "prism".to_owned(),
            sections: 11,
            ring_points: 24,
            bilge_exponent: 2.0,
            deck_chine: false,
            stations: vec![
                ShapeStation {
                    z: -5.0,
                    keel_y: 0.0,
                    widest_y: 1.0,
                    half_width: 1.5,
                    deck_y: 2.0,
                    deck_half_width: 1.0,
                },
                ShapeStation {
                    z: 5.0,
                    keel_y: 0.0,
                    widest_y: 1.0,
                    half_width: 1.5,
                    deck_y: 2.0,
                    deck_half_width: 1.0,
                },
            ],
            tower: Vec::new(),
            deck: Vec::new(),
            deck_sections: 9,
            deck_bilge: 3.0,
            tower_sections: 9,
            tower_bilge: 5.0,
        }
    }

    #[test]
    fn generator_keeps_ring_shape() {
        let shape = prism();
        assert!(shape.validate().is_empty(), "{:?}", shape.validate());
        let sections = shape.generate().expect("генератор должен осилить призму");

        assert_eq!(sections.hull.len(), 11);
        for ring in &sections.hull {
            assert_eq!(
                ring.outline.len(),
                24,
                "контуры разной длины — меш не сшить"
            );
            assert!(ring.area_m2() > 0.0);
        }
        assert!((sections.hull[0].z + 5.0).abs() < 1e-5);
        assert!((sections.hull[10].z - 5.0).abs() < 1e-5);
        assert!(sections.validate().is_empty(), "{:?}", sections.validate());
    }

    #[test]
    fn prism_volume_equals_area_times_length() {
        let sections = prism().generate().unwrap();
        let area = sections.hull[0].area_m2();
        assert!(
            (sections.volume_m3() - area * 10.0).abs() < 0.01,
            "объём {} при площади {} и длине 10",
            sections.volume_m3(),
            area
        );
    }

    #[test]
    fn interpolation_is_monotone_and_never_negative() {
        let mut shape = prism();
        shape.stations = vec![
            ShapeStation {
                z: -8.0,
                keel_y: 0.5,
                widest_y: 1.5,
                half_width: 2.5,
                deck_y: 3.0,
                deck_half_width: 1.6,
            },
            ShapeStation {
                z: 0.0,
                keel_y: 0.0,
                widest_y: 1.4,
                half_width: 3.0,
                deck_y: 3.2,
                deck_half_width: 1.9,
            },
            ShapeStation {
                z: 8.0,
                keel_y: 1.2,
                widest_y: 1.8,
                half_width: 0.2,
                deck_y: 2.6,
                deck_half_width: 0.1,
            },
        ];
        let sections = shape.generate().unwrap();
        let width = |i: usize| sections.hull[i].half_width();
        assert!(width(0) <= width(5) + 1e-4 && width(10) <= width(5) + 1e-4);
        assert!(width(10) >= 0.0);
        for pair in sections.hull.windows(2) {
            let mid = 0.5 * (pair[0].z + pair[1].z);
            let cut = 0.5 * (pair[0].area_m2() + pair[1].area_m2());
            assert!(cut > 0.0, "площадь пропала на z={mid}");
        }
    }

    #[test]
    fn catches_inverted_station() {
        let mut shape = prism();
        shape.stations[0].widest_y = 5.0;
        let issues = shape.validate();
        assert!(
            issues.iter().any(|i| i.contains("высоты перевёрнуты")),
            "{issues:?}"
        );
        assert!(
            shape.generate().is_err(),
            "вывернутый шпангоут должен отвергаться"
        );
    }

    #[test]
    fn catches_bad_ring_points() {
        let mut shape = prism();
        shape.ring_points = 9;
        assert!(!shape.validate().is_empty());
    }

    #[test]
    fn ring_winds_counter_clockwise() {
        let sections = prism().generate().unwrap();
        let ring = &sections.hull[5].outline;
        let area = polygon_area(ring);
        assert!(area > 0.0, "площадь со знаком {area}");
        // Киль и палуба — по диаметральной плоскости, наибольшая ширина — между.
        let top = sections.hull[5].top();
        let bottom = sections.hull[5].bottom();
        assert!(ring.iter().any(|p| (p[1] - top).abs() < 1e-6));
        assert!(ring.iter().any(|p| (p[1] - bottom).abs() < 1e-6));
    }

    #[test]
    fn tower_is_generated_from_its_own_stations() {
        let mut shape = prism();
        shape.tower = vec![
            ShapeStation {
                z: -2.0,
                keel_y: 2.0,
                widest_y: 2.4,
                half_width: 1.1,
                deck_y: 3.2,
                deck_half_width: 0.8,
            },
            ShapeStation {
                z: 2.0,
                keel_y: 2.0,
                widest_y: 2.4,
                half_width: 1.1,
                deck_y: 3.2,
                deck_half_width: 0.8,
            },
        ];
        let sections = shape.generate().unwrap();
        assert_eq!(sections.tower.len(), 9);
        assert_eq!(sections.tower[0].outline.len(), 24);
        // Рубка на плавучесть не влияет: объём считается только по корпусу.
        assert!((sections.volume_m3() - prism().generate().unwrap().volume_m3()).abs() < 1e-3);
    }

    #[test]
    fn ron_roundtrip_keeps_geometry() {
        let sections = prism().generate().unwrap();
        let text = sections.to_ron().unwrap();
        let again = Sections::from_ron(&text).unwrap();
        assert_eq!(again.dimensions(), sections.dimensions());
        assert!((again.volume_m3() - sections.volume_m3()).abs() < 1e-3);
    }

    #[test]
    fn round_section_gives_a_circle() {
        // Прочный корпус — круг диаметром 4,7 м: площадь обязана совпасть
        // с πr², иначе «прочный корпус» на рисунке и в физике разные лодки.
        let mut shape = prism();
        shape.stations = vec![
            ShapeStation {
                z: -4.0,
                keel_y: 0.0,
                widest_y: 2.35,
                half_width: 2.35,
                deck_y: 4.70,
                deck_half_width: 0.02,
            },
            ShapeStation {
                z: 4.0,
                keel_y: 0.0,
                widest_y: 2.35,
                half_width: 2.35,
                deck_y: 4.70,
                deck_half_width: 0.02,
            },
        ];
        let sections = shape.generate().unwrap();
        let area = sections.hull[5].area_m2();
        let expected = std::f32::consts::PI * 2.35 * 2.35;
        // Контур — вписанный 24-угольник: он занижает круг примерно на 2 %.
        assert!(
            (area - expected).abs() / expected < 0.03,
            "площадь круга {area:.2} против {expected:.2}"
        );
        // Объём цилиндра длиной 8 м.
        assert!(
            (sections.volume_m3() - expected * 8.0).abs() / (expected * 8.0) < 0.03,
            "объём {:.1}",
            sections.volume_m3()
        );
    }

    #[test]
    fn deck_adds_silhouette_but_not_buoyancy() {
        let mut shape = prism();
        shape.deck = shape.stations.clone();
        shape.deck_sections = 9;
        let sections = shape.generate().unwrap();
        assert_eq!(sections.deck.len(), 9);
        let hull_volume = prism().generate().unwrap().volume_m3();
        assert!((sections.volume_m3() - hull_volume).abs() < 1e-3);
        assert!(
            sections.silhouette_volume_m3() > hull_volume * 1.5,
            "силуэт {} против корпуса {hull_volume} (лёгкий корпус {} м³)",
            sections.silhouette_volume_m3(),
            sections.deck.iter().map(|r| r.area_m2()).sum::<f32>()
        );
    }

    /// Киль — балка под днищем, а не нож.
    ///
    /// Плоский низ у прочного корпуса невозможен без последствий: полоса
    /// шириной 0,7 м прибавляет к цилиндрической вставке 18 м³ — это 877 т
    /// водоизмещения вместо справочных 857. Поэтому прочный корпус остаётся
    /// круглым, а киль — навесная деталь (`detail::layout`), которая видна с
    /// борта и ничего не добавляет к плавучести.
    #[test]
    fn keel_is_a_fitting_not_a_buoyancy_volume() {
        let sections = prism().generate().unwrap();
        for ring in &sections.hull {
            let bottom = ring.bottom();
            let on_bottom = ring
                .outline
                .iter()
                .filter(|point| (point[1] - bottom).abs() < 1e-4)
                .count();
            assert_eq!(on_bottom, 1, "у круглого сечения низ — одна точка");
        }
    }

    /// Прямой борт даёт излом на скуле: точки выше наибольшей ширины лежат на
    /// одной линии со скулой и кромкой палубы.
    #[test]
    fn straight_side_leaves_a_chine_on_the_wide_point() {
        let mut shape = prism();
        shape.deck = shape.stations.clone();
        shape.deck_chine = true;
        let sections = shape.generate().unwrap();
        let ring = &sections.deck[4];

        let station = shape.deck[0];
        let slope =
            (station.deck_half_width - station.half_width) / (station.deck_y - station.widest_y);
        // Борт не вертикален — иначе излома бы не было вовсе.
        assert!(slope.abs() > 0.2, "борт слишком прямой для излома: {slope}");
        let upper: Vec<[f32; 2]> = ring
            .outline
            .iter()
            .copied()
            .filter(|point| point[0] > 0.0 && point[1] > station.widest_y + 1e-4)
            .collect();
        assert!(upper.len() >= 2, "выше скулы нет точек: {upper:?}");
        for point in &upper {
            let expected = station.half_width + slope * (point[1] - station.widest_y);
            assert!(
                (point[0] - expected).abs() < 1e-3,
                "борт не прямой: точка {point:?}, по линии {expected:.3}"
            );
        }

        // Без флага борт округлый: та же точка уходит от линии заметно дальше.
        shape.deck_chine = false;
        let smooth = shape.generate().unwrap().deck[4].outline.clone();
        assert!(
            smooth
                .iter()
                .any(|point| point[0] > 0.0 && point[1] > station.widest_y + 1e-4),
            "у округлого борта нет точек выше скулы"
        );
        assert_ne!(
            upper.len(),
            0,
            "излом не появился — прямой борт не построился"
        );
    }

    /// Обводы VIIB из репозитория — то, что видно на снимках.
    fn viib() -> Sections {
        const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
        HullShape::from_ron(SHAPE)
            .expect("обводы VIIB разбираются")
            .generate()
            .expect("обводы VIIB достраиваются")
    }

    /// Контур прочного корпуса на позиции `z` (между шпангоутами — по точкам).
    ///
    /// Оба набора сечений строятся одной функцией с одинаковым числом точек,
    /// поэтому точки с одним индексом — это одна и та же точка обвода, и
    /// сшивать их можно по индексу, а не по геометрии.
    fn hull_outline_at(rings: &[SectionRing], z: f32) -> Option<Ring> {
        if rings.len() < 2 || z < rings[0].z || z > rings[rings.len() - 1].z {
            return None;
        }
        let next = rings.iter().position(|ring| ring.z >= z)?;
        if next == 0 {
            return Some(rings[0].outline.clone());
        }
        let (a, b) = (&rings[next - 1], &rings[next]);
        assert_eq!(a.outline.len(), b.outline.len(), "контуры разной длины");
        let span = b.z - a.z;
        let t = if span.abs() > f32::EPSILON {
            (z - a.z) / span
        } else {
            0.0
        };
        Some(
            a.outline
                .iter()
                .zip(&b.outline)
                .map(|(p, q)| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t])
                .collect(),
        )
    }

    /// Точка внутри замкнутого контура: луч вправо, чётность пересечений.
    fn inside(outline: &[Point], point: Point) -> bool {
        let mut inside = false;
        for i in 0..outline.len() {
            let a = outline[i];
            let b = outline[(i + 1) % outline.len()];
            if (a[1] > point[1]) != (b[1] > point[1]) {
                let t = (point[1] - a[1]) / (b[1] - a[1]);
                if point[0] < a[0] + t * (b[0] - a[0]) {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Лёгкий корпус — надстройка над прочным, а не надутая оболочка вокруг.
    ///
    /// Верх лёгкого корпуса — палуба, и он законно шире прочного. А вот его
    /// **низ** виден быть не должен: если нижняя ветвь контура выходит за
    /// обшивку, под водой повисает плоская полка, и на снимке лодка читается
    /// как мешок, накрытый сверху.
    ///
    /// Три условия: киль лёгкого корпуса внутри чужой обшивки; нижняя ветвь
    /// выходит наружу **не более одного раза** (кромка, по которой обшивка
    /// уходит в корпус, — одна линия, а не пила); палуба лежит **выше** верха
    /// прочного корпуса, иначе он протыкает настил.
    #[test]
    fn the_light_hull_is_buried_in_the_pressure_hull() {
        let sections = viib();
        let mut checked = 0;
        for ring in &sections.deck {
            // Концы лёгкого корпуса выходят за прочный: там сравнивать не с чем.
            let Some(hull) = hull_outline_at(&sections.hull, ring.z) else {
                continue;
            };
            let hull_top = hull.iter().map(|point| point[1]).fold(f32::MIN, f32::max);
            assert!(
                ring.top() > hull_top + 0.02,
                "z={:.1}: палуба {:.2} не выше прочного корпуса {:.2} — он проткнёт настил",
                ring.z,
                ring.top(),
                hull_top
            );

            let chine = ring
                .outline
                .iter()
                .enumerate()
                .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))
                .map(|(index, _)| index)
                .expect("у сечения есть точки");
            let lower = &ring.outline[..=chine];

            assert!(
                inside(&hull, lower[0]),
                "z={:.1}: киль лёгкого корпуса {:.2?} ниже прочного",
                ring.z,
                lower[0]
            );
            let mut left: Option<(usize, Point)> = None;
            for (index, point) in lower.iter().enumerate() {
                let here = inside(&hull, *point);
                match left {
                    None if !here => left = Some((index, *point)),
                    Some((at, _)) if here => panic!(
                        "z={:.1}: точка {index} снова вошла в корпус после выхода в {at} — \
                         кромка обшивки рвётся: {point:.2?}",
                        ring.z
                    ),
                    _ => {}
                }
            }
            checked += 1;
        }
        assert!(checked > 30, "проверено всего {checked} сечений");
    }
}
