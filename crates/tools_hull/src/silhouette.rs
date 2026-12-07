//! Сверка силуэта с эталоном: IoU и RMS по кромкам.
//!
//! Приёмка M3 требует «силуэт против чертежа: IoU ≥ 0,90, RMS ≤ 2 % длины».
//! Мерить это глазами нельзя, поэтому здесь — те же числа, что в
//! `docs/PIPELINE.md`, но посчитанные: силуэт модели снимается с таблицы
//! сечений (верх и низ по длине), эталон лежит в `reference/blueprints/`.
//!
//! Эталон — **не скан чертежа**, а слепок принятой формы: растрового чертежа в
//! `reference/` нет, и придумывать его нельзя. Поэтому сверка ловит то, что
//! поймать может честно: уехал ли силуэт после правок корпуса. Когда появится
//! скан, тот же код сравнит и его — формат эталона от источника не зависит.

use game_data::sections::{SectionRing, Sections};
use serde::{Deserialize, Serialize};

/// Шаг, с которым силуэты сравниваются, м.
const SAMPLE_STEP: f32 = 0.05;
/// Шаг, с которым силуэт модели снимается в эталон, м.
const SNAPSHOT_STEP: f32 = 0.5;

/// Допуск приёмки M3 по силуэту: IoU не ниже.
pub const ACCEPT_IOU: f32 = 0.90;
/// Допуск приёмки M3 по силуэту: СКО кромок не выше доли длины.
pub const ACCEPT_RMS_RELATIVE: f32 = 0.02;

/// Кромки корпуса по длине — вид с борта. Метры в координатах корпуса.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Silhouette {
    /// Что за эталон.
    pub id: String,
    /// Откуда числа. Для регрессионного слепка — с какой таблицы снят.
    pub source: String,
    /// Шпангоуты силуэта по возрастанию `z`.
    pub stations: Vec<SilhouetteStation>,
}

/// Одна позиция силуэта.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SilhouetteStation {
    /// Позиция вдоль корпуса, м.
    pub z: f32,
    /// Верх силуэта (палуба, рубка), м.
    pub top: f32,
    /// Низ силуэта (днище), м.
    pub bottom: f32,
}

impl Silhouette {
    /// Разобрать эталон из RON.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    /// Записать эталон в RON.
    ///
    /// Пишем сами, а не `ron::ser`: слепок — это данные для сверки и для diff в
    /// git, и в нём важен один шпангоут на строку. Красивый вывод `ron`
    /// раздувает те же 134 позиции в семьсот строк.
    pub fn to_ron(&self) -> String {
        let mut out = format!(
            "(\n    id: {:?},\n    source: {:?},\n    stations: [\n",
            self.id, self.source
        );
        for station in &self.stations {
            out.push_str(&format!(
                "        (z: {:.3}, top: {:.3}, bottom: {:.3}),\n",
                sanitize(station.z),
                sanitize(station.top),
                sanitize(station.bottom)
            ));
        }
        out.push_str("    ],\n)\n");
        out
    }

    /// Кромки силуэта на позиции `z`; `None` — за его пределами.
    pub fn edges_at(&self, z: f32) -> Option<(f32, f32)> {
        let first = self.stations.first()?;
        let last = self.stations.last()?;
        if self.stations.len() < 2 || z < first.z || z > last.z {
            return None;
        }
        let upper = self.stations.partition_point(|station| station.z < z);
        let hi = upper.min(self.stations.len() - 1);
        let lo = hi.saturating_sub(1);
        let (a, b) = (&self.stations[lo], &self.stations[hi]);
        let span = b.z - a.z;
        let t = if span.abs() < 1e-6 {
            0.0
        } else {
            (z - a.z) / span
        };
        Some((lerp(a.top, b.top, t), lerp(a.bottom, b.bottom, t)))
    }

    /// Длина силуэта, м.
    pub fn length(&self) -> f32 {
        match (self.stations.first(), self.stations.last()) {
            (Some(first), Some(last)) => last.z - first.z,
            _ => 0.0,
        }
    }

    /// Снять силуэт с таблицы сечений.
    ///
    /// Верх — по всем оболочкам (рубка выше палубы и входит в силуэт), низ — по
    /// самой нижней. Взять «верх палубы» значило бы потерять рубку, а с ней и
    /// половину узнаваемого профиля VIIB.
    pub fn from_sections(sections: &Sections) -> Option<Self> {
        let sets: [&[SectionRing]; 3] = [&sections.hull, &sections.deck, &sections.tower];
        let z_min = sets
            .iter()
            .filter_map(|rings| rings.first().map(|ring| ring.z))
            .fold(f32::MAX, f32::min);
        let z_max = sets
            .iter()
            .filter_map(|rings| rings.last().map(|ring| ring.z))
            .fold(f32::MIN, f32::max);
        if !z_min.is_finite() || !z_max.is_finite() || z_max <= z_min {
            return None;
        }

        let steps = ((z_max - z_min) / SNAPSHOT_STEP).ceil().max(1.0) as usize;
        let mut stations = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let z = z_min + (z_max - z_min) * i as f32 / steps as f32;
            let edges: Vec<(f32, f32)> =
                sets.iter().filter_map(|rings| edges_of(rings, z)).collect();
            let top = edges.iter().map(|(top, _)| *top).fold(f32::MIN, f32::max);
            let bottom = edges
                .iter()
                .map(|(_, bottom)| *bottom)
                .fold(f32::MAX, f32::min);
            stations.push(SilhouetteStation {
                z: sanitize(z),
                top: sanitize(top),
                bottom: sanitize(bottom),
            });
        }
        let hull_samples = sections.hull.first().map_or(0, |ring| ring.outline.len());
        Some(Self {
            id: format!("sections:{}x{hull_samples}", sections.hull.len()),
            source: "таблица сечений (tools_hull silhouette --save-etalon)".to_owned(),
            stations,
        })
    }
}

/// Верх и низ набора колец на позиции `z`; `None` — за его пределами.
fn edges_of(rings: &[SectionRing], z: f32) -> Option<(f32, f32)> {
    let first = rings.first()?;
    let last = rings.last()?;
    if rings.len() < 2 || z < first.z || z > last.z {
        return None;
    }
    let upper = rings.partition_point(|ring| ring.z < z);
    let hi = upper.min(rings.len() - 1);
    let lo = hi.saturating_sub(1);
    let (a, b) = (&rings[lo], &rings[hi]);
    let span = b.z - a.z;
    let t = if span.abs() < 1e-6 {
        0.0
    } else {
        (z - a.z) / span
    };
    Some((lerp(a.top(), b.top(), t), lerp(a.bottom(), b.bottom(), t)))
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Округлить до миллиметра: слепок не должен нести шум `f32`.
fn sanitize(value: f32) -> f32 {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// Результат сверки.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    /// Пересечение силуэтов, делённое на объединение.
    pub iou: f32,
    /// СКО расхождения кромок, м.
    pub rms_m: f32,
    /// То же в долях длины силуэта.
    pub rms_relative: f32,
    /// Площадь совпадения, м² (в проекции с борта).
    pub overlap_m2: f32,
    /// Площадь объединения, м².
    pub union_m2: f32,
}

/// Сверить два силуэта по одной сетке позиций.
///
/// Считается по столбцам: на каждом шаге у обоих силуэтов есть отрезок
/// «низ…верх»; пересечение столбцов идёт в IoU, объединение — в знаменатель.
/// Где один силуэт кончился, объединение растёт, а пересечение нет — так
/// несовпадение длины наказывается, а не прощается.
pub fn compare(model: &Silhouette, etalon: &Silhouette) -> Match {
    let z_min = model
        .stations
        .first()
        .zip(etalon.stations.first())
        .map_or(0.0, |(a, b)| a.z.min(b.z));
    let z_max = model
        .stations
        .last()
        .zip(etalon.stations.last())
        .map_or(0.0, |(a, b)| a.z.max(b.z));
    let steps = ((z_max - z_min) / SAMPLE_STEP).ceil().max(1.0) as usize;
    let step = (z_max - z_min) / steps as f32;

    let mut overlap = 0.0_f32;
    let mut union = 0.0_f32;
    let mut deviation = 0.0_f32;
    let mut compared = 0.0_f32;
    for i in 0..=steps {
        let z = z_min + step * i as f32;
        match (model.edges_at(z), etalon.edges_at(z)) {
            (Some((model_top, model_bottom)), Some((etalon_top, etalon_bottom))) => {
                let top = model_top.min(etalon_top);
                let bottom = model_bottom.max(etalon_bottom);
                if top > bottom {
                    overlap += (top - bottom) * step;
                }
                union += (model_top.max(etalon_top) - model_bottom.min(etalon_bottom)) * step;
                let d_top = model_top - etalon_top;
                let d_bottom = model_bottom - etalon_bottom;
                deviation += (d_top * d_top + d_bottom * d_bottom) * 0.5;
                compared += 1.0;
            }
            (Some((top, bottom)), None) | (None, Some((top, bottom))) => {
                union += (top - bottom) * step;
            }
            (None, None) => {}
        }
    }

    let rms_m = if compared > 0.0 {
        (deviation / compared).sqrt()
    } else {
        f32::INFINITY
    };
    let length = etalon.length().max(model.length()).max(1e-6);
    Match {
        iou: if union > 0.0 { overlap / union } else { 1.0 },
        rms_m,
        rms_relative: rms_m / length,
        overlap_m2: overlap,
        union_m2: union,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::sections::HullShape;

    const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
    /// Допуски приёмки M3.
    const IOU_MIN: f32 = ACCEPT_IOU;
    const RMS_MAX: f32 = ACCEPT_RMS_RELATIVE;

    fn shape() -> HullShape {
        HullShape::from_ron(SHAPE).expect("обводы VIIB разбираются")
    }

    fn sections() -> Sections {
        shape().generate().expect("обводы VIIB достраиваются")
    }

    fn snapshot() -> Silhouette {
        Silhouette::from_sections(&sections()).expect("силуэт снимается")
    }

    #[test]
    fn identical_silhouettes_match_perfectly() {
        let model = snapshot();
        let matched = compare(&model, &model);
        assert!((matched.iou - 1.0).abs() < 1e-4, "IoU {}", matched.iou);
        assert!(matched.rms_m < 1e-4, "СКО {}", matched.rms_m);
        assert!(matched.union_m2 > 250.0, "площадь {}", matched.union_m2);
    }

    /// Корпус глубже и палуба выше на 20 см — оба сдвига видны: IoU падает, СКО
    /// равно сдвигу.
    #[test]
    fn a_shifted_hull_is_caught() {
        let model = snapshot();
        let mut shifted = model.clone();
        for station in &mut shifted.stations {
            station.top += 0.2;
            station.bottom -= 0.2;
        }
        let matched = compare(&model, &shifted);
        assert!(matched.iou < 0.98, "IoU не заметил сдвиг: {}", matched.iou);
        assert!(
            (matched.rms_m - 0.2).abs() < 0.02,
            "СКО {:.3} вместо 0,2 м",
            matched.rms_m
        );
    }

    /// Укороченная корма: силуэт кончается раньше — это не «почти совпало».
    #[test]
    fn a_shortened_hull_loses_iou() {
        let model = snapshot();
        let mut shortened = model.clone();
        let keep = model.stations.len() - model.stations.len() / 10;
        shortened.stations.truncate(keep);
        let matched = compare(&model, &shortened);
        assert!(
            matched.iou < 0.97,
            "потеря 10 % длины не изменила IoU: {}",
            matched.iou
        );
    }

    /// Силуэт снимается по всем оболочкам: рубка входит в верх.
    #[test]
    fn tower_stands_above_the_deck_in_the_silhouette() {
        let model = snapshot();
        let sections = sections();
        let tower_z = sections.tower[2].z;
        let (top, _) = model.edges_at(tower_z).expect("позиция внутри силуэта");
        let deck_top = sections
            .deck
            .iter()
            .min_by(|a, b| (a.z - tower_z).abs().total_cmp(&(b.z - tower_z).abs()))
            .map(|ring| ring.top())
            .expect("палуба есть");
        assert!(
            top > deck_top + 1.0,
            "верх силуэта {top:.2} не выше палубы {deck_top:.2} — рубка потеряна"
        );
    }

    #[test]
    fn ron_roundtrip_keeps_the_edges() {
        let model = snapshot();
        let text = model.to_ron();
        let again = Silhouette::from_ron(&text).expect("эталон разбирается");
        assert_eq!(again.stations, model.stations);
    }

    /// Приёмка M3 по силуэту: эталон из `reference/blueprints/`.
    ///
    /// Эталон — регрессионный слепок принятой формы (скана чертежа в `reference/`
    /// нет). Порог тот же, что в приёмке: IoU ≥ 0,90, СКО ≤ 2 % длины.
    #[test]
    fn type_viib_matches_its_etalon() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../reference/blueprints/type_viib/side.ron"
        );
        let text = std::fs::read_to_string(path).expect("эталон силуэта читается");
        let etalon = Silhouette::from_ron(&text).expect("эталон силуэта разбирается");
        let model = snapshot();
        let matched = compare(&model, &etalon);
        assert!(
            matched.iou >= IOU_MIN,
            "IoU {:.3} ниже {IOU_MIN}",
            matched.iou
        );
        assert!(
            matched.rms_relative <= RMS_MAX,
            "СКО {:.1} см = {:.2} % длины, допуск {:.0} %",
            matched.rms_m * 100.0,
            matched.rms_relative * 100.0,
            RMS_MAX * 100.0
        );
    }
}
