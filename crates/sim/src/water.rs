//! Вода — единственный источник истины о поверхности моря.
//!
//! И физика, и рендер обязаны брать высоту поверхности отсюда. Пока это
//! плоскость, но интерфейс сразу рассчитан на волны: высота зависит от `(x, z, t)`.
//! В M4 здесь появится сумма синусоид, и рендер будет считать ту же функцию —
//! расхождения «физическая вода ≠ видимая вода» не будет по построению.

use glam::Vec3;

use crate::SEA_WATER_DENSITY;

/// Море: средний уровень, плотность и (позже) волны.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Water {
    /// Средний уровень поверхности, м.
    pub mean_level: f32,
    /// Плотность, кг/м³.
    pub density: f32,
}

impl Default for Water {
    fn default() -> Self {
        Self::flat()
    }
}

impl Water {
    /// Плоское море на уровне `y = 0` с плотностью морской воды.
    pub const fn flat() -> Self {
        Self {
            mean_level: 0.0,
            density: SEA_WATER_DENSITY,
        }
    }

    pub fn new(mean_level: f32, density: f32) -> Self {
        Self {
            mean_level,
            density,
        }
    }

    /// Высота поверхности в мировых координатах `(x, z)` в момент `t`.
    #[inline]
    pub fn height_at(&self, _x: f32, _z: f32, _t: f32) -> f32 {
        self.mean_level
    }

    /// Глубина точки: положительна под водой, отрицательна над водой.
    #[inline]
    pub fn depth_at(&self, point: Vec3, t: f32) -> f32 {
        self.height_at(point.x, point.z, t) - point.y
    }

    /// Точка под водой?
    #[inline]
    pub fn is_submerged(&self, point: Vec3, t: f32) -> bool {
        self.depth_at(point, t) > 0.0
    }

    /// Единичная нормаль поверхности в точке (пока строго вверх).
    #[inline]
    pub fn normal_at(&self, _x: f32, _z: f32, _t: f32) -> Vec3 {
        Vec3::Y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_surface_is_zero() {
        let w = Water::flat();
        assert_eq!(w.height_at(123.0, -45.0, 9.0), 0.0);
        assert_eq!(w.normal_at(0.0, 0.0, 0.0), Vec3::Y);
    }

    #[test]
    fn depth_is_positive_below_surface() {
        let w = Water::flat();
        assert!(w.depth_at(Vec3::new(0.0, -5.0, 0.0), 0.0) > 0.0);
        assert!(w.depth_at(Vec3::new(0.0, 5.0, 0.0), 0.0) < 0.0);
        assert!(w.is_submerged(Vec3::new(0.0, -0.001, 0.0), 0.0));
        assert!(!w.is_submerged(Vec3::new(0.0, 0.001, 0.0), 0.0));
    }
}
