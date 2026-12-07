//! Сценарии M1: то, что должно работать целиком, а не по частям.
//!
//! Каждый сценарий — это настоящий прогон симуляции: данные из
//! `assets/boats/type_viib.ron`, корпус-заготовка из сечений, автопилот и
//! сотни секунд модельного времени. Проверяются не «средние числа», а
//! поведение: дошла до глубины, удержалась, всплыла, не легла на борт,
//! не выдала NaN, уложилась в бюджет шага.
//!
//! Критерии — из `docs/PLAN.md`, веха M1.

use std::time::Instant;

use sim::GRAVITY;
use sim::autopilot::{DepthAutopilot, heading_rudder};
use sim::boat::{Boat, BoatParams};
use sim::hull::Hull;
use sim::knots_to_mps;
use sim::water::Water;

/// Шаг управления: 60 Гц. Физика внутри дробит его сама.
const DT: f32 = 1.0 / 60.0;

const VIIB: &str = include_str!("../../../assets/boats/type_viib.ron");
/// Обводы не заготовки, а настоящей геометрии M2: прочный корпус смещён
/// вперёд относительно миделя, и это проверяется отдельным сценарием.
const VIIB_SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");

/// Лодка из данных: ТТХ → корпус-заготовка → твёрдое тело на воде.
fn boat() -> Boat {
    let spec = game_data::BoatSpec::from_ron(VIIB).expect("данные VIIB должны разбираться");
    let hull = Hull::tapered_box(
        spec.hull.length_m,
        spec.hull.beam_m,
        spec.hull.hull_height_m,
        3.0,
        33,
    );
    let params = BoatParams::from_numbers(
        hull,
        spec.hull.displacement_surface_t * 1000.0,
        spec.hull.displacement_submerged_t * 1000.0,
        spec.ballast.trim_tanks_m3,
        knots_to_mps(spec.propulsion.speed_surface_kn),
        knots_to_mps(spec.propulsion.speed_submerged_kn),
    );
    let mut boat = Boat::new(params);
    boat.place_floating(&Water::flat());
    boat
}

/// Лодка с настоящими обводами M2: прочный корпус из
/// `assets/boats/type_viib_shape.ron`, а не заготовка-коробка.
fn boat_with_real_hull() -> Boat {
    let spec = game_data::BoatSpec::from_ron(VIIB).expect("данные VIIB должны разбираться");
    let shape = game_data::sections::HullShape::from_ron(VIIB_SHAPE)
        .expect("обводы VIIB должны разбираться");
    let sections = shape.generate().expect("обводы VIIB должны достраиваться");
    let hull = Hull::from_outlines(sections.hull.iter().map(|r| (r.z, r.outline.as_slice())));
    let mut params = BoatParams::from_numbers(
        hull,
        spec.hull.displacement_surface_t * 1000.0,
        spec.hull.displacement_submerged_t * 1000.0,
        spec.ballast.trim_tanks_m3,
        knots_to_mps(spec.propulsion.speed_surface_kn),
        knots_to_mps(spec.propulsion.speed_submerged_kn),
    );
    params.flood_time_s = spec.ballast.flood_time_s;
    params.blow_time_s = spec.ballast.blow_time_s;
    let mut boat = Boat::new(params);
    boat.place_floating(&Water::flat());
    boat
}

/// Что показал прогон.

#[derive(Debug, Clone, Copy)]
struct Run {
    max_depth: f32,
    min_depth: f32,
    max_heel_deg: f32,
    max_pitch_deg: f32,
    /// Все величины оставались конечными.
    finite: bool,
}

/// Прокрутить `seconds` секунд модельного времени кусками по 0,25 с —
/// больше `Boat::step` всё равно обрезает.
fn step_seconds(boat: &mut Boat, water: &Water, seconds: f32) {
    let steps = (seconds / 0.25).round() as usize;
    for _ in 0..steps {
        boat.step(water, 0.25);
    }
}

/// Прокрутить сценарий на `seconds` секунд с автопилотом глубины.
fn simulate(boat: &mut Boat, autopilot: &mut DepthAutopilot, seconds: f32) -> Run {
    let water = Water::flat();
    let steps = (seconds / DT).round() as usize;
    let mut run = Run {
        max_depth: f32::MIN,
        min_depth: f32::MAX,
        max_heel_deg: 0.0,
        max_pitch_deg: 0.0,
        finite: true,
    };
    for _ in 0..steps {
        boat.controls = autopilot.update(boat, &water, DT);
        boat.step(&water, DT);

        let depth = boat.depth(&water);
        run.max_depth = run.max_depth.max(depth);
        run.min_depth = run.min_depth.min(depth);
        run.max_heel_deg = run.max_heel_deg.max(boat.roll_rad().to_degrees().abs());
        run.max_pitch_deg = run.max_pitch_deg.max(boat.pitch_rad().to_degrees().abs());
        run.finite &= boat.position.is_finite()
            && boat.velocity.is_finite()
            && boat.angular_velocity.is_finite()
            && boat.rotation.is_finite();
    }
    run
}

// --- Геометрия и данные ---------------------------------------------------

#[test]
fn data_and_geometry_agree_on_displacement() {
    let boat = boat();
    let displaced_t = boat.params.hull.volume_m3() * sim::SEA_WATER_DENSITY / 1000.0;
    assert!(
        (displaced_t - 857.0).abs() / 857.0 < 0.03,
        "водоизмещение заготовки {displaced_t:.0} т против 857 т"
    );

    // При полном главном балласте лодка должна быть почти нейтральной:
    // именно из этого числа она и посчитана.
    let loaded = boat.params.dry_mass_kg
        + (boat.params.main_ballast_m3 + 0.5 * boat.params.trim_tanks_m3) * sim::SEA_WATER_DENSITY;
    assert!(
        (loaded - 857_000.0).abs() / 857_000.0 < 0.01,
        "с полным балластом {loaded:.0} кг"
    );
}

#[test]
fn floats_at_surface_with_main_ballast_empty() {
    let boat = boat();
    let water = Water::flat();

    assert!(
        boat.ballast.main_fill() < 1e-6,
        "балласт не должен быть заполнен"
    );

    // Глубина по килю на поверхности — это осадка: корпус сидит в воде
    // примерно на 88 % высоты (так и у настоящей лодки: прочный корпус
    // под водой, над водой только надстройка).
    let draft = boat.depth(&water);
    assert!((3.0..=5.5).contains(&draft), "осадка {draft:.2} м");

    let weight = boat.mass_kg() * GRAVITY;
    let submerged = boat
        .params
        .hull
        .submerged(&water, boat.position, boat.rotation, boat.time);
    assert!(
        (submerged.force_n - weight).abs() / weight < 0.01,
        "плавучесть {:.0} кН против веса {:.0} кН",
        submerged.force_n / 1000.0,
        weight / 1000.0
    );
}

// --- Настоящие обводы M2 ---------------------------------------------------

/// Осадка настоящей геометрии.
///
/// У нас вытесняет только прочный корпус: лёгкий (надстройка, цистерны) залит
/// водой и плавучести не даёт. Поэтому лодка сидит на 3,9 м, а по чертежу —
/// 4,7 м: у настоящей лодки пустые главные цистерны добавляют ~100 м³
/// плавучести, и она садится глубже. Тест держит эту разницу осознанной, а не
/// случайной: как только лёгкий корпус станет непроницаемым, диапазон придётся
/// сузить к 4,7.
#[test]
fn real_hull_sits_on_the_model_draft() {
    let boat = boat_with_real_hull();
    let draft = boat.depth(&Water::flat());
    assert!(
        (3.5..=4.3).contains(&draft),
        "осадка {draft:.2} м при модели без плавучести лёгкого корпуса"
    );
}

/// Прочный корпус из файла обводов смещён вперёд: центр величины не на миделе.
/// Если центр масс оставить на миделе, то под водой (где нет ватерлинии и её
/// восстанавливающего момента) постоянный момент заваливает лодку — на первом
/// прогоне VIIB дифферент дошёл до 72°. Тест держит этот случай.
#[test]
fn real_hull_has_forward_centre_of_buoyancy() {
    let boat = boat_with_real_hull();
    let centroid = boat.params.hull.centroid();
    let mass_z = boat.params.dry_center_local.z;
    assert!(
        centroid.z.abs() > 1.0,
        "прочный корпус вышел симметричным (центр величины z = {:.2} м): \
         сценарий ниже перестал бы что-то проверять",
        centroid.z
    );
    assert!(
        (mass_z - centroid.z).abs() < 1e-3,
        "центр масс z = {mass_z:.2} м, а центр величины z = {:.2} м",
        centroid.z
    );
}

#[test]
fn real_hull_dives_to_25_metres_without_trim_runaway() {
    let mut boat = boat_with_real_hull();
    let mut autopilot = DepthAutopilot::new(25.0);
    let run = simulate(&mut boat, &mut autopilot, 600.0);

    let depth = boat.depth(&Water::flat());
    assert!(
        (depth - 25.0).abs() < 2.0,
        "глубина {depth:.2} м вместо 25 ± 2"
    );
    assert!(
        run.max_pitch_deg < 20.0,
        "дифферент {:.1}° — лодка встала на хвост",
        run.max_pitch_deg
    );
    assert!(
        run.max_heel_deg < 15.0,
        "крен {:.1}° — лодка легла на борт",
        run.max_heel_deg
    );
    assert!(run.finite, "появились NaN");
}

// --- Сценарии -------------------------------------------------------------

#[test]
fn dives_to_40_metres_and_holds() {
    let mut boat = boat();
    let mut autopilot = DepthAutopilot::new(40.0);
    let run = simulate(&mut boat, &mut autopilot, 600.0);

    let depth = boat.depth(&Water::flat());
    assert!(
        (depth - 40.0).abs() < 2.0,
        "глубина {depth:.2} м вместо 40 ± 2 (max был {:.1})",
        run.max_depth
    );
    assert!(
        run.max_depth > 35.0,
        "до 40 м не дошла: {:.1}",
        run.max_depth
    );
    assert!(
        run.max_heel_deg < 15.0,
        "крен {:.1}° — лодка легла на борт",
        run.max_heel_deg
    );
    assert!(
        run.max_pitch_deg < 30.0,
        "дифферент {:.1}°",
        run.max_pitch_deg
    );
    assert!(run.finite, "появились NaN");

    // И держит: ещё две минуты — без ухода с глубины.
    let hold = simulate(&mut boat, &mut autopilot, 120.0);
    let depth = boat.depth(&Water::flat());
    assert!(
        (depth - 40.0).abs() < 2.0,
        "на удержании ушла на {depth:.2} м"
    );
    assert!(hold.max_heel_deg < 15.0);
    assert!(hold.finite);
}

/// Справочные скорости не «висят» в данных, а задают тягу: на полном ходу под
/// водой лодка должна выходить на 8 узлов, на поверхности — на 17,9.
///
/// Раньше обе цифры лежали в `type_viib.ron` и ни на что не влияли: тяга была
/// константой 100 кН, и лодка ходила 11,3 узла под водой. Теперь тяга считается
/// из сопротивления при справочной скорости, поэтому тест держит именно тот
/// инвариант, ради которого числа и заведены.
#[test]
fn full_ahead_speeds_match_the_reference() {
    let water = Water::flat();

    // Под водой: полный балласт — работают электромоторы.
    let mut deep = boat();
    deep.controls.main_ballast = 1.0;
    deep.controls.throttle = 1.0;
    step_seconds(&mut deep, &water, 400.0);
    let submerged = deep.forward_speed_mps();
    let reference = knots_to_mps(8.0);
    assert!(
        (submerged - reference).abs() / reference < 0.05,
        "под водой {submerged:.2} м/с против {reference:.2} по справочнику"
    );

    // На поверхности: балласт пуст — тянут дизели.
    let mut fresh = boat();
    fresh.controls.throttle = 1.0;
    step_seconds(&mut fresh, &water, 300.0);
    let surfaced = fresh.forward_speed_mps();
    let reference = knots_to_mps(17.9);
    assert!(
        (surfaced - reference).abs() / reference < 0.10,
        "на поверхности {surfaced:.2} м/с против {reference:.2} по справочнику"
    );
}

#[test]
fn surfaces_from_depth() {
    let mut boat = boat();
    let mut dive = DepthAutopilot::new(40.0);
    simulate(&mut boat, &mut dive, 600.0);
    assert!(boat.depth(&Water::flat()) > 30.0, "сначала не погрузилась");

    let mut surface = DepthAutopilot::new(0.0);
    let run = simulate(&mut boat, &mut surface, 600.0);
    let depth = boat.depth(&Water::flat());
    assert!(depth < 6.0, "не всплыла: глубина по килю {depth:.2} м");
    assert!(
        boat.ballast.main_fill() < 0.05,
        "главный балласт не продула: {:.2}",
        boat.ballast.main_fill()
    );
    // Всплытие — это равновесие: плавучесть снова уравновешивает вес.
    let weight = boat.mass_kg() * GRAVITY;
    let submerged =
        boat.params
            .hull
            .submerged(&Water::flat(), boat.position, boat.rotation, boat.time);
    assert!(
        (submerged.force_n - weight).abs() / weight < 0.10,
        "на поверхности плавучесть {:.0} кН против веса {:.0} кН",
        submerged.force_n / 1000.0,
        weight / 1000.0
    );
    assert!(run.max_heel_deg < 15.0, "крен {:.1}°", run.max_heel_deg);
    assert!(run.finite);
}

#[test]
fn trim_transfer_while_submerged_keeps_depth_and_does_not_heel() {
    let mut boat = boat();
    let mut autopilot = DepthAutopilot::new(40.0);
    simulate(&mut boat, &mut autopilot, 600.0);
    assert!(boat.depth(&Water::flat()) > 30.0, "сначала не погрузилась");

    // Всю дифферентную воду — в нос: продольный момент максимальный.
    // Минуты: под водой лодка идёт 8 узлов (справочник), а не 11, а подъёмная
    // сила рулей растёт квадратом хода — дифферент отыгрывается медленнее.
    autopilot.trim = 1.0;
    let run = simulate(&mut boat, &mut autopilot, 300.0);

    let depth = boat.depth(&Water::flat());
    assert!(
        (depth - 40.0).abs() < 3.0,
        "перекачка выбила лодку с глубины: {depth:.2} м"
    );
    // Крен от продольной перекачки появиться не может — проверяем явно.
    assert!(
        run.max_heel_deg < 15.0,
        "крен {:.1}° от продольной перекачки",
        run.max_heel_deg
    );
    assert!(run.finite);
}

#[test]
fn long_run_with_changing_orders_stays_finite() {
    let mut boat = boat();
    let mut autopilot = DepthAutopilot::new(0.0);
    // Расписание как у вахтенного: то вниз, то вверх, то снова вниз.
    let schedule = [40.0, 10.0, 25.0, 0.0, 30.0, 40.0];
    for target in schedule {
        autopilot.target_depth_m = target;
        let run = simulate(&mut boat, &mut autopilot, 90.0);
        assert!(run.finite, "NaN на цели {target} м");
        assert!(
            run.max_heel_deg < 15.0,
            "крен {:.1}° на цели {target} м",
            run.max_heel_deg
        );
        assert!(
            run.max_pitch_deg < 35.0,
            "дифферент {:.1}° на цели {target} м",
            run.max_pitch_deg
        );
    }
}

#[test]
fn dive_plane_raises_the_bow_when_ordered() {
    let mut boat = boat();
    let water = Water::flat();
    // Сначала на глубину: на поверхности остойчивость держит корпус, и рули
    // почти не могут его наклонить. Под водой — могут, и знак виден сразу.
    let mut autopilot = DepthAutopilot::new(40.0);
    simulate(&mut boat, &mut autopilot, 600.0);
    assert!(boat.depth(&water) > 30.0, "сначала не погрузилась");

    boat.controls = sim::boat::Controls {
        throttle: 0.6,
        dive_plane: 10_f32.to_radians(),
        rudder: 0.0,
        trim: 0.0,
        main_ballast: 1.0,
        negative_tank: 0.0,
    };
    for _ in 0..1800 {
        boat.step(&water, DT);
    }

    // Положительный угол руля = корма вниз = нос вверх. Знак проверяем явно,
    // иначе автопилот будет «успокаивать» себя в противоположную сторону.
    let pitch = boat.pitch_rad().to_degrees();
    assert!(pitch > 3.0, "нос не поднялся: дифферент {pitch:.2}°");
}

#[test]
fn heading_autopilot_turns_to_the_ordered_course() {
    let mut boat = boat();
    let water = Water::flat();
    boat.controls.main_ballast = 1.0;
    boat.controls.throttle = 0.7;

    // Сначала на глубину, чтобы рули работали в воде.
    for _ in 0..3600 {
        boat.step(&water, DT);
    }

    let target = 25_f32.to_radians();
    for _ in 0..5400 {
        boat.controls.rudder = heading_rudder(&boat, target);
        boat.step(&water, DT);
    }

    let error = sim::autopilot::wrap_pi(target - boat.heading_rad()).to_degrees();
    assert!(
        error.abs() < 5.0,
        "курс не выдержан: ошибка {error:.1}° (идёт {:.0}°)",
        boat.heading_rad().to_degrees()
    );
}

#[test]
fn physics_step_fits_the_budget() {
    let mut boat = boat();
    let water = Water::flat();

    // Прогрев: первые шаги прогревают кэш.
    for _ in 0..200 {
        boat.step(&water, 1.0 / 120.0);
    }

    let steps = 2000;
    let start = Instant::now();
    for _ in 0..steps {
        boat.step(&water, 1.0 / 120.0);
    }
    let per_step_ms = start.elapsed().as_secs_f64() * 1000.0 / steps as f64;

    // Бюджет из плана: шаг физики меньше 2 мс. Меряем шаг 1/120 с — при кадре
    // 60 Гц таких шагов два, и вдвоём они должны укладываться в 2 мс.
    assert!(
        per_step_ms < 2.0,
        "шаг физики {per_step_ms:.3} мс — бюджет 2 мс"
    );
}

/// Трассировка перекачки: полная дифферентная вода в нос на глубине 40 м.
///
/// `cargo test -p sim --test scenarios -- --ignored --nocapture trim_trace`
#[test]
#[ignore]
fn trim_trace() {
    let mut boat = boat();
    let water = Water::flat();
    let mut autopilot = DepthAutopilot::new(40.0);
    simulate(&mut boat, &mut autopilot, 600.0);
    autopilot.trim = 1.0;
    for second in 0..240 {
        simulate(&mut boat, &mut autopilot, 1.0);
        if second % 10 == 0 {
            println!(
                "{second:>4} с: глубина {:>6.2} м, дифферент {:>6.2}°, \
                 руль {:>6.2}°, ход {:>5.2} м/с, балласт {:>4.2}",
                boat.depth(&water),
                boat.pitch_rad().to_degrees(),
                boat.controls.dive_plane.to_degrees(),
                boat.forward_speed_mps(),
                boat.ballast.main_fill(),
            );
        }
    }
}

/// Разгон в чистом виде: полный балласт, рули в ноль, тяга 0,7.
///
/// `cargo test -p sim --test scenarios -- --ignored --nocapture speed_trace`
#[test]
#[ignore]
fn speed_trace() {
    let mut boat = boat();
    let water = Water::flat();
    boat.controls.main_ballast = 1.0;
    boat.controls.throttle = 0.7;
    for second in 0..250 {
        step_seconds(&mut boat, &water, 1.0);
        if second % 10 == 0 {
            let v = boat.forward_speed_mps();
            println!(
                "{second:>4} с: ход {v:>5.2} м/с, глубина {:>6.2} м, дифферент {:>6.2}°",
                boat.depth(&water),
                boat.pitch_rad().to_degrees()
            );
        }
    }
}

/// Та же трассировка, но на настоящих обводах M2: по ней видно, как лодка
/// с прочным корпусом, смещённым вперёд, выходит на глубину.
///
/// `cargo test -p sim --test scenarios -- --ignored --nocapture real_hull_trace`
#[test]
#[ignore]
fn real_hull_trace() {
    let mut boat = boat_with_real_hull();
    let mut autopilot = DepthAutopilot::new(25.0);
    let water = Water::flat();
    for second in 0..400 {
        boat.controls = autopilot.update(&boat, &water, 1.0);
        step_seconds(&mut boat, &water, 1.0);
        if second % 20 == 0 {
            println!(
                "{second:>4} с: глубина {:>7.2} м, дифферент {:>7.2}°, крен {:>6.2}°, \
                 балласт {:>4.2}/{:.2}, руль {:>6.2}°, ход {:>5.2} м/с",
                boat.depth(&water),
                boat.pitch_rad().to_degrees(),
                boat.roll_rad().to_degrees(),
                boat.ballast.main_fill(),
                boat.ballast.negative_fill(),
                boat.controls.dive_plane.to_degrees(),
                boat.forward_speed_mps(),
            );
        }
    }
}

/// Трассировка погружения для настройки регуляторов (заготовка-коробка).
///
/// `cargo test -p sim --test scenarios -- --ignored --nocapture dive_trace`
#[test]
#[ignore]
fn dive_trace() {
    let mut boat = boat();
    let mut autopilot = DepthAutopilot::new(40.0);
    let water = Water::flat();
    for second in 0..400 {
        boat.controls = autopilot.update(&boat, &water, 1.0);
        step_seconds(&mut boat, &water, 1.0);
        if second % 20 == 0 {
            println!(
                "{second:>4} с: глубина {:>7.2} м, дифферент {:>7.2}°, крен {:>6.2}°, \
                 балласт {:>4.2}/{:.2}, руль {:>6.2}°, ход {:>5.2} м/с, вниз {:>5.2} м/с",
                boat.depth(&water),
                boat.pitch_rad().to_degrees(),
                boat.roll_rad().to_degrees(),
                boat.ballast.main_fill(),
                boat.ballast.negative_fill(),
                boat.controls.dive_plane.to_degrees(),
                boat.forward_speed_mps(),
                -boat.velocity.y
            );
        }
    }
}
