//! Автопилоты: глубина через дифферент и рули, курс — вертикальным рулём.
//!
//! Здесь нет «магии»: два каскада ПД-регуляторов и грубая команда по балласту.
//! Каскады нужны потому, что руль глубины управляет **дифферентом**, а глубиной
//! лодка выходит на него уже сама — так же, как на настоящей лодке.
//!
//! Знаки (проверены тестами `cargo test`):
//! * дифферент плюс — нос вверх;
//! * руль глубины плюс — нос вверх;
//! * крен плюс — правый борт вверх;
//! * курс плюс — вправо, авторулевой принимает курс в радианах.

use crate::boat::{Boat, Controls};
use crate::water::Water;

/// Привести угол к диапазону −π..π.
pub fn wrap_pi(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// ПД-автопилот глубины.
///
/// Управление двухкаскадное, как у настоящего вахтенного: сначала ошибка
/// глубины превращается в **желаемую скорость** изменения глубины, потом
/// ошибка скорости — в дифферент, и только потом дифферент — в угол рулей.
/// Так регулятор не «разгоняет» лодку на большой ошибке: скорость ограничена.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthAutopilot {
    /// Куда идём, м по килю (плюс — под воду).
    pub target_depth_m: f32,
    /// Ускорение торможения в профиле подхода к глубине, м/с².
    pub brake_mps2: f32,
    /// Предельная скорость изменения глубины, м/с.
    pub max_sink_rate_mps: f32,
    /// Заданный дифферент на метр в секунду ошибки скорости, рад/(м/с).
    pub kp_pitch_per_mps: f32,
    /// Руль на радиан ошибки дифферента.
    pub kp_plane: f32,
    /// Руль на радиан в секунду угловой скорости.
    pub kd_plane: f32,
    /// Предел заданного дифферента, рад.
    pub max_pitch_cmd_rad: f32,
    /// Интеграл ошибки глубины, м·с: убирает постоянный сдвиг, который даёт
    /// перекачка воды или неточная нейтральность.
    pub integral_m_s: f32,
    /// Интегральный коэффициент, м/с на метр·секунду.
    pub ki_sink_per_m_s: f32,
    /// Цистерна быстрого погружения включена в работу (лодка у поверхности).
    pub negative_armed: bool,
    /// Ходовой режим: без хода рули глубины бесполезны.
    pub cruise_throttle: f32,
    /// Перекачка дифферентных, −1..1: плюс — вода в нос.
    pub trim: f32,
}

impl DepthAutopilot {
    pub fn new(target_depth_m: f32) -> Self {
        Self {
            target_depth_m,
            brake_mps2: 0.02,
            max_sink_rate_mps: 1.0,
            kp_pitch_per_mps: 0.4,
            kp_plane: 1.2,
            kd_plane: 4.0,
            max_pitch_cmd_rad: 15_f32.to_radians(),
            integral_m_s: 0.0,
            ki_sink_per_m_s: 0.0005,
            negative_armed: false,
            cruise_throttle: 0.7,
            trim: 0.0,
        }
    }

    /// Что приказать исполнительным механизмам прямо сейчас.
    pub fn update(&mut self, boat: &Boat, water: &Water, dt: f32) -> Controls {
        let depth = boat.depth(water);
        // Приказ «всплыть» — это нулевая глубина, а лодка на поверхности стоит
        // на осадке. Поэтому на всплытии дифферент не задаём: иначе регулятор
        // будет вечно толкать нос вниз, догоняя недостижимый ноль.
        let surfacing = self.target_depth_m <= 1.0;
        let error = if surfacing {
            0.0
        } else {
            self.target_depth_m - depth
        };
        // Вертикальная скорость: плюс — вниз, как и глубина. Плюс упреждение
        // по дифференту: если лодка уже валится носом, скорость ещё вырастет.
        // Без этого упреждения контур раскачивается с периодом в минуты.
        let sink_rate = -boat.velocity.y - boat.forward_speed_mps() * boat.angular_velocity.x;

        // Интеграл подтягивает постоянный сдвиг: перекачка воды, неточная
        // нейтральность, солёность. Ограничен, чтобы не «накрутиться».
        self.integral_m_s = (self.integral_m_s + error * dt).clamp(-300.0, 300.0);

        // Каскад 1: глубина → желаемая скорость. Скорость не просто
        // ограничена, а задаётся профилем торможения: чем ближе цель, тем
        // тише ход. Иначе лодка приходит на глубину «на полном» и проскакивает.
        let brake = if error >= 0.0 { 1.0 } else { -1.0 };
        let braking_speed = (2.0 * self.brake_mps2 * error.abs()).sqrt();
        let sink_cmd = (brake * braking_speed.min(self.max_sink_rate_mps)
            + self.ki_sink_per_m_s * self.integral_m_s)
            .clamp(-self.max_sink_rate_mps, self.max_sink_rate_mps);

        // Каскад 2: скорость → дифферент. Тонем быстрее, чем надо, — нос вверх.
        let pitch_cmd = (self.kp_pitch_per_mps * (sink_rate - sink_cmd))
            .clamp(-self.max_pitch_cmd_rad, self.max_pitch_cmd_rad);

        // Каскад 3: дифферент → угол рулей.
        let pitch_error = pitch_cmd - boat.pitch_rad();
        let plane = (self.kp_plane * pitch_error - self.kd_plane * boat.angular_velocity.x)
            .clamp(-25_f32.to_radians(), 25_f32.to_radians());

        // Цистерна быстрого погружения нужна только на «отрыве» от поверхности.
        // Как только лодка ушла в воду, глубину держат рули, а не балласт:
        // постоянное переключение ±8 т само раскачивало бы контур.
        let hull_height = boat.params.hull.extents().height();
        if depth < hull_height {
            self.negative_armed = true;
        } else if depth > 1.5 * hull_height {
            self.negative_armed = false;
        }

        // Ход — это ещё и власть над глубиной: подъёмная сила рулей растёт
        // квадратом хода, а перекачка воды в нос создаёт момент, который рулям
        // надо перебороть. В такой ситуации вахтенный добавляет обороты, а не
        // крутит руль до упора: на 8 узлах полной перекачки уже не хватает.
        let boost = (error.abs() / 5.0).clamp(0.0, 1.0);
        let throttle = self.cruise_throttle + boost * (1.0 - self.cruise_throttle);

        Controls {
            throttle,
            dive_plane: plane,
            rudder: 0.0,
            trim: self.trim,
            // Балласт — грубо: идём глубже метра — заполняем, всплываем — продуваем.
            // Точность глубины держат рули, а не цистерны.
            main_ballast: if surfacing { 0.0 } else { 1.0 },
            negative_tank: if !surfacing && self.negative_armed && error > 3.0 {
                1.0
            } else {
                0.0
            },
        }
    }
}

/// Авторулевой: угол вертикального руля на заданный курс.
///
/// Плюс — поворот вправо, поэтому ошибка курса и угловая скорость входят
/// с разными знаками: `ω_y` положительна при повороте влево.
pub fn heading_rudder(boat: &Boat, target_heading_rad: f32) -> f32 {
    const KP: f32 = 1.2;
    const KD: f32 = 2.0;
    let error = wrap_pi(target_heading_rad - boat.heading_rad());
    (KP * error + KD * boat.angular_velocity.y).clamp(-30_f32.to_radians(), 30_f32.to_radians())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_keeps_angles_small() {
        assert!((wrap_pi(3.5) - (3.5 - std::f32::consts::TAU)).abs() < 1e-5);
        assert!((wrap_pi(-3.5) + (3.5 - std::f32::consts::TAU)).abs() < 1e-5);
        assert!((wrap_pi(0.5) - 0.5).abs() < 1e-5);
        assert!((wrap_pi(std::f32::consts::TAU + 0.25) - 0.25).abs() < 1e-4);
    }
}
