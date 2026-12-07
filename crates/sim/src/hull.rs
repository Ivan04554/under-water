//! Геометрия корпуса для физики — сечения с чертежа, а не формула.
//!
//! Корпус задаётся набором шпангоутов (`Section`): замкнутый многоугольник в
//! плоскости X–Y на расстоянии `z` от миделя. Те же обводы, что в модели
//! Blender: `tools_hull` режет меш плоскостями `z = const` и выдаёт эти
//! сечения, поэтому картинка и плавучесть не могут разойтись.
//!
//! Плавучесть считается честно: каждое сечение отсекается ватерлинией
//! (с учётом крена и дифферента), у погружённой части берётся площадь и центр
//! тяжести, дальше — интеграл по длине. Отсюда естественно получаются и сила,
//! и точка её приложения (центр величины), и восстанавливающий момент.

use glam::{Quat, Vec2, Vec3};

use crate::GRAVITY;
use crate::water::Water;

/// Сечение корпуса в собственной плоскости: X — полуширина, Y — высота.
/// Точки обхода — против часовой стрелки (так площадь положительна).
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Позиция вдоль корпуса: `-Z` — нос, `+Z` — корма.
    pub z: f32,
    /// Замкнутый контур сечения.
    pub outline: Vec<Vec2>,
}

impl Section {
    /// Прямоугольное сечение — удобно для тестов и для «коробки» на время M1.
    pub fn rectangle(z: f32, half_width: f32, bottom: f32, top: f32) -> Self {
        Self {
            z,
            outline: vec![
                Vec2::new(-half_width, bottom),
                Vec2::new(half_width, bottom),
                Vec2::new(half_width, top),
                Vec2::new(-half_width, top),
            ],
        }
    }

    /// Площадь сечения, м².
    pub fn area(&self) -> f32 {
        polygon_area(&self.outline).abs()
    }
}

/// Корпус как набор сечений вдоль оси `Z`.
#[derive(Debug, Clone, Default)]
pub struct Hull {
    sections: Vec<Section>,
}

/// Габариты корпуса по сечениям.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extents {
    /// Наибольшая полуширина, м.
    pub half_width: f32,
    /// Низ (киль) в координатах корпуса, м.
    pub bottom: f32,
    /// Верх (палуба) в координатах корпуса, м.
    pub top: f32,
}

impl Default for Extents {
    fn default() -> Self {
        Self {
            half_width: 0.0,
            bottom: 0.0,
            top: 0.0,
        }
    }
}

impl Extents {
    /// Высота корпуса, м.
    pub fn height(&self) -> f32 {
        self.top - self.bottom
    }

    /// Середина по высоте, м.
    pub fn mid_y(&self) -> f32 {
        0.5 * (self.top + self.bottom)
    }
}

/// Что даёт погружение: объём, точка приложения силы и её величина.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Submerged {
    /// Погружённый объём, м³.
    pub volume_m3: f32,
    /// Центр величины в координатах корпуса, м.
    pub center_local: Vec3,
    /// Сила Архимеда, Н (направлена вверх по мировой оси Y).
    pub force_n: f32,
}

impl Hull {
    /// Создать корпус; сечения сортируются по `z`.
    pub fn new(mut sections: Vec<Section>) -> Self {
        sections.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));
        Self { sections }
    }

    /// Коробка для тестов: `count` сечений одинакового прямоугольника.
    pub fn box_hull(length: f32, beam: f32, height: f32, count: usize) -> Self {
        let count = count.max(2);
        let step = length / (count - 1) as f32;
        let sections = (0..count)
            .map(|i| {
                let z = -length * 0.5 + step * i as f32;
                Section::rectangle(z, beam * 0.5, -height * 0.5, height * 0.5)
            })
            .collect();
        Self::new(sections)
    }

    /// Корпус-заготовка до M2: коробка, сужающаяся к оконечностям.
    ///
    /// Полуширина сечения — `beam/2 · sin(π·s)^taper`, где `s` — доля длины от
    /// носа к корме. При `taper = 3` средняя площадь равна 0,424 от полной,
    /// то есть объём корпуса VIIB (67,1 × 6,2 × 4,7 м) попадает в 2 % от
    /// документированного подводного водоизмещения. Это **не** обводы лодки:
    /// настоящие сечения придут из Blender в M2, и проверка объёма останется.
    pub fn tapered_box(length: f32, beam: f32, height: f32, taper: f32, count: usize) -> Self {
        let count = count.max(3);
        let sections = (0..count)
            .map(|i| {
                let s = i as f32 / (count - 1) as f32;
                let z = -length * 0.5 + length * s;
                let shape = (std::f32::consts::PI * s).sin().powf(taper);
                Section::rectangle(z, beam * 0.5 * shape, -height * 0.5, height * 0.5)
            })
            .collect();
        Self::new(sections)
    }

    /// Корпус из таблицы контуров — то, что отдаёт `game_data::sections`.
    ///
    /// Один элемент — одно сечение: `(z, [[x, y], ...])`. Точки обходят контур
    /// против часовой стрелки; порядок сечений может быть любым — [`Hull::new`]
    /// его наводит. Тот же набор контуров идёт в меш, поэтому картинка и
    /// плавучесть считаются по одной геометрии, а не по двум похожим.
    pub fn from_outlines<'a>(rings: impl IntoIterator<Item = (f32, &'a [[f32; 2]])>) -> Self {
        let sections = rings
            .into_iter()
            .map(|(z, outline)| Section {
                z,
                outline: outline.iter().map(|p| Vec2::new(p[0], p[1])).collect(),
            })
            .collect();
        Self::new(sections)
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    pub fn length(&self) -> f32 {
        match (self.sections.first(), self.sections.last()) {
            (Some(a), Some(b)) => b.z - a.z,
            _ => 0.0,
        }
    }

    /// Полный объём корпуса, м³ — интеграл площадей сечений по длине.
    pub fn volume_m3(&self) -> f32 {
        self.sections
            .iter()
            .enumerate()
            .map(|(i, section)| section.area() * self.weight_at(i))
            .sum()
    }

    /// Геометрический центр объёма корпуса, м.
    ///
    /// Это центр величины при полном погружении. Центр масс сухой лодки надо
    /// ставить над ним: если он смещён вдоль корпуса, погружённая лодка
    /// получает постоянный момент — и «клюёт» носом или кормой, пока не встанет
    /// почти вертикально (под водой-то восстанавливающего момента от ватерлинии
    /// уже нет). Считать центр из тех же сечений — единственный способ не
    /// подгонять число руками под каждую новую геометрию.
    pub fn centroid(&self) -> Vec3 {
        let mut volume = 0.0_f32;
        let mut moment = Vec3::ZERO;
        for (i, section) in self.sections.iter().enumerate() {
            let dz = self.weight_at(i);
            let area = section.area();
            if dz <= 0.0 || area <= 0.0 {
                continue;
            }
            let center = polygon_centroid(&section.outline);
            let piece = area * dz;
            volume += piece;
            moment += Vec3::new(center.x, center.y, section.z) * piece;
        }
        if volume <= 1e-9 {
            return Vec3::ZERO;
        }
        moment / volume
    }

    /// Габариты по сечениям: полуширина, низ и верх, м.
    pub fn extents(&self) -> Extents {
        let mut extents = Extents {
            half_width: 0.0,
            bottom: f32::INFINITY,
            top: f32::NEG_INFINITY,
        };
        for section in &self.sections {
            for point in &section.outline {
                extents.half_width = extents.half_width.max(point.x.abs());
                extents.bottom = extents.bottom.min(point.y);
                extents.top = extents.top.max(point.y);
            }
        }
        if !extents.bottom.is_finite() {
            return Extents::default();
        }
        extents
    }

    /// Погружённая часть корпуса при заданной позе.
    ///
    /// `position` и `rotation` — поза корпуса в мире. Волны учитываются
    /// по высоте поверхности в центре каждого сечения: этого достаточно для
    /// лодки длиной 20–70 м на волне и это дешевле честного клиппинга по
    /// кривой поверхности.
    pub fn submerged(&self, water: &Water, position: Vec3, rotation: Quat, t: f32) -> Submerged {
        if self.sections.is_empty() {
            return Submerged::default();
        }

        // Нормаль поверхности в координатах корпуса: «вверх» с точки зрения
        // лодки. При крене она наклонена, и ватерлиния в сечении — не горизонталь.
        let up_local = rotation.inverse() * Vec3::Y;

        let mut volume = 0.0_f32;
        let mut moment = Vec3::ZERO;

        for (i, section) in self.sections.iter().enumerate() {
            let dz = self.weight_at(i);
            if dz <= 0.0 {
                continue;
            }

            let center_world = position + rotation * Vec3::new(0.0, 0.0, section.z);
            let surface = water.height_at(center_world.x, center_world.z, t);

            // Условие «точка под водой» в координатах сечения:
            // (R·p).y + position.y < surface  =>  up_local·p + (position.y - surface) < 0
            let a = up_local.x;
            let b = up_local.y;
            let d = up_local.z * section.z + position.y - surface;

            let clipped = clip_half_plane(&section.outline, a, b, d);
            let area = polygon_area(&clipped);
            if area <= 0.0 {
                continue;
            }
            let center2 = polygon_centroid(&clipped);
            let piece = area * dz;

            volume += piece;
            moment += Vec3::new(center2.x, center2.y, section.z) * piece;
        }

        if volume <= 1e-9 {
            return Submerged::default();
        }

        Submerged {
            volume_m3: volume,
            center_local: moment / volume,
            force_n: water.density * GRAVITY * volume,
        }
    }

    /// Продольный вес сечения: половина расстояния до соседей (трапеции).
    fn weight_at(&self, i: usize) -> f32 {
        if self.sections.len() < 2 {
            return 0.0;
        }
        let z = self.sections[i].z;
        let prev = if i == 0 { z } else { self.sections[i - 1].z };
        let next = if i + 1 == self.sections.len() {
            z
        } else {
            self.sections[i + 1].z
        };
        0.5 * (next - prev)
    }
}

/// Площадь многоугольника со знаком (против часовой — положительная).
fn polygon_area(poly: &[Vec2]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f32;
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        sum += p.x * q.y - q.x * p.y;
    }
    0.5 * sum
}

/// Центр тяжести многоугольника.
fn polygon_centroid(poly: &[Vec2]) -> Vec2 {
    if poly.len() < 3 {
        return poly.first().copied().unwrap_or(Vec2::ZERO);
    }
    let mut double_area = 0.0_f32;
    let mut acc = Vec2::ZERO;
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let cross = p.x * q.y - q.x * p.y;
        double_area += cross;
        acc += (p + q) * cross;
    }
    if double_area.abs() < 1e-12 {
        return poly[0];
    }
    acc / (3.0 * double_area)
}

/// Отсечь многоугольник полуплоскостью `a*x + b*y + d <= 0` (Сазерленд—Ходжман).
fn clip_half_plane(poly: &[Vec2], a: f32, b: f32, d: f32) -> Vec<Vec2> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let value = |p: Vec2| a * p.x + b * p.y + d;

    let mut out = Vec::with_capacity(poly.len() + 4);
    let mut prev = *poly.last().unwrap();
    let mut prev_value = value(prev);
    let mut prev_inside = prev_value <= 0.0;

    for &cur in poly {
        let cur_value = value(cur);
        let cur_inside = cur_value <= 0.0;

        if cur_inside != prev_inside {
            let denom = prev_value - cur_value;
            if denom.abs() > 1e-9 {
                let s = prev_value / denom;
                out.push(prev + (cur - prev) * s);
            }
        }
        if cur_inside {
            out.push(cur);
        }

        prev = cur;
        prev_value = cur_value;
        prev_inside = cur_inside;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SEA_WATER_DENSITY;

    fn flat() -> Water {
        Water::flat()
    }

    #[test]
    fn clipping_a_square_in_half() {
        let poly = vec![
            Vec2::new(-1.0, -1.0),
            Vec2::new(1.0, -1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(-1.0, 1.0),
        ];
        let clipped = clip_half_plane(&poly, 0.0, 1.0, 0.0); // y <= 0
        assert!((polygon_area(&clipped) - 2.0).abs() < 1e-6);
        let c = polygon_centroid(&clipped);
        assert!(c.y < -0.4, "centroid {:?}", c);
    }

    #[test]
    fn half_submerged_box_gives_half_volume() {
        let hull = Hull::box_hull(10.0, 2.0, 2.0, 32);
        let s = hull.submerged(&flat(), Vec3::ZERO, Quat::IDENTITY, 0.0);

        assert!((s.volume_m3 - 20.0).abs() < 0.05, "volume {}", s.volume_m3);
        assert!(
            (s.center_local.y + 0.5).abs() < 0.02,
            "center {:?}",
            s.center_local
        );
        assert!(s.center_local.x.abs() < 1e-3);
        assert!(s.center_local.z.abs() < 0.05);

        let expected = SEA_WATER_DENSITY * GRAVITY * 20.0;
        assert!((s.force_n - expected).abs() / expected < 1e-3);
    }

    #[test]
    fn dry_hull_has_no_buoyancy() {
        let hull = Hull::box_hull(10.0, 2.0, 2.0, 16);
        let s = hull.submerged(&flat(), Vec3::new(0.0, 5.0, 0.0), Quat::IDENTITY, 0.0);
        assert_eq!(s.volume_m3, 0.0);
        assert_eq!(s.force_n, 0.0);
    }

    #[test]
    fn fully_submerged_box() {
        let hull = Hull::box_hull(10.0, 2.0, 2.0, 16);
        let s = hull.submerged(&flat(), Vec3::new(0.0, -5.0, 0.0), Quat::IDENTITY, 0.0);
        assert!((s.volume_m3 - 40.0).abs() < 0.1, "volume {}", s.volume_m3);
        assert!(
            s.center_local.length() < 0.05,
            "center {:?}",
            s.center_local
        );
    }

    #[test]
    fn roll_keeps_volume_but_shifts_center_sideways() {
        let hull = Hull::box_hull(10.0, 2.0, 2.0, 32);
        let roll = Quat::from_rotation_z(30_f32.to_radians());
        let s = hull.submerged(&flat(), Vec3::ZERO, roll, 0.0);

        // Квадрат симметричен: ватерлиния через центр делит площадь пополам.
        assert!((s.volume_m3 - 20.0).abs() < 0.1, "volume {}", s.volume_m3);
        // А центр величины уезжает в сторону накренённого борта.
        assert!(s.center_local.x.abs() > 0.1, "center {:?}", s.center_local);
    }

    #[test]
    fn pitch_moves_center_towards_stern() {
        let hull = Hull::box_hull(10.0, 2.0, 2.0, 32);
        let pitch = Quat::from_rotation_x(10_f32.to_radians());
        let s = hull.submerged(&flat(), Vec3::ZERO, pitch, 0.0);

        assert!((s.volume_m3 - 20.0).abs() < 0.1, "volume {}", s.volume_m3);
        // Дифферент на корму: центр величины смещается к +Z.
        assert!(s.center_local.z > 0.5, "center {:?}", s.center_local);
    }

    #[test]
    fn weights_integrate_to_hull_length() {
        let hull = Hull::box_hull(10.0, 2.0, 2.0, 32);
        let total: f32 = (0..hull.sections().len()).map(|i| hull.weight_at(i)).sum();
        assert!((total - 10.0).abs() < 1e-4, "total {}", total);
    }

    #[test]
    fn tapered_box_volume_matches_documented_displacement() {
        // Корпус-заготовка VIIB: 66,5 × 6,2 × 4,8 м, сужение sin³.
        let hull = Hull::tapered_box(66.5, 6.2, 4.8, 3.0, 33);
        let displaced_t = hull.volume_m3() * SEA_WATER_DENSITY / 1000.0;
        // Документированное подводное водоизмещение — 857 т.
        assert!(
            (displaced_t - 857.0).abs() / 857.0 < 0.03,
            "водоизмещение заготовки {displaced_t:.0} т"
        );
    }

    #[test]
    fn extents_read_from_sections() {
        let hull = Hull::tapered_box(10.0, 2.0, 3.0, 3.0, 17);
        let extents = hull.extents();
        assert!((extents.height() - 3.0).abs() < 1e-6);
        assert!(extents.mid_y().abs() < 1e-6);
        // Полуширина в середине чуть меньше полной: на 17 сечениях пик
        // синуса приходится ровно между шпангоутами.
        assert!(
            (0.5..=1.0 + 1e-6).contains(&extents.half_width),
            "полуширина {}",
            extents.half_width
        );
    }
}
