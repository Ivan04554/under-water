//! Лодка в игре: та же физика, что в тестах `sim`, плюс рули по клавишам.
//!
//! Никакой отдельной «игровой» физики здесь нет: сценарии из `cargo test`
//! и картинка в окне крутят один и тот же [`sim::boat::Boat`]. Поэтому если
//! в игре лодка ведёт себя странно — это воспроизводится тестом, а не «только
//! на глаз».
//!
//! Корпус для картинки строится из тех же сечений, по которым считается
//! плавучесть: обводы берутся из `assets/boats/<id>_shape.ron` (опорные
//! шпангоуты, из которых `game_data::sections` достраивает таблицу сечений).
//! Одна таблица идёт и в физику, и в меш, поэтому расхождения «видимая лодка
//! ≠ физическая лодка» нет по построению.
//!
//! Рисуются три оболочки — прочный корпус, лёгкий корпус и рубка — разными
//! мешами: в жизни это разные поверхности с разной ролью. Прочный держит
//! давление и даёт плавучесть, лёгкий и рубка залиты водой через шпигаты.

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::MouseScrollUnit;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use game_data::sections::{HullShape, SectionRing};
use sim::autopilot::DepthAutopilot;
use sim::boat::{Boat, BoatParams};
use sim::hull::Hull;
use sim::water::Water;
use sim::{knots_to_mps, mps_to_knots};

use crate::ChaseCamera;
use crate::detail::{self, Exterior};
use crate::dev::{Args, View};
use crate::orbit::{self, OrbitInput};

/// Данные лодки — тот же файл, что читают тесты.
const VIIB: &str = include_str!("../../../assets/boats/type_viib.ron");
/// Обводы: опорные шпангоуты прочного корпуса, лёгкого корпуса и рубки.
const VIIB_SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");

/// Лодка и её автопилот — одно состояние, чтобы не разъезжались.
#[derive(Resource)]
pub struct Vessel {
    pub boat: Boat,
    pub autopilot: DepthAutopilot,
    pub water: Water,
}

/// Корпус, который надо двигать вслед за физикой.
#[derive(Component)]
pub struct BoatMesh;

/// Приборы в углу экрана.
#[derive(Component)]
pub struct Hud;

/// Собрать лодку из данных и поставить её на воду.
pub fn setup_vessel(
    mut commands: Commands,
    args: Res<Args>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let spec = game_data::BoatSpec::from_ron(VIIB).expect("данные VIIB должны разбираться");
    for issue in spec.validate() {
        warn!("данные лодки: {issue}");
    }

    let shape = HullShape::from_ron(VIIB_SHAPE).expect("обводы VIIB должны разбираться");
    let sections = shape.generate().expect("обводы VIIB должны достраиваться");
    for issue in sections.validate() {
        warn!("обводы лодки: {issue}");
    }

    // Физике нужен только прочный корпус: он один вытесняет воду. Лёгкий
    // корпус и рубка залиты водой через шпигаты и в плавучести не участвуют.
    let hull = Hull::from_outlines(sections.hull.iter().map(|r| (r.z, r.outline.as_slice())));
    let mut params = BoatParams::from_numbers(
        hull,
        spec.hull.displacement_surface_t * 1000.0,
        spec.hull.displacement_submerged_t * 1000.0,
        spec.ballast.trim_tanks_m3,
        // Полный ход из справочника задаёт тягу: 17,9 уз под дизелями и 8 уз
        // под электромоторами.
        knots_to_mps(spec.propulsion.speed_surface_kn),
        knots_to_mps(spec.propulsion.speed_submerged_kn),
    );
    params.flood_time_s = spec.ballast.flood_time_s;
    params.blow_time_s = spec.ballast.blow_time_s;

    let water = Water::flat();
    let mut boat = Boat::new(params);
    boat.place_floating(&water);

    let mut autopilot = DepthAutopilot::new(args.depth);
    // `--depth=` знакомит игру сразу с подводным положением: прокручиваем
    // те же шаги, что и в игре, — картинка и физика не разъедутся.
    if args.depth > 1.0 {
        // До 10 минут модельного времени — с запасом на разгон и подход.
        for _ in 0..36_000 {
            boat.controls = autopilot.update(&boat, &water, 1.0 / 60.0);
            boat.step(&water, 1.0 / 60.0);
            if (boat.depth(&water) - args.depth).abs() < 0.5 {
                break;
            }
        }
        info!(
            "Старт с глубины: {:.0} м (приказ {:.0} м)",
            boat.depth(&water),
            args.depth
        );
    }

    let (length, beam, height) = sections.dimensions();
    info!(
        "Лодка: {} — обводы {length:.1} × {beam:.1} × {height:.1} м, прочный корпус {:.1} м³ \
         (водоизмещение {:.0} т), балласт {:.0} м³, дифферентных {:.0} м³",
        spec.name_ru,
        sections.volume_m3(),
        sections.volume_m3() * 1.025,
        boat.params.main_ballast_m3,
        boat.params.trim_tanks_m3
    );

    // Три оболочки — три меша. Материал у каждой свой: прочный корпус тёмный,
    // лёгкий чуть светлее, рубка ещё светлее — так силуэт читается в мутной воде.
    //
    // Оболочки и навесное — дети одной сущности-корня: физика двигает корень,
    // остальное едет следом. Иначе каждый винт пришлось бы переставлять
    // отдельным запросом, и на поворотах они разъезжались бы.
    let root = commands
        .spawn((
            Name::new("boat"),
            Transform::from_translation(boat.position).with_rotation(boat.rotation),
            // Без `Visibility` у корня Bevy ругается B0004: дети есть, а
            // наследовать видимость не от кого.
            Visibility::default(),
            BoatMesh,
        ))
        .id();
    let shells = [
        (
            "shell_pressure",
            &sections.hull,
            Color::srgb(0.16, 0.17, 0.18),
            0.55,
            0.35,
        ),
        (
            "shell_light",
            &sections.deck,
            Color::srgb(0.21, 0.23, 0.23),
            0.65,
            0.20,
        ),
        (
            "shell_tower",
            &sections.tower,
            Color::srgb(0.26, 0.28, 0.27),
            0.75,
            0.10,
        ),
    ];
    for (name, rings, color, roughness, metallic) in shells {
        if rings.len() < 2 {
            continue;
        }
        commands.spawn((
            // Имя и метка «это снаружи»: по ним разрез M4 спрячет лёгкий
            // корпус, оставив прочный, — резать меш не придётся.
            Name::new(name),
            Exterior,
            ChildOf(root),
            Mesh3d(meshes.add(loft_mesh(rings))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                perceptual_roughness: roughness,
                metallic,
                ..default()
            })),
        ));
    }
    let kit = detail::Kit::new(&mut meshes, &mut materials);
    detail::spawn(&mut commands, &sections, root, &kit);

    commands.insert_resource(Vessel {
        boat,
        autopilot,
        water,
    });
}

/// Меш лофтом по сечениям: кольца, сшитые в ленту, плюс заглушки на концах.
///
/// Строится из той же таблицы, что уходит в [`Hull`]: если контур кривой, то
/// кривым будет и то, что видно, и то, что плавает.
///
/// Лента рвётся на **скуловом шве** — в точках наибольшей полуширины. Вершины
/// там дублируются, поэтому нормали по обе стороны шва считаются отдельно, и
/// излом борта виден как ребро, а не как мягкий перегиб: сглаживание нормалей
/// через общую вершину съело бы его так же, как съедало скулу суперэллипса.
fn loft_mesh(rings: &[SectionRing]) -> Mesh {
    let ring = rings[0].outline.len();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Две полосы — ниже и выше скулы. Без скулы (сечение сходится в диаметрали)
    // остаётся одна замкнутая полоса, как раньше.
    let bands: Vec<(usize, usize)> = match chine_seams(&rings[0].outline) {
        Some((starboard, port)) => vec![(starboard, port), (port, starboard + ring)],
        None => vec![(0, ring)],
    };
    for (from, to) in bands {
        let width = to - from + 1;
        let base = positions.len() as u32;
        for section in rings {
            for step in 0..width {
                let point = section.outline[(from + step) % ring];
                positions.push([point[0], point[1], section.z]);
            }
        }
        for row in 0..rings.len() - 1 {
            for step in 0..width - 1 {
                let a = base + (row * width + step) as u32;
                let b = a + 1;
                let d = base + ((row + 1) * width + step) as u32;
                let c = d + 1;
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }

    // Заглушки: веер от центра первого и последнего сечения. Свои вершины:
    // иначе нормали заглушки размазались бы по борту и дали блик на носу.
    for (index, is_first) in [(0_usize, true), (rings.len() - 1, false)] {
        let section = &rings[index];
        let center = ring_center(section);
        let center_index = positions.len() as u32;
        positions.push([center[0], center[1], section.z]);
        let base = positions.len() as u32;
        for point in &section.outline {
            positions.push([point[0], point[1], section.z]);
        }
        for k in 0..ring {
            let a = base + k as u32;
            let b = base + ((k + 1) % ring) as u32;
            if is_first {
                indices.extend_from_slice(&[center_index, b, a]);
            } else {
                indices.extend_from_slice(&[center_index, a, b]);
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U32(indices));
    mesh.compute_normals();
    mesh
}

/// Индексы скуловых швов: правый борт и его зеркало.
///
/// Скула — точка наибольшей полуширины. Если такой точки нет (сечение вырождено
/// в диаметраль), рвать нечего: `None`, одна полоса.
fn chine_seams(outline: &[[f32; 2]]) -> Option<(usize, usize)> {
    let ring = outline.len();
    let widest = outline.iter().enumerate().fold(0, |best, (index, point)| {
        if point[0] > outline[best][0] + 1e-4 {
            index
        } else {
            best
        }
    });
    // Контур собран как «диаметраль → правый борт → палуба → левый борт»,
    // поэтому зеркало точки `i` — это `ring - i`.
    let mirror = (ring - widest) % ring;
    if widest == 0 || mirror <= widest || outline[widest][0] <= 1e-3 {
        return None;
    }
    Some((widest, mirror))
}

fn ring_center(section: &SectionRing) -> [f32; 2] {
    let count = section.outline.len().max(1) as f32;
    let sum = section
        .outline
        .iter()
        .fold([0.0_f32, 0.0], |acc, p| [acc[0] + p[0], acc[1] + p[1]]);
    [sum[0] / count, sum[1] / count]
}

/// Клавиши → приказы → шаг физики → поза корпуса.
///
/// Такт берётся из кадра, но `Boat::step` сам дробит его на подшаги, поэтому
/// на 30 и на 120 Гц лодка едет одинаково.
pub fn drive_vessel(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut vessel: ResMut<Vessel>,
    boats: Query<&mut Transform, With<BoatMesh>>,
) {
    let Vessel {
        boat,
        autopilot,
        water,
    } = &mut *vessel;

    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        autopilot.target_depth_m = (autopilot.target_depth_m + 5.0).min(200.0);
    }
    if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        autopilot.target_depth_m = (autopilot.target_depth_m - 5.0).max(0.0);
    }
    if keys.just_pressed(KeyCode::Space) {
        autopilot.target_depth_m = 0.0;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        boat.position = Vec3::ZERO;
        boat.rotation = Quat::IDENTITY;
        boat.place_floating(water);
        autopilot.target_depth_m = 0.0;
    }

    let dt = time.delta_secs().min(0.1);
    if dt > 0.0 {
        boat.controls = autopilot.update(boat, water, dt);
        boat.step(water, dt);
    }

    for mut transform in boats {
        transform.translation = boat.position;
        transform.rotation = boat.rotation;
    }
}

/// Камера следует за лодкой, чтобы она не уходила из кадра.
///
/// `--view` задаёт кадр, мышь добавляет к нему поворот и приближение. Ракурс
/// хранится вектором в долях длины корпуса (см. [`View::offset`]), поэтому кадр
/// не зависит от размера лодки: 66-метровая VIIB и 20-метровый Holland VI
/// занимают его одинаково. При нулевых прибавках смещение остаётся ровно тем
/// же, что до появления управления камерой, — снимки для приёмки не сдвинулись.
pub fn follow_boat(
    vessel: Res<Vessel>,
    args: Res<Args>,
    orbit: Res<CameraOrbit>,
    mut cameras: Query<&mut Transform, (With<ChaseCamera>, Without<BoatMesh>)>,
) {
    let boat = &vessel.boat;
    let length = boat.params.hull.length().max(1.0);
    let base = View::offset(args.view) * (length * orbit.zoom);
    let offset = boat.rotation * orbit::turn(base, orbit.yaw, orbit.pitch);
    for mut transform in &mut cameras {
        *transform =
            Transform::from_translation(boat.position + offset).looking_at(boat.position, Vec3::Y);
    }
}

/// Пользовательский сдвиг следящей камеры: прибавки к ракурсу `--view`.
///
/// Ракурс из флагов — это «как настроено», а это — «как человек повернул».
/// Держать их раздельно нужно, чтобы `C` возвращал ровно кадр `--view`, а не
/// «где-то там, где камера была в прошлый раз».
#[derive(Resource, Debug)]
pub struct CameraOrbit {
    /// Прибавка к азимуту, рад.
    pub yaw: f32,
    /// Прибавка к возвышению, рад.
    pub pitch: f32,
    /// Множитель дистанции: 1,0 — ровно кадр `--view`.
    pub zoom: f32,
}

impl Default for CameraOrbit {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
        }
    }
}

/// Пределы возвышения для мыши, рад.
///
/// Снизу — чтобы можно было заглянуть под киль; сверху прибавка 1,15 вместе с
/// самым высоким ракурсом `--view` (0,31) даёт 1,46 — предел, за которым
/// `looking_at` уже не может выбрать «верх» кадра.
const PITCH_MIN: f32 = -0.70;
const PITCH_MAX: f32 = 1.15;
/// Пределы приближения: ближе половины длины лодка не влезает, дальше двух с
/// половиной длин не разглядеть ни дифферент, ни обводы.
const ZOOM_MIN: f32 = 0.50;
const ZOOM_MAX: f32 = 2.50;

/// Мышь над главным окном → прибавки орбиты. `C` — вернуть кадр `--view`.
///
/// Мышь слушается только над главным окном: с `--inspect` окон два, и клик в
/// окне осмотра не должен крутить камеру игры.
pub fn orbit_chase(
    mut orbit: ResMut<CameraOrbit>,
    input: OrbitInput,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let OrbitInput {
        keys,
        buttons,
        motion,
        scroll,
    } = input;

    if keys.just_pressed(KeyCode::KeyC) {
        *orbit = CameraOrbit::default();
    }

    let hovered = windows
        .single()
        .ok()
        .and_then(Window::cursor_position)
        .is_some();
    if !hovered {
        return;
    }

    // Тянуть камеру — только с зажатой ЛКМ: иначе она крутилась бы от любого
    // движения мыши над окном.
    let drag = if buttons.pressed(MouseButton::Left) {
        motion.delta
    } else {
        Vec2::ZERO
    };
    apply_mouse(&mut orbit, drag, scroll.delta.y, scroll.unit);
}

/// Мышь → прибавки орбиты. Чистая функция: проверяется без окна и GPU.
///
/// Мышь вправо тянет лодку за рукой, то есть камера уходит влево по азимуту;
/// колесо вверх приближает, вниз отдаляет.
fn apply_mouse(orbit: &mut CameraOrbit, drag: Vec2, scroll: f32, unit: MouseScrollUnit) {
    orbit.yaw -= drag.x * orbit::SENSITIVITY;
    orbit.pitch = (orbit.pitch - drag.y * orbit::SENSITIVITY).clamp(PITCH_MIN, PITCH_MAX);
    if scroll != 0.0 {
        let scale = (1.0 - scroll * orbit::scroll_step(unit)).clamp(0.5, 2.0);
        orbit.zoom = (orbit.zoom * scale).clamp(ZOOM_MIN, ZOOM_MAX);
    }
}

/// Приборы: глубина, дифферент, крен, ход, балласт.
pub fn update_hud(vessel: Res<Vessel>, mut hud: Query<&mut Text, With<Hud>>) {
    let Ok(mut text) = hud.single_mut() else {
        return;
    };
    let boat = &vessel.boat;
    let water = &vessel.water;
    let depth = boat.depth(water);
    let target = vessel.autopilot.target_depth_m;
    // Чем идём: на поверхности тянут дизели, под водой — электромоторы.
    // Переключатель тот же, что в физике: заполнение главного балласта.
    let drive = if boat.ballast.main_fill() > 0.6 {
        "электромоторы"
    } else {
        "дизели"
    };

    *text = Text::new(format!(
        "UNDER WATER · M3 — корпус Type VIIB со скулой и килем\n\
         Глубина под килем: {depth:>6.1} м   (приказ {target:.0} м)\n\
         Дифферент: {:>6.1}°   Крен: {:>5.1}°\n\
         Ход: {:>4.1} м/с ({:>4.1} уз, {drive})\n\
         Главный балласт: {:>3.0}%   Быстрое погружение: {:>3.0}%\n\
         Перекачка: {:>+4.2}   (плюс — вода в нос)\n\
         ↑/↓ — глубина ±5 м · Пробел — всплыть · R — сброс\n\
         ЛКМ — вращать камеру · колесо — масштаб · C — ракурс",
        boat.pitch_rad().to_degrees(),
        boat.roll_rad().to_degrees(),
        boat.forward_speed_mps(),
        mps_to_knots(boat.forward_speed_mps()),
        boat.ballast.main_fill() * 100.0,
        boat.ballast.negative_fill() * 100.0,
        boat.ballast.trim(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_swings_the_camera_the_other_way() {
        // Мышь вправо тянет лодку за рукой: камера уходит влево по азимуту.
        let mut orbit = CameraOrbit::default();
        apply_mouse(&mut orbit, Vec2::new(10.0, 0.0), 0.0, MouseScrollUnit::Line);
        assert!(orbit.yaw < 0.0, "азимут не сдвинулся: {orbit:?}");
        assert_eq!(orbit.pitch, 0.0, "горизонтальная тяга подняла камеру");

        // Мышь вниз — камера ниже.
        apply_mouse(&mut orbit, Vec2::new(0.0, 10.0), 0.0, MouseScrollUnit::Line);
        assert!(orbit.pitch < 0.0, "камера не опустилась: {orbit:?}");
        assert_eq!(orbit.zoom, 1.0, "тяга изменила масштаб");
    }

    #[test]
    fn orbit_limits_hold_on_a_flick() {
        // Один резкий рывок мыши не должен уводить камеру за пределы: иначе
        // лодка оказывается под камерой, где `looking_at` не выбирает «верх».
        let mut orbit = CameraOrbit::default();
        apply_mouse(
            &mut orbit,
            Vec2::new(0.0, -1.0e5),
            0.0,
            MouseScrollUnit::Line,
        );
        assert_eq!(orbit.pitch, PITCH_MAX);

        apply_mouse(
            &mut orbit,
            Vec2::new(0.0, 1.0e5),
            0.0,
            MouseScrollUnit::Line,
        );
        assert_eq!(orbit.pitch, PITCH_MIN);

        // Одно событие колеса меняет масштаб не больше чем вдвое — это защита
        // от «телепорта» камеры на резком жесте. До предела доходим несколькими
        // событиями, как и в жизни.
        for _ in 0..30 {
            apply_mouse(&mut orbit, Vec2::ZERO, -1.0, MouseScrollUnit::Line);
        }
        assert_eq!(orbit.zoom, ZOOM_MAX);

        for _ in 0..30 {
            apply_mouse(&mut orbit, Vec2::ZERO, 1.0, MouseScrollUnit::Line);
        }
        assert_eq!(orbit.zoom, ZOOM_MIN);
    }

    #[test]
    fn wheel_up_moves_closer_and_pixel_step_is_finer() {
        let mut line = CameraOrbit::default();
        apply_mouse(&mut line, Vec2::ZERO, 1.0, MouseScrollUnit::Line);
        assert!(line.zoom < 1.0, "колесо вверх не приблизило: {line:?}");

        let mut pixel = CameraOrbit::default();
        apply_mouse(&mut pixel, Vec2::ZERO, 1.0, MouseScrollUnit::Pixel);
        assert!(pixel.zoom < 1.0, "колесо вверх не приблизило: {pixel:?}");
        assert!(
            pixel.zoom > line.zoom,
            "пиксельный шаг не мельче строчного: {pixel:?} против {line:?}"
        );
    }

    #[test]
    fn default_orbit_keeps_the_view_offset() {
        // `C` возвращает ровно ракурс `--view`: при нулевых прибавках смещение
        // остаётся тем же, иначе снимки для приёмки сдвинулись бы от одного
        // появления управления камерой.
        let length = 66.5;
        let base = View::offset(View::Beam) * length;
        let moved = orbit::turn(base, 0.0, 0.0);
        assert_eq!(moved, base);
    }

    /// Скуловой шов: на скуле вершины разведены, и нормали по обе стороны
    /// расходятся. Иначе сглаживание через общую вершину съедает излом, и борт
    /// снова выглядит мягким перегибом — как было с суперэллипсом.
    #[test]
    fn loft_keeps_the_chine_edge_hard() {
        use bevy::mesh::VertexAttributeValues;
        use game_data::sections::HullShape;

        const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
        let sections = HullShape::from_ron(SHAPE)
            .expect("обводы VIIB разбираются")
            .generate()
            .expect("обводы VIIB достраиваются");
        let rings = &sections.deck;
        // Скула на миделе, а не на штевне: у носа контур сходит на нет, и угол
        // между бортом и скулой там тоже мал — проверять надо полное сечение.
        let mid = rings.len() / 2;
        let (starboard, _) =
            chine_seams(&rings[mid].outline).expect("у лёгкого корпуса есть скула");
        let widest = rings[mid].outline[starboard];
        let mid_z = rings[mid].z;
        let ring = rings[mid].outline.len();

        let mesh = loft_mesh(rings);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("у меша нет позиций");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("у меша нет нормалей");
        };

        assert!(
            positions.len() > rings.len() * ring,
            "шов не разведён: вершин {} при {} точках колец",
            positions.len(),
            rings.len() * ring
        );
        // Последние вершины меша — заглушки (центр + кольцо на каждом конце):
        // у них та же точка скулы, но своя нормаль. Сравниваем только ленты.
        let caps = 2 * (ring + 1);
        assert!(positions.len() > caps, "меш короче двух заглушек");
        let band_vertices = positions.len() - caps;
        let seam_normals: Vec<Vec3> = positions
            .iter()
            .zip(normals.iter())
            .enumerate()
            .filter(|(index, _)| *index < band_vertices)
            .filter(|(_, (position, _))| {
                (position[0] - widest[0]).abs() < 1e-4
                    && (position[1] - widest[1]).abs() < 1e-4
                    && (position[2] - mid_z).abs() < 1e-4
            })
            .map(|(_, (_, normal))| Vec3::from(*normal))
            .collect();
        assert_eq!(
            seam_normals.len(),
            2,
            "на скуле {} вершин вместо двух — ребра не будет",
            seam_normals.len()
        );
        let angle = seam_normals[0].angle_between(seam_normals[1]);
        assert!(
            angle > 20.0_f32.to_radians(),
            "нормали на скуле почти совпадают ({:.1}°) — излом сглажен",
            angle.to_degrees()
        );
    }
}
