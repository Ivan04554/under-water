//! Лодка как твёрдое тело: масса, инерция, плавучесть по сечениям, рули.
//!
//! Уравнения — обычные ньютоновские, но силы берутся из геометрии:
//! * вес — в центре масс (сухая лодка + вода в цистернах, каждая в своей точке);
//! * сила Архимеда — в центре величины, который считает [`Hull::submerged`];
//! * рули глубины и вертикальный руль — подъёмная сила по скоростному напору.
//!
//! Отсюда восстанавливающий момент получается сам: при крене центр величины
//! уходит в сторону, и лодка возвращается. Никаких «формул для крена» нет.
//!
//! Интегрирование — полунеявный Эйлер с подшагами не длиннее [`MAX_SUBSTEP`].
//! Силы здесь не жёсткие, поэтому схема устойчива и не копит ложную энергию.

use glam::{Quat, Vec3};

use crate::GRAVITY;
use crate::SEA_WATER_DENSITY;
use crate::ballast::Ballast;
use crate::hull::Hull;
use crate::water::Water;

/// Наибольший подшаг интегрирования, с.
pub const MAX_SUBSTEP: f32 = 1.0 / 120.0;

/// Предел скорости, м/с: страховка от разгона при ошибке в коэффициентах.
const MAX_SPEED: f32 = 20.0;
/// Предел угловой скорости, рад/с.
const MAX_SPIN: f32 = 3.0;

/// Рулевая поверхность.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    /// Площадь, м².
    pub area_m2: f32,
    /// Плечо от миделя вдоль корпуса, м.
    pub arm_m: f32,
    /// Производная подъёмной силы по углу, 1/рад.
    pub cl_per_rad: f32,
    /// Наибольший угол перекладки, рад.
    pub max_angle_rad: f32,
}

impl Plane {
    /// Подъёмная сила при заданном угле и скорости, Н.
    pub fn lift_n(&self, speed_mps: f32, angle_rad: f32) -> f32 {
        let angle = angle_rad.clamp(-self.max_angle_rad, self.max_angle_rad);
        0.5 * SEA_WATER_DENSITY
            * speed_mps
            * speed_mps
            * self.area_m2
            * self.cl_per_rad
            * angle.sin()
    }
}

/// Команды на исполнительные механизмы.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    /// Тяга, 0..1.
    pub throttle: f32,
    /// Руль глубины, рад: плюс — нос вверх.
    pub dive_plane: f32,
    /// Вертикальный руль, рад: плюс — корма влево.
    pub rudder: f32,
    /// Целевая перекачка дифферентных, −1..1: плюс — вода в нос.
    pub trim: f32,
    /// Целевое заполнение главного балласта, 0..1.
    pub main_ballast: f32,
    /// Целевое заполнение цистерны быстрого погружения, 0..1.
    pub negative_tank: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            throttle: 0.0,
            dive_plane: 0.0,
            rudder: 0.0,
            trim: 0.0,
            main_ballast: 0.0,
            negative_tank: 0.0,
        }
    }
}

/// Всё постоянное: корпус, массы, инерция, коэффициенты.
#[derive(Debug, Clone)]
pub struct BoatParams {
    pub hull: Hull,
    /// Сухая масса — корпус, механизмы, без воды в цистернах, кг.
    pub dry_mass_kg: f32,
    /// Центр массы сухой лодки в координатах корпуса, м.
    pub dry_center_local: Vec3,
    /// Моменты инерции с присоединёнными массами: (дифферент, курс, крен).
    pub inertia_kg_m2: Vec3,
    /// Сопротивление по осям корпуса: (поперёк, по вертикали, вдоль).
    pub drag_linear: Vec3,
    pub drag_quadratic: Vec3,
    /// Демпфирование вращения: (дифферент, курс, крен), Н·м·с.
    pub damping_angular: Vec3,
    /// Подъёмная сила корпуса в вертикальной плоскости, Н на (м/с)²·рад.
    pub hull_lift_plan: f32,
    /// То же в горизонтальной плоскости (дрейф/циркуляция).
    pub hull_lift_side: f32,
    /// Тяга дизелей на поверхности, Н.
    ///
    /// Подобрана из справочной скорости, а не «на глаз»: на установившемся
    /// ходу тяга равна сопротивлению, поэтому величина считается по тем же
    /// коэффициентам, что гасят лодку.
    pub thrust_surface_n: f32,
    /// Тяга электромоторов под водой, Н — тем же способом, по 8 узлам.
    pub thrust_submerged_n: f32,
    /// Кормовой руль глубины.
    pub dive_plane: Plane,
    /// Носовые рули глубины: у настоящей лодки они стоят парой впереди и
    /// работают в противофазе с кормовыми — те топят корму, эти поднимают нос.
    pub bow_plane: Plane,
    /// Вертикальный руль.
    pub rudder: Plane,
    /// Полный объём главного балласта, м³.
    pub main_ballast_m3: f32,
    /// Суммарный объём дифферентных, м³.
    pub trim_tanks_m3: f32,
    /// Объём цистерны быстрого погружения, м³.
    pub negative_tank_m3: f32,
    /// Время заполнения главного балласта, с.
    pub flood_time_s: f32,
    /// Время продувания, с.
    pub blow_time_s: f32,
}

impl BoatParams {
    /// Параметры из справочных чисел и корпуса из сечений.
    ///
    /// * `dry_mass_kg` — водоизмещение без воды в балласте;
    /// * `submerged_mass_kg` — подводное водоизмещение: оно и задаёт, сколько
    ///   воды должно быть в главном балласте, чтобы лодка стала нейтральной;
    /// * `trim_tanks_m3` — объём пары дифферентных цистерн;
    /// * `speed_surface_mps`, `speed_submerged_mps` — справочный полный ход:
    ///   из них считается тяга дизелей и электромоторов.
    ///
    /// Коэффициенты сопротивления и инерции — оценки по габаритам. Всё, что
    /// здесь «подобрано», помечено в комментариях и будет сверяться в M2.
    pub fn from_numbers(
        hull: Hull,
        dry_mass_kg: f32,
        submerged_mass_kg: f32,
        trim_tanks_m3: f32,
        speed_surface_mps: f32,
        speed_submerged_mps: f32,
    ) -> Self {
        let extents = hull.extents();
        let length = hull.length();
        let beam = 2.0 * extents.half_width;
        let height = extents.height();
        let mass = submerged_mass_kg;
        let hull_volume = hull.volume_m3();
        let centroid = hull.centroid();

        // Присоединённые массы для подводной лодки заметны: корпус тащит за собой
        // воду. Множители — типичные для тел такого удлинения.
        let inertia = Vec3::new(
            mass / 12.0 * (height * height + length * length) * 1.3, // дифферент
            mass / 12.0 * (beam * beam + length * length) * 1.3,     // курс
            mass / 12.0 * (beam * beam + height * height) * 1.2,     // крен
        )
        // Страховка от вырожденного корпуса: на ноль делить нельзя.
        .max(Vec3::splat(1.0));

        // Сопротивление: вдоль — по смоченной площади и коэффициенту трения
        // (0,006 с надстройками и оперением для 67 м корпуса), поперёк — по
        // площади с Cd ≈ 0,3.
        let wetted = 2.5 * length * beam;
        let drag_quadratic = Vec3::new(
            0.5 * SEA_WATER_DENSITY * 0.3 * length * height, // поперёк (дрейф)
            0.5 * SEA_WATER_DENSITY * 0.15 * length * beam,  // по вертикали
            0.5 * SEA_WATER_DENSITY * 0.006 * wetted,        // вдоль
        );
        let drag_linear = Vec3::new(3.0e3, 2.0e4, 2.0e2);

        // Тяга не назначается, а выводится из справочных скоростей: на
        // установившемся ходу она равна продольному сопротивлению, поэтому
        // считаем его при полном ходе и берём как наибольшую тягу. Раньше в
        // данных стояли 17,9/8 уз, но в физику не попадали — лодка ходила
        // 11 уз там, где по справочнику 8.
        let drag_along = |v: f32| drag_quadratic.z * v * v + drag_linear.z * v;
        let thrust_surface_n = drag_along(speed_surface_mps.max(0.5));
        let thrust_submerged_n = drag_along(speed_submerged_mps.max(0.5));

        // Затухание вращения подобрано по времени реакции, а не «на глаз»:
        // дифферент выходит на 15° за ~12 с, крен гасится за ~5 с, а циркуляция
        // на 30° руля — примерно 2°/с. Коэффициенты делятся на моменты инерции,
        // поэтому правило переносится на другие лодки.
        let damping_angular = inertia * Vec3::new(1.0 / 6.4, 1.0 / 5.4, 1.0 / 1.4);

        // Корпус — это крыло. На угле атаки он создаёт подъёмную силу, и именно
        // она, а не рули, уводит лодку на глубину: рули только задают дифферент.
        // CLα ≈ 0,5 на радиан по площади в плане — оценка для удлинённого тела;
        // в M2 числа будут сняты с реальных обводов.
        let lift_factor = 0.5 * SEA_WATER_DENSITY * 0.5;
        let hull_lift_plan = lift_factor * length * beam;
        let hull_lift_side = lift_factor * length * height;

        Self {
            dry_mass_kg,
            // Центр масс — над центром величины по длине и ниже него по высоте.
            //
            // * вдоль корпуса: у настоящей лодки тяжёлые механизмы расставлены
            //   так, что центр масс совпадает с центром величины. Если этого не
            //   сделать, под водой (где ватерлинии и её восстанавливающего
            //   момента нет) постоянный момент будет заваливать лодку на
            //   десятки градусов — что и случилось на первом прогоне VIIB,
            //   у которой прочный корпус смещён вперёд относительно миделя;
            // * по высоте: центр масс ниже центра величины — иначе лодка
            //   переворачивается при первом же возмущении крена. 0,42 высоты —
            //   уровень, где и стоят цистерны и механизмы.
            dry_center_local: Vec3::new(0.0, extents.bottom + 0.42 * height, centroid.z),
            inertia_kg_m2: inertia,
            drag_linear,
            drag_quadratic,
            damping_angular,
            hull_lift_plan,
            hull_lift_side,
            thrust_surface_n,
            thrust_submerged_n,
            dive_plane: Plane {
                // Кормовые горизонтальные рули, пара: ~4 м² на лодку VIIB.
                area_m2: 0.010 * length * beam,
                arm_m: 0.40 * length,
                cl_per_rad: 3.0,
                max_angle_rad: 25_f32.to_radians(),
            },
            bow_plane: Plane {
                // Носовые горизонтальные рули, пара: на VIIB они меньше кормовых
                // и стоят ближе к миделю (плечо ~0,3 длины).
                area_m2: 0.007 * length * beam,
                arm_m: 0.30 * length,
                cl_per_rad: 3.0,
                max_angle_rad: 25_f32.to_radians(),
            },
            rudder: Plane {
                area_m2: 0.025 * length * height,
                arm_m: 0.42 * length,
                cl_per_rad: 2.0,
                max_angle_rad: 30_f32.to_radians(),
            },
            // Объём главного балласта считается из геометрии корпуса, а не
            // берётся из справочника: справочное число относится к настоящей
            // лодке, а корпус-заготовка отличается от неё на доли процента.
            // Инвариант, который нам нужен: полный балласт ⇒ лодка нейтральна.
            main_ballast_m3: (hull_volume - dry_mass_kg / SEA_WATER_DENSITY - 0.5 * trim_tanks_m3)
                .max(0.0),
            trim_tanks_m3,
            // Цистерна быстрого погружения — 1 % объёма корпуса: этого хватает,
            // чтобы нейтральная лодка ушла с поверхности, и мало, чтобы она
            // «падала камнем». Продувается на глубине.
            negative_tank_m3: 0.01 * hull_volume,
            flood_time_s: 20.0,
            blow_time_s: 20.0,
            hull,
        }
    }

    /// Тяга по заполнению главного балласта.
    ///
    /// Дизель работает, пока палуба сухая: с заполнением балласта он уступает
    /// место электромоторам. Переход плавный (заполнение идёт десятки секунд),
    /// поэтому тяга не прыгает в момент «под водой / на воде», а перетекает из
    /// 270 кН в 54 кН — иначе лодка получала бы пинок посреди погружения.
    pub fn thrust_n(&self, main_fill: f32) -> f32 {
        // Полный переход в интервале 15…60 % заполнения: к 60 % рубка уже под
        // водой и дизеля заглушены, к 15 % палуба ещё на воздухе.
        let t = ((main_fill - 0.15) / 0.45).clamp(0.0, 1.0);
        let blend = t * t * (3.0 - 2.0 * t);
        self.thrust_surface_n * (1.0 - blend) + self.thrust_submerged_n * blend
    }
}

/// Состояние лодки в мире.
#[derive(Debug, Clone)]
pub struct Boat {
    pub params: BoatParams,
    pub ballast: Ballast,
    /// Начало координат корпуса (мидель на оси) в мире, м.
    pub position: Vec3,
    pub rotation: Quat,
    /// Скорость центра масс в мире, м/с.
    pub velocity: Vec3,
    /// Угловая скорость в координатах корпуса, рад/с.
    pub angular_velocity: Vec3,
    /// Что сейчас приказано исполнительным механизмам.
    pub controls: Controls,
    /// Время жизни: нужно волнам и приборам.
    pub time: f32,
}

impl Boat {
    pub fn new(params: BoatParams) -> Self {
        let extents = params.hull.extents();
        // Цистерны — по низу корпуса: так центр масс ниже центра величины,
        // и лодка остойчива, как настоящая.
        let mut ballast = Ballast::distributed(
            params.hull.length(),
            params.main_ballast_m3,
            params.trim_tanks_m3,
            extents.bottom + 0.35 * extents.height(),
            params.dry_center_local.z,
            5,
        )
        .with_negative_tank(params.negative_tank_m3);
        ballast.flood_time_s = params.flood_time_s;
        ballast.blow_time_s = params.blow_time_s;
        Self {
            params,
            ballast,
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            controls: Controls::default(),
            time: 0.0,
        }
    }

    /// Полная масса: сухая лодка плюс вода в цистернах, кг.
    pub fn mass_kg(&self) -> f32 {
        self.params.dry_mass_kg + self.ballast.water_kg()
    }

    /// Центр масс в координатах корпуса, м.
    pub fn center_of_mass_local(&self) -> Vec3 {
        let dry = self.params.dry_mass_kg;
        let water = self.ballast.water_kg();
        let total = dry + water;
        if total <= 0.0 {
            return self.params.dry_center_local;
        }
        (self.params.dry_center_local * dry + self.ballast.water_center_local() * water) / total
    }

    /// Центр масс в мире, м.
    pub fn center_of_mass_world(&self) -> Vec3 {
        self.position + self.rotation * self.center_of_mass_local()
    }

    /// Глубина по килю: насколько нижняя точка корпуса ниже поверхности, м.
    ///
    /// Именно эту глубину показывают приборы и произносит вахтенный: «сорок
    /// метров под килем». На поверхности она равна осадке, а не нулю.
    pub fn depth(&self, water: &Water) -> f32 {
        let bottom = self.rotation * Vec3::new(0.0, self.params.hull.extents().bottom, 0.0);
        let center_y = self.position.y + bottom.y;
        water.height_at(self.position.x, self.position.z, self.time) - center_y
    }

    /// Глубина начала координат корпуса под поверхностью, м. Нужна физике,
    /// человеку — [`Boat::depth`].
    pub fn center_depth(&self, water: &Water) -> f32 {
        water.height_at(self.position.x, self.position.z, self.time) - self.position.y
    }

    /// Направление носа в мире.
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::NEG_Z
    }

    /// Дифферент, рад: плюс — нос вверх.
    pub fn pitch_rad(&self) -> f32 {
        self.forward().y.clamp(-1.0, 1.0).asin()
    }

    /// Крен, рад: плюс — правый борт вверх.
    pub fn roll_rad(&self) -> f32 {
        let starboard = self.rotation * Vec3::X;
        starboard.y.clamp(-1.0, 1.0).asin()
    }

    /// Курс, рад: 0 — на север (−Z), плюс — вправо.
    pub fn heading_rad(&self) -> f32 {
        let forward = self.forward();
        forward.x.atan2(-forward.z)
    }

    /// Скорость хода вдоль корпуса, м/с: плюс — вперёд.
    pub fn forward_speed_mps(&self) -> f32 {
        -(self.rotation.inverse() * self.velocity).z
    }

    /// Поставить лодку на воду так, чтобы плавучесть уравновесила вес.
    ///
    /// Дихотомия по высоте: плавучесть монотонно падает с подъёмом, поэтому
    /// хватает 60 шагов на любую точность. Это же используется в тестах,
    /// чтобы каждая сцена начиналась из честного равновесия.
    pub fn place_floating(&mut self, water: &Water) {
        let height = self.params.hull.extents().height().max(1.0);
        let weight = self.mass_kg() * GRAVITY;
        let (mut low, mut high) = (-2.0 * height, 2.0 * height);
        for _ in 0..60 {
            let mid = 0.5 * (low + high);
            self.position.y = mid;
            let submerged =
                self.params
                    .hull
                    .submerged(water, self.position, self.rotation, self.time);
            if submerged.force_n > weight {
                low = mid;
            } else {
                high = mid;
            }
        }
        self.position.y = 0.5 * (low + high);
        self.velocity = Vec3::ZERO;
        self.angular_velocity = Vec3::ZERO;
    }
}

impl Boat {
    /// Продвинуть лодку на `dt` секунд. Внутри — подшаги не длиннее
    /// [`MAX_SUBSTEP`], поэтому результат почти не зависит от кадра.
    /// Шаг больше четверти секунды обрезается: за такой промежуток лодка
    /// успевает пройти слишком далеко, чтобы интегрировать вслепую.
    pub fn step(&mut self, water: &Water, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        if dt <= 0.0 {
            return;
        }
        let steps = (dt / MAX_SUBSTEP).ceil().max(1.0) as u32;
        let h = dt / steps as f32;
        for _ in 0..steps {
            self.substep(water, h);
            self.time += h;
        }
    }

    fn substep(&mut self, water: &Water, h: f32) {
        // --- 1. Балласт: заполнение и перекачка идут своим темпом ---
        self.ballast.set_main_target(self.controls.main_ballast);
        self.ballast.set_trim_target(self.controls.trim);
        self.ballast
            .set_negative_target(self.controls.negative_tank);
        self.ballast.update(h);

        // --- 2. Масса и центр масс с учётом воды ---
        let mass = self.mass_kg();
        let com_local = self.center_of_mass_local();
        let com_world = self.position + self.rotation * com_local;

        // --- 3. Плавучесть по сечениям: сила и точка приложения ---
        let submerged = self
            .params
            .hull
            .submerged(water, self.position, self.rotation, self.time);
        let buoyancy = Vec3::Y * submerged.force_n;
        let cob_world = self.position + self.rotation * submerged.center_local;

        // --- 4. Силы и моменты в мире ---
        let weight = Vec3::NEG_Y * mass * GRAVITY;
        let force_world = buoyancy + weight;
        let torque_world = (cob_world - com_world).cross(buoyancy);

        // --- 5. Дальше всё удобнее в координатах корпуса ---
        let to_body = self.rotation.inverse();
        let mut force_body = to_body * force_world;
        let mut torque_body = to_body * torque_world;
        let velocity_body = to_body * self.velocity;
        let forward_speed = -velocity_body.z;

        // Тяга — вдоль корпуса, вперёд (−Z). Дизель на поверхности, под водой —
        // электромоторы; переход задан заполнением главного балласта.
        let thrust =
            self.controls.throttle.clamp(0.0, 1.0) * self.params.thrust_n(self.ballast.main_fill());
        force_body.z -= thrust;

        // Руль глубины: положительный угол — нос вверх. Подъёмная сила растёт
        // как квадрат хода, поэтому на малом ходу лодка «не слушается руля» —
        // это не баг, а физика.
        let dive = self
            .params
            .dive_plane
            .lift_n(forward_speed.abs(), self.controls.dive_plane)
            * forward_speed.signum();
        let dive_force = Vec3::new(0.0, -dive, 0.0);
        let dive_at = Vec3::new(0.0, 0.0, self.params.dive_plane.arm_m);
        force_body += dive_force;
        torque_body += dive_at.cross(dive_force);

        // Носовые рули глубины в противофазе: кормовые топят корму, носовые
        // поднимают нос. Моменты складываются, а вертикальные силы друг друга
        // почти гасят — поэтому лодка меняет дифферент, не проваливаясь.
        let bow = self
            .params
            .bow_plane
            .lift_n(forward_speed.abs(), self.controls.dive_plane)
            * forward_speed.signum();
        let bow_force = Vec3::new(0.0, bow, 0.0);
        let bow_at = Vec3::new(0.0, 0.0, -self.params.bow_plane.arm_m);
        force_body += bow_force;
        torque_body += bow_at.cross(bow_force);

        // Вертикальный руль: корма уходит в сторону, нос — наоборот.
        let side = self
            .params
            .rudder
            .lift_n(forward_speed.abs(), self.controls.rudder)
            * forward_speed.signum();
        let rudder_force = Vec3::new(-side, 0.0, 0.0);
        let rudder_at = Vec3::new(0.0, 0.0, self.params.rudder.arm_m);
        force_body += rudder_force;
        torque_body += rudder_at.cross(rudder_force);

        // Сопротивление: линейное гасит качку на малом ходу, квадратичное
        // ограничивает полный ход.
        let speed = velocity_body.length();
        force_body -= self.params.drag_linear * velocity_body
            + self.params.drag_quadratic * velocity_body * speed;

        // Подъёмная сила корпуса на угле атаки. Работает только на ходу:
        // стоящая лодка «крылом» не становится. Знак — против поперечной
        // скорости, поэтому лодка сама выходит на траекторию вдоль корпуса.
        let along = forward_speed.max(0.0);
        force_body.y -= self.params.hull_lift_plan * along * velocity_body.y;
        force_body.x -= self.params.hull_lift_side * along * velocity_body.x;

        torque_body -= self.params.damping_angular * self.angular_velocity;

        // --- 6. Интегрирование ---
        let accel_world = self.rotation * force_body / mass;
        self.velocity += accel_world * h;

        let inertia = self.params.inertia_kg_m2;
        let spin = self.angular_velocity;
        // Эйлерово уравнение: I·ω̇ = M − ω × (I·ω).
        let torque_net = torque_body - spin.cross(inertia * spin);
        self.angular_velocity = spin + torque_net / inertia * h;

        self.rotation =
            (self.rotation * Quat::from_scaled_axis(self.angular_velocity * h)).normalize();

        // Положение: центр масс едет по скорости, корпус поворачивается вокруг него.
        let com_world_new = com_world + self.velocity * h;
        self.position = com_world_new - self.rotation * self.center_of_mass_local();

        self.sanitize();
    }

    /// Страховка: если что-то разошлось, лодка останавливается, но не исчезает
    /// из мира через NaN.
    fn sanitize(&mut self) {
        if !self.position.is_finite()
            || !self.velocity.is_finite()
            || !self.angular_velocity.is_finite()
            || !self.rotation.is_finite()
        {
            self.position = Vec3::new(0.0, -10.0, 0.0);
            self.velocity = Vec3::ZERO;
            self.angular_velocity = Vec3::ZERO;
            self.rotation = Quat::IDENTITY;
            return;
        }
        let speed = self.velocity.length();
        if speed > MAX_SPEED {
            self.velocity *= MAX_SPEED / speed;
        }
        let spin = self.angular_velocity.length();
        if spin > MAX_SPIN {
            self.angular_velocity *= MAX_SPIN / spin;
        }
    }
}
