//! Орбита камеры вокруг лодки: математика, общая для двух окон.
//!
//! Следящая камера главного окна и камера окна осмотра крутят лодку одинаково:
//! та же чувствительность, тот же шаг колеса, тот же смысл углов. Две копии
//! этой математики в разных модулях разъехались бы в поведении — пришлось бы
//! вспоминать, почему в одном окне мышь «быстрее», чем в другом.
//!
//! Углы: азимут отсчитывается от кормы (0 — камера за кормой, π/2 — справа,
//! π — перед носом), возвышение — от горизонта, дистанция — в долях длины
//! корпуса. Поэтому кадр не зависит от размера лодки: 20-метровый Holland VI
//! и 66-метровая VIIB занимают его одинаково.

use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;

/// Чувствительность орбиты, радиан на пиксель хода мыши.
pub const SENSITIVITY: f32 = 0.006;
/// Предел возвышения: выше 1,45 рад (83°) `looking_at` с осью Y даёт
/// вырожденный кадр — камера висит ровно над лодкой, и вектор «вверх» не
/// определён.
pub const MAX_PITCH: f32 = 1.45;

/// Смещение камеры от точки взгляда по азимуту, возвышению и дистанции.
pub fn orbit_offset(yaw: f32, pitch: f32, distance: f32, length: f32) -> Vec3 {
    let radius = distance * length;
    let horizontal = radius * pitch.cos();
    Vec3::new(
        horizontal * yaw.sin(),
        radius * pitch.sin(),
        horizontal * yaw.cos(),
    )
}

/// Повернуть готовое смещение на прибавки азимута и возвышения.
///
/// Ракурс `--view` хранится вектором, а не углами, и это не случайно: при
/// нулевых прибавках `turn` возвращает ровно тот же вектор, поэтому кадр
/// `--view` не сдвигается от того, что камерой стало можно управлять мышью.
/// Пересчёт «вектор → углы → вектор» дал бы ошибку в микрометры, а снимки
/// для приёмки обводов сверяются с точностью до пикселя.
pub fn turn(offset: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let turned = Quat::from_rotation_y(yaw) * offset;
    let horizontal = Vec3::new(turned.x, 0.0, turned.z);
    if pitch == 0.0 || horizontal.length_squared() < 1e-12 {
        return turned;
    }
    // Ось — горизонталь, перпендикулярная смещению: вращение идёт в
    // вертикальной плоскости, проходящей через камеру и лодку, поэтому
    // возвышение складывается с исходным, а азимут не меняется.
    let axis = horizontal.cross(Vec3::Y).normalize();
    Quat::from_axis_angle(axis, pitch) * turned
}

/// Шаг колеса в долях дистанции.
///
/// X11 отдаёт прокрутку строками, Wayland — пикселями: один и тот же шаг на
/// двух бэкендах скачет в разы. Окна на этой машине перепроверялись на обоих.
pub fn scroll_step(unit: MouseScrollUnit) -> f32 {
    match unit {
        MouseScrollUnit::Line => 0.12,
        MouseScrollUnit::Pixel => 0.004,
    }
}

/// Мышь и клавиши одним пакетом: у систем орбиты иначе восемь параметров,
/// а clippy справедливо ругается после семи.
#[derive(SystemParam)]
pub struct OrbitInput<'w> {
    pub keys: Res<'w, ButtonInput<KeyCode>>,
    pub buttons: Res<'w, ButtonInput<MouseButton>>,
    pub motion: Res<'w, AccumulatedMouseMotion>,
    pub scroll: Res<'w, AccumulatedMouseScroll>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    const LENGTH: f32 = 66.5;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn beam_offset_points_along_the_side() {
        let offset = orbit_offset(FRAC_PI_2, 0.0, 1.0, LENGTH);
        assert!(close(offset.x, LENGTH), "борт смотрит не по +X: {offset:?}");
        assert!(close(offset.y, 0.0) && close(offset.z, 0.0), "{offset:?}");
    }

    #[test]
    fn stern_and_bow_sit_on_the_axis() {
        // Корма — за кормой (+Z), нос — перед носом (−Z): так же, как ракурсы
        // `--view`, иначе ракурсы двух камер не совпадут.
        let stern = orbit_offset(0.0, 0.0, 1.0, LENGTH);
        assert!(close(stern.x, 0.0) && close(stern.z, LENGTH), "{stern:?}");

        let bow = orbit_offset(PI, 0.0, 1.0, LENGTH);
        assert!(close(bow.x, 0.0) && close(bow.z, -LENGTH), "{bow:?}");
    }

    #[test]
    fn distance_is_measured_in_hull_lengths() {
        // Кадр не зависит от размера лодки: метры приходят только через длину.
        let small = orbit_offset(0.9, 0.22, 1.05, 20.0);
        let big = orbit_offset(0.9, 0.22, 1.05, 66.5);
        assert!(close(big.length() / small.length(), 66.5 / 20.0));
    }

    #[test]
    fn zenith_keeps_the_view_defined() {
        // На предельном возвышении вертикаль кадра ещё различима: камера
        // смещена по горизонтали, а не висит ровно над лодкой.
        let offset = orbit_offset(0.0, MAX_PITCH, 1.0, LENGTH);
        let horizontal = (offset.x * offset.x + offset.z * offset.z).sqrt();
        assert!(
            horizontal > 0.05 * LENGTH,
            "камера почти в зените: {offset:?}"
        );
        assert!(offset.y > 0.0);
    }

    #[test]
    fn idle_turn_keeps_the_view_untouched() {
        // Ноль по мыши — кадр `--view` не должен сдвинуться ни на пиксель.
        let base = Vec3::new(0.50, 0.32, 0.85) * LENGTH;
        assert_eq!(turn(base, 0.0, 0.0), base);
    }

    #[test]
    fn pitch_raises_the_camera_without_turning_it() {
        let base = Vec3::new(0.95, 0.16, 0.0) * LENGTH;
        let before = base.x.atan2(base.z);
        let after = turn(base, 0.0, 0.4);
        assert!(after.y > base.y, "камера не поднялась: {after:?}");
        // Азимут тот же: вращение в вертикальной плоскости, а не по кругу.
        assert!(close(after.x.atan2(after.z), before), "{after:?}");
        // Длина та же — орбита, а не приближение.
        assert!(close(after.length(), base.length()));
    }

    #[test]
    fn yaw_swings_the_camera_around_the_boat() {
        let base = Vec3::new(0.0, 0.32, 0.85) * LENGTH;
        let after = turn(base, FRAC_PI_2, 0.0);
        assert!(after.x > 0.5 * LENGTH, "камера не ушла на борт: {after:?}");
        assert!(close(after.z, 0.0), "{after:?}");
    }

    #[test]
    fn scroll_pixels_are_finer_than_lines() {
        // Один «щелчок» колеса в X11 — строка, в Wayland — пиксели. Шаг в
        // строках обязан быть крупнее, иначе на одном из бэкендов зум
        // приходится крутить десятками щелчков.
        let line = scroll_step(MouseScrollUnit::Line);
        let pixel = scroll_step(MouseScrollUnit::Pixel);
        assert!(line > pixel * 10.0, "шаги колеса несопоставимы");
    }
}
