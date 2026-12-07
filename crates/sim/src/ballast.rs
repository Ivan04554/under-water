//! Балласт: вода в цистернах как вес, а не как «процент погружения».
//!
//! Главные цистерны распределены по шпангоутам вдоль корпуса: каждая добавляет
//! массу **в своей точке**, поэтому затопление носовых и кормовых цистерн даёт
//! разные моменты. Именно этого не хватало прототипу, где вся вода считалась
//! в одной точке, — отсюда и дифферент 85°.
//!
//! Дифферентные (Regelzelle) — пара цистерн в носу и корме: вода в них не
//! добавляется, а **перекачивается**, поэтому их суммарная масса постоянна,
//! а момент меняется.
//!
//! Чего здесь нет и почему:
//! * цистерны быстрого погружения (Schnelltauchzelle) — это геймплей поздних
//!   лодок, в M1 не нужна;
//! * сжатый воздух и его расход на продувание — M6, вместе с расходом топлива.

use glam::Vec3;

use crate::SEA_WATER_DENSITY;

/// Тип цистерны.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TankKind {
    /// Главный балласт: заполняется на погружение, продувается на всплытие.
    Main,
    /// Дифферентная: вода перекачивается между носовой и кормовой.
    Trim,
    /// Быстрого погружения (Schnelltauchzelle): короткий «минус», чтобы
    /// нейтральная лодка не залипала на поверхности. Продувается на глубине.
    Negative,
}

/// Одна цистерна.
#[derive(Debug, Clone, PartialEq)]
pub struct Tank {
    /// Имя для интерфейса и отладки.
    pub name: String,
    pub kind: TankKind,
    /// Полный объём, м³.
    pub capacity_m3: f32,
    /// Заполнение, 0..1.
    pub fill: f32,
    /// Центр цистерны в координатах корпуса, м.
    pub center_local: Vec3,
}

impl Tank {
    /// Сколько воды сейчас, м³.
    pub fn water_m3(&self) -> f32 {
        self.capacity_m3 * self.fill.clamp(0.0, 1.0)
    }

    /// Масса воды, кг.
    pub fn water_kg(&self) -> f32 {
        self.water_m3() * SEA_WATER_DENSITY
    }
}

/// Балластная система лодки.
#[derive(Debug, Clone)]
pub struct Ballast {
    tanks: Vec<Tank>,
    main_target: f32,
    trim_target: f32,
    negative_target: f32,
    /// Время заполнения главного балласта с нуля до полного, с.
    pub flood_time_s: f32,
    /// Время продувания главного балласта, с.
    pub blow_time_s: f32,
    /// Производительность перекачки между дифферентными, м³/с.
    pub pump_rate_m3_s: f32,
}

impl Ballast {
    /// Разложить балласт по шпангоутам.
    ///
    /// * `length` — длина корпуса, м;
    /// * `main_m3` — полный объём главного балласта, м³;
    /// * `trim_m3` — суммарный объём пары дифферентных, м³;
    /// * `center_y` — высота центров цистерн в координатах корпуса, м;
    /// * `center_z` — продольный центр раскладки (центр величины корпуса), м:
    ///   цистерны ставятся симметрично вокруг него, а не вокруг миделя, иначе
    ///   балласт сам создаёт дифферент;
    /// * `main_count` — на сколько цистерн делить главный балласт.
    pub fn distributed(
        length: f32,
        main_m3: f32,
        trim_m3: f32,
        center_y: f32,
        center_z: f32,
        main_count: usize,
    ) -> Self {
        let main_count = main_count.max(1);
        let mut tanks = Vec::with_capacity(main_count + 2);

        // Главные цистерны — равномерно по средней части корпуса: в оконечностях
        // места нет, обводы там тонкие.
        let span = 0.7 * length;
        for i in 0..main_count {
            let s = if main_count == 1 {
                0.5
            } else {
                i as f32 / (main_count - 1) as f32
            };
            let z = center_z - 0.5 * span + span * s;
            tanks.push(Tank {
                name: format!("главная №{}", i + 1),
                kind: TankKind::Main,
                capacity_m3: main_m3 / main_count as f32,
                fill: 0.0,
                center_local: Vec3::new(0.0, center_y, z),
            });
        }

        // Дифферентные — в носу и корме, по половине объёма, заполнены наполовину:
        // так есть куда перекачивать в обе стороны.
        if trim_m3 > 0.0 {
            for (name, z) in [
                ("носовая", center_z - 0.42 * length),
                ("кормовая", center_z + 0.42 * length),
            ] {
                tanks.push(Tank {
                    name: name.to_owned(),
                    kind: TankKind::Trim,
                    capacity_m3: trim_m3 * 0.5,
                    fill: 0.5,
                    center_local: Vec3::new(0.0, center_y, z),
                });
            }
        }

        Self {
            tanks,
            main_target: 0.0,
            trim_target: 0.0,
            negative_target: 0.0,
            flood_time_s: 20.0,
            blow_time_s: 20.0,
            // Носовая цистерна 3 м³ перекачивается за минуту — так вода
            // действительно успевает быть «медленной» на фоне рулей.
            pump_rate_m3_s: 0.05,
        }
    }

    /// Добавить цистерну быстрого погружения, м³. Она одна и в середине корпуса.
    pub fn with_negative_tank(mut self, capacity_m3: f32) -> Self {
        if capacity_m3 > 0.0 {
            let y = self
                .tanks
                .first()
                .map(|tank| tank.center_local.y)
                .unwrap_or(0.0);
            self.tanks.push(Tank {
                name: "быстрого погружения".to_owned(),
                kind: TankKind::Negative,
                capacity_m3,
                fill: 0.0,
                center_local: Vec3::new(0.0, y, 0.0),
            });
        }
        self
    }

    pub fn tanks(&self) -> &[Tank] {
        &self.tanks
    }

    /// Среднее заполнение главного балласта, 0..1.
    pub fn main_fill(&self) -> f32 {
        let mut sum = 0.0;
        let mut count = 0;
        for tank in &self.tanks {
            if tank.kind == TankKind::Main {
                sum += tank.fill;
                count += 1;
            }
        }
        if count == 0 { 0.0 } else { sum / count as f32 }
    }

    /// Куда стремимся заполнить главный балласт.
    pub fn main_target(&self) -> f32 {
        self.main_target
    }

    /// Куда стремимся перекачать дифферентные: плюс — в нос.
    pub fn trim_target(&self) -> f32 {
        self.trim_target
    }

    /// Приказ по главному балласту: 0 — продуть, 1 — заполнить.
    pub fn set_main_target(&mut self, target: f32) {
        self.main_target = target.clamp(0.0, 1.0);
    }

    /// Приказ на перекачку: 0 — поровну, плюс — в нос, минус — в корму.
    pub fn set_trim_target(&mut self, target: f32) {
        self.trim_target = target.clamp(-1.0, 1.0);
    }

    /// Приказ по цистерне быстрого погружения: 0 — продуть, 1 — заполнить.
    pub fn set_negative_target(&mut self, target: f32) {
        self.negative_target = target.clamp(0.0, 1.0);
    }

    /// Заполнение цистерны быстрого погружения, 0..1.
    pub fn negative_fill(&self) -> f32 {
        self.tanks
            .iter()
            .find(|tank| tank.kind == TankKind::Negative)
            .map(|tank| tank.fill)
            .unwrap_or(0.0)
    }

    /// Подвинуть воду к приказам. Скорости разные: продувать быстрее,
    /// перекачивать — медленнее всего.
    pub fn update(&mut self, dt: f32) {
        let main_target = self.main_target;
        let trim_target = self.trim_target;
        let negative_target = self.negative_target;
        let flood_time = self.flood_time_s.max(0.1);
        let blow_time = self.blow_time_s.max(0.1);
        let pump_m3 = self.pump_rate_m3_s.max(0.0) * dt;

        for tank in &mut self.tanks {
            let desired = match tank.kind {
                TankKind::Main => main_target,
                TankKind::Negative => negative_target,
                // Нос — это −Z, корма — +Z.
                TankKind::Trim if tank.center_local.z < 0.0 => 0.5 * (1.0 + trim_target),
                TankKind::Trim => 0.5 * (1.0 - trim_target),
            };
            let towards = desired - tank.fill;
            if towards == 0.0 {
                continue;
            }
            let step = match tank.kind {
                // Воду быстрого погружения принимают и продувают быстро.
                TankKind::Negative => dt / 8.0,
                TankKind::Main => dt / if towards > 0.0 { flood_time } else { blow_time },
                TankKind::Trim => pump_m3 / tank.capacity_m3.max(1e-3),
            };
            let delta = towards.abs().min(step);
            tank.fill = (tank.fill + delta.copysign(towards)).clamp(0.0, 1.0);
        }
    }

    /// Перекачать дифферентные цистерны.
    ///
    /// `amount` в −1..1: плюс — вода уходит в нос, минус — в корму.
    /// Суммарная масса не меняется: это перекачка, а не приём воды.
    pub fn set_trim(&mut self, amount: f32) {
        let amount = amount.clamp(-1.0, 1.0);
        self.trim_target = amount;
        for tank in &mut self.tanks {
            if tank.kind != TankKind::Trim {
                continue;
            }
            // Нос — это −Z, корма — +Z.
            tank.fill = if tank.center_local.z < 0.0 {
                0.5 * (1.0 + amount)
            } else {
                0.5 * (1.0 - amount)
            };
        }
    }

    /// Текущая перекачка: плюс — нос тяжелее.
    pub fn trim(&self) -> f32 {
        let (mut bow, mut stern) = (None, None);
        for tank in &self.tanks {
            if tank.kind == TankKind::Trim {
                if tank.center_local.z < 0.0 {
                    bow = Some(tank.fill);
                } else {
                    stern = Some(tank.fill);
                }
            }
        }
        match (bow, stern) {
            (Some(bow), Some(stern)) => bow - stern,
            _ => 0.0,
        }
    }

    /// Сколько всего воды в цистернах, м³.
    pub fn water_volume_m3(&self) -> f32 {
        self.tanks.iter().map(Tank::water_m3).sum()
    }

    /// Масса воды в цистернах, кг.
    pub fn water_kg(&self) -> f32 {
        self.water_volume_m3() * SEA_WATER_DENSITY
    }

    /// Центр массы воды в координатах корпуса, м.
    pub fn water_center_local(&self) -> Vec3 {
        let mut mass = 0.0;
        let mut moment = Vec3::ZERO;
        for tank in &self.tanks {
            let m = tank.water_kg();
            mass += m;
            moment += tank.center_local * m;
        }
        if mass <= 0.0 {
            Vec3::ZERO
        } else {
            moment / mass
        }
    }

    /// Полный объём всех цистерн, м³.
    pub fn capacity_m3(&self) -> f32 {
        self.tanks.iter().map(|tank| tank.capacity_m3).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ballast() -> Ballast {
        Ballast::distributed(67.1, 100.0, 6.0, -0.5, 0.0, 5)
    }

    #[test]
    fn main_tanks_are_spread_along_the_hull() {
        let b = ballast();
        let main: Vec<&Tank> = b
            .tanks()
            .iter()
            .filter(|t| t.kind == TankKind::Main)
            .collect();
        assert_eq!(main.len(), 5);
        // Нос первым, корма последней — вода распределена по шпангоутам.
        assert!(main[0].center_local.z < main[4].center_local.z);
        let total: f32 = main.iter().map(|t| t.capacity_m3).sum();
        assert!((total - 100.0).abs() < 1e-3, "total {total}");
    }

    #[test]
    fn flooding_takes_documented_time() {
        let mut b = ballast();
        b.flood_time_s = 20.0;
        b.set_main_target(1.0);
        for _ in 0..600 {
            b.update(1.0 / 60.0);
        }
        assert!((b.main_fill() - 0.5).abs() < 0.02, "fill {}", b.main_fill());
        for _ in 0..600 {
            b.update(1.0 / 60.0);
        }
        assert!((b.main_fill() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn blowing_has_its_own_slower_rate() {
        let mut b = ballast();
        b.blow_time_s = 40.0;
        b.set_main_target(1.0);
        for _ in 0..3000 {
            b.update(1.0 / 60.0);
        }
        assert!((b.main_fill() - 1.0).abs() < 1e-3);

        b.set_main_target(0.0);
        for _ in 0..1500 {
            b.update(1.0 / 60.0);
        }
        // 25 с из 40 — продуто примерно 0,62.
        assert!(
            (b.main_fill() - 0.38).abs() < 0.05,
            "fill {}",
            b.main_fill()
        );
    }

    #[test]
    fn trim_transfer_moves_water_without_changing_mass() {
        let mut b = ballast();
        let before = b.water_kg();
        b.set_trim(1.0);
        assert!((b.water_kg() - before).abs() < 1e-2, "масса уплыла");
        assert!(b.trim() > 0.9, "trim {}", b.trim());
        assert!(b.water_center_local().z < 0.0, "вода не ушла в нос");

        b.set_trim(-1.0);
        assert!(b.trim() < -0.9);
        assert!(b.water_center_local().z > 0.0, "вода не ушла в корму");
    }

    #[test]
    fn trim_water_moves_the_center_by_metres() {
        let mut b = ballast();
        let neutral = b.water_center_local();
        b.set_trim(0.8);
        assert!(
            b.water_center_local().z < neutral.z - 1.0,
            "центр воды почти не сдвинулся"
        );
    }

    #[test]
    fn negative_tank_floods_quickly_without_touching_main_ballast() {
        let mut b = ballast().with_negative_tank(8.0);
        let main_before = b.main_fill();
        let capacity = b.capacity_m3();

        b.set_negative_target(1.0);
        for _ in 0..600 {
            b.update(1.0 / 60.0);
        }
        assert!(
            (b.negative_fill() - 1.0).abs() < 1e-3,
            "за 10 с не заполнилась: {}",
            b.negative_fill()
        );
        assert_eq!(b.main_fill(), main_before, "главный балласт не трогали");

        b.set_negative_target(0.0);
        for _ in 0..600 {
            b.update(1.0 / 60.0);
        }
        assert!(b.negative_fill() < 1e-3, "не продулась");
        assert!((b.capacity_m3() - capacity).abs() < 1e-3);
    }
}
