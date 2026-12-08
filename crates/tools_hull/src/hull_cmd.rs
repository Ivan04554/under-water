//! Команды пайплайна: таблица сечений и проверка силуэта.
//!
//! Обе команды работают с **описанием обводов** (`HullShape`): генератор берёт
//! опорные шпангоуты из `assets/boats/<id>_shape.ron` и раскладывает их на
//! таблицу сечений. Таблица сечений — то, что читает игра; её же можно выдать
//! в RON, чтобы посмотреть глазами или отдать другому инструменту.

use std::process::ExitCode;

use game_data::sections::{HullShape, SectionRing, Sections};
use game_data::{BoatSpec, Compartment};
use sim::SEA_WATER_DENSITY;
use sim::hull::Hull;

use crate::silhouette::{self, Silhouette};

/// Что умеет `silhouette`, кроме самого рисунка.
const USAGE_HINT: &str =
    "silhouette <обводы.ron> <вид.svg> [--save-etalon <эталон.ron>] [--compare <эталон.ron>]";

/// `sections <shape.ron> [таблица.ron]`: построить сечения и показать, что вышло.
pub fn sections(shape_path: &str, out_path: Option<&str>) -> ExitCode {
    let shape = match read_shape(shape_path) {
        Ok(shape) => shape,
        Err(code) => return code,
    };

    let table = match shape.generate() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("sections: {shape_path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    for issue in table.validate() {
        eprintln!("sections: {issue}");
    }

    report(&shape, &table);

    if let Some(path) = out_path {
        let text = match table.to_ron() {
            Ok(text) => text,
            Err(error) => {
                eprintln!("sections: не сериализуется: {error}");
                return ExitCode::FAILURE;
            }
        };
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("sections: не пишется {path}: {error}");
            return ExitCode::FAILURE;
        }
        println!("  таблица сечений: {path}");
    }

    ExitCode::SUCCESS
}

fn read_shape(path: &str) -> Result<HullShape, ExitCode> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        eprintln!("sections: не читается {path}: {error}");
        ExitCode::FAILURE
    })?;
    HullShape::from_ron(&text).map_err(|error| {
        eprintln!("sections: {path} не разбирается:\n{error}");
        ExitCode::FAILURE
    })
}

/// Печать того, что получилось: габариты, мидель, объём, водоизмещение.
///
/// Объём прочного корпуса считается дважды — в `game_data` и в `sim` — и
/// печатается разница: если два независимых интеграла расходятся, геометрия
/// сломалась, и это видно сразу, а не через «лодка стала тяжелее».
fn report(shape: &HullShape, table: &Sections) {
    let (length, beam, height) = table.dimensions();
    let volume = table.volume_m3();
    let hull = Hull::from_outlines(table.hull.iter().map(|s| (s.z, s.outline.as_slice())));
    let physics_volume = hull.volume_m3();
    let displacement_t = volume * SEA_WATER_DENSITY / 1000.0;

    println!(
        "{}: {} сечений прочного корпуса по {} точек",
        shape.id,
        table.hull.len(),
        shape.ring_points
    );
    println!("  габариты {length:.2} × {beam:.2} × {height:.2} м (прочный + лёгкий корпус)");
    println!(
        "  прочный корпус: мидель {:.2} м², объём {volume:.1} м³, водоизмещение {displacement_t:.0} т",
        table.midship_area_m2()
    );
    println!(
        "  сверка с физикой: {physics_volume:.1} м³, расхождение {:.2} %",
        (physics_volume - volume).abs() / volume.max(1e-6) * 100.0
    );

    if table.deck.len() >= 2 {
        let (deck_length, deck_beam, deck_height) = ring_set_size(&table.deck);
        println!(
            "  лёгкий корпус: {} сечений, {deck_length:.1} × {deck_beam:.1} × {deck_height:.1} м, \
             объём {:.0} м³ — залит водой, в плавучесть не идёт",
            table.deck.len(),
            table.silhouette_volume_m3() - volume
        );
    }
    if table.tower.len() >= 2 {
        let (tower_length, tower_beam, tower_height) = ring_set_size(&table.tower);
        println!(
            "  рубка: {} сечений, {tower_length:.1} × {tower_beam:.1} × {tower_height:.1} м \
             (в плавучесть не входит)",
            table.tower.len()
        );
    }

    // Профиль по длине: где корпус полный, где скудеет. Пять сечений от носа к
    // корме — этого хватает, чтобы глазами увидеть «сигару».
    println!("  прочный корпус по длине:");
    println!("    z, м   полуширина  площадь");
    let step = (table.hull.len() - 1).max(1) / 10;
    for ring in table.hull.iter().step_by(step.max(1)).take(11) {
        println!(
            "    {:>6.1}  {:>10.2}  {:>7.2}",
            ring.z,
            ring.half_width(),
            ring.area_m2()
        );
    }
    println!("  эталон для сверки: подводное водоизмещение VIIB — 857 т (836 м³)");

    for issue in deck_covers_hull(table) {
        println!("  ВНИМАНИЕ: {issue}");
    }
}

/// Минимальный запас верха палубы над верхом прочного корпуса, м.
///
/// Ноль здесь недостаточно: при равных высотах два меша сходятся в одной
/// плоскости, и на виде с борта проступает полоса z-fighting'а. Пять
/// сантиметров — уже видимый «настил».
const DECK_CLEARANCE_M: f32 = 0.05;

/// Проверка, что лёгкий корпус накрывает прочный сверху.
///
/// На носу прочный корпус поднимается к палубе (у VIIB — до 4,75 м), и если
/// верх палубы идёт ниже, прочный корпус протыкает её: на снимке с борта
/// видно чёрный гребень поперёк настила. Ошибка тихая — физика от неё не
/// меняется (палуба не даёт плавучести), поэтому проверять надо геометрией.
fn deck_covers_hull(table: &Sections) -> Vec<String> {
    let mut issues = Vec::new();
    if table.deck.is_empty() || table.hull.is_empty() {
        return issues;
    }
    for ring in &table.deck {
        let Some(hull_top) = hull_top_at(&table.hull, ring.z) else {
            continue; // свес за прочным корпусом — там накрывать нечего
        };
        let clearance = ring.top() - hull_top;
        if clearance < DECK_CLEARANCE_M {
            issues.push(format!(
                "палуба ниже прочного корпуса на z = {:.2} м: верх {:.2}, прочный {:.2} (запас {:.2} м)",
                ring.z,
                ring.top(),
                hull_top,
                clearance
            ));
        }
    }
    issues
}

/// Верх прочного корпуса на сечении `z` (линейно между шпангоутами).
fn hull_top_at(hull: &[SectionRing], z: f32) -> Option<f32> {
    let first = hull.first()?;
    let last = hull.last()?;
    if z < first.z || z > last.z || hull.len() < 2 {
        return None;
    }
    let upper = hull.partition_point(|ring| ring.z < z);
    let hi = upper.min(hull.len() - 1);
    let lo = hi.saturating_sub(1);
    let (a, b) = (&hull[lo], &hull[hi]);
    let span = b.z - a.z;
    let t = if span.abs() < 1e-6 {
        0.0
    } else {
        (z - a.z) / span
    };
    Some(a.top() + (b.top() - a.top()) * t)
}

/// Длина, ширина и высота набора колец (лёгкого корпуса, рубки).
fn ring_set_size(rings: &[SectionRing]) -> (f32, f32, f32) {
    let Some(first) = rings.first() else {
        return (0.0, 0.0, 0.0);
    };
    let last = rings.last().expect("кольца непустые");
    let half = rings.iter().map(|r| r.half_width()).fold(0.0_f32, f32::max);
    let bottom = rings.iter().map(|r| r.bottom()).fold(f32::MAX, f32::min);
    let top = rings.iter().map(|r| r.top()).fold(f32::MIN, f32::max);
    (last.z - first.z, 2.0 * half, top - bottom)
}

/// `silhouette <shape.ron> <рисунок.svg>`: вид сбоку и сверху в масштабе.
///
/// Это не рендер, а проекция тех же сечений: сбоку — верх и низ каждого
/// шпангоута, сверху — полуширина. Такой рисунок можно положить рядом со
/// сканом чертежа и глазами увидеть, где обводы врут.
pub fn silhouette(shape_path: &str, out_path: &str, options: &[String]) -> ExitCode {
    let shape = match read_shape(shape_path) {
        Ok(shape) => shape,
        Err(code) => return code,
    };
    let table = match shape.generate() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("silhouette: {shape_path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let mut compare_path: Option<&str> = None;
    let mut save_path: Option<&str> = None;
    let mut index = 0;
    while index < options.len() {
        let flag = options[index].as_str();
        let value = match (flag, options.get(index + 1)) {
            ("--compare", Some(path)) | ("--save-etalon", Some(path)) => path.as_str(),
            ("--compare" | "--save-etalon", None) => {
                eprintln!("silhouette: {flag} без пути к эталону");
                return ExitCode::FAILURE;
            }
            (other, _) => {
                eprintln!("silhouette: неизвестный ключ {other}\n\n{USAGE_HINT}");
                return ExitCode::FAILURE;
            }
        };
        match flag {
            "--compare" => compare_path = Some(value),
            _ => save_path = Some(value),
        }
        index += 2;
    }

    let text = svg(&table);
    if let Err(error) = std::fs::write(out_path, text) {
        eprintln!("silhouette: не пишется {out_path}: {error}");
        return ExitCode::FAILURE;
    }
    let (length, beam, height) = table.dimensions();
    println!(
        "silhouette: {out_path} — корпус {length:.1} × {beam:.1} × {height:.1} м, вид сбоку и сверху"
    );

    let Some(model) = Silhouette::from_sections(&table) else {
        eprintln!("silhouette: из таблицы сечений силуэт не снимается");
        return ExitCode::FAILURE;
    };

    if let Some(path) = save_path {
        let ron = model.to_ron();
        if let Err(error) = std::fs::write(path, ron) {
            eprintln!("silhouette: не пишется эталон {path}: {error}");
            return ExitCode::FAILURE;
        }
        println!(
            "silhouette: эталон {path} — {} шпангоутов, длина {:.2} м",
            model.stations.len(),
            model.length()
        );
    }

    if let Some(path) = compare_path {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("silhouette: не читается эталон {path}: {error}");
                return ExitCode::FAILURE;
            }
        };
        let etalon = match Silhouette::from_ron(&text) {
            Ok(etalon) => etalon,
            Err(error) => {
                eprintln!("silhouette: эталон {path} не разбирается:\n{error}");
                return ExitCode::FAILURE;
            }
        };
        let matched = silhouette::compare(&model, &etalon);
        println!(
            "silhouette: против {path} — IoU {:.3} (нужно ≥ {:.2}), СКО кромок {:.1} см = {:.2} % длины (нужно ≤ {:.0} %), {} из {} м²",
            matched.iou,
            silhouette::ACCEPT_IOU,
            matched.rms_m * 100.0,
            matched.rms_relative * 100.0,
            silhouette::ACCEPT_RMS_RELATIVE * 100.0,
            matched.overlap_m2.round(),
            matched.union_m2.round()
        );
        if matched.iou < silhouette::ACCEPT_IOU
            || matched.rms_relative > silhouette::ACCEPT_RMS_RELATIVE
        {
            return ExitCode::FAILURE;
        }
    }

    ExitCode::SUCCESS
}

/// Масштаб рисунка, пикселей на метр.
const SCALE: f32 = 12.0;
/// Поле вокруг вида, м.
const MARGIN: f32 = 1.0;

/// Собрать SVG: сверху вид сбоку, снизу вид сверху.
fn svg(table: &Sections) -> String {
    let (length, beam, height) = table.dimensions();
    let side_height_m = height + 2.0 * MARGIN;
    let top_height_m = beam + 2.0 * MARGIN;
    let width_px = ((length + 2.0 * MARGIN) * SCALE).round().max(1.0);
    let side_px = (side_height_m * SCALE).round().max(1.0);
    let top_px = (top_height_m * SCALE).round().max(1.0);
    let gap_px = (1.5 * SCALE).round();
    let height_px = side_px + gap_px + top_px;

    let mut out = String::new();
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width_px}\" height=\"{height_px}\" \
         viewBox=\"0 0 {width_px} {height_px}\">\n"
    ));
    out.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#f4f1e8\"/>\n");

    // Сбоку: ось `z` слева направо (нос слева), высота — вверх. Рисуем слоями:
    // прочный корпус, поверх — лёгкий корпус (палуба), сверху — рубка.
    let px = |z: f32| (MARGIN + z + length * 0.5) * SCALE;
    let side_y = |y: f32| side_px - (MARGIN + y) * SCALE;
    for (rings, fill) in [
        (&table.hull, "#22323a"),
        (&table.deck, "#3d525d"),
        (&table.tower, "#5a7784"),
    ] {
        out.push_str(&polygon(
            rings,
            px,
            side_y,
            |r| r.top(),
            |r| r.bottom(),
            fill,
        ));
    }

    // Сверху: нос слева, правый борт внизу; от диаметрали — полуширина.
    let top_base = side_px + gap_px;
    let top_y = |x: f32| top_base + (MARGIN + beam * 0.5 - x) * SCALE;
    for (rings, fill) in [
        (&table.hull, "#22323a"),
        (&table.deck, "#3d525d"),
        (&table.tower, "#5a7784"),
    ] {
        out.push_str(&polygon(
            rings,
            px,
            top_y,
            |r| r.half_width(),
            |r| -r.half_width(),
            fill,
        ));
    }

    // Масштабная линейка 10 м.
    let bar = 10.0 * SCALE;
    let y = height_px - 8.0;
    out.push_str(&format!(
        "<line x1=\"12\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"#101a1e\" stroke-width=\"1.5\"/>\n",
        12.0 + bar
    ));
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{y}\" font-family=\"sans-serif\" font-size=\"9\" fill=\"#101a1e\">10 м</text>\n",
        16.0 + bar
    ));
    out.push_str("</svg>\n");
    out
}

/// Контур вида: верхняя кромка сечений туда, нижняя обратно.
///
/// `half` — как из `z` получить горизонталь рисунка, `across` — как из
/// координаты поперёк получить вертикаль. Для вида сбоку это `z` и высоты
/// кромок, для вида сверху — `z` и `±полуширина`.
fn polygon(
    rings: &[SectionRing],
    half: impl Fn(f32) -> f32,
    across: impl Fn(f32) -> f32,
    top: impl Fn(&SectionRing) -> f32,
    bottom: impl Fn(&SectionRing) -> f32,
    fill: &str,
) -> String {
    if rings.len() < 2 {
        return String::new();
    }
    let mut points = Vec::with_capacity(rings.len() * 2);
    for ring in rings {
        points.push(format!("{:.1},{:.1}", half(ring.z), across(top(ring))));
    }
    for ring in rings.iter().rev() {
        points.push(format!("{:.1},{:.1}", half(ring.z), across(bottom(ring))));
    }
    format!(
        "<polygon points=\"{}\" fill=\"{fill}\" stroke=\"#101a1e\" stroke-width=\"0.6\"/>\n",
        points.join(" ")
    )
}

/// `compartments <лодка.ron> <обводы.ron>`: отсеки против прочного корпуса.
///
/// Приёмка M4 в командной строке: список отсеков должен покрыть прочный корпус
/// от носа до кормы без щелей, и сумма длин должна сойтись с его длиной
/// (±0,5 м). Длина берётся по **обводам** — по тем же сечениям, по которым
/// считается плавучесть, а не по ТТХ: в 66,5 м входят лёгкий корпус и штевни,
/// внутри которых отсеков нет.
pub fn compartments(boat_path: &str, shape_path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(boat_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("compartments: не читается {boat_path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let spec = match BoatSpec::from_ron(&text) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("compartments: {boat_path} не разбирается:\n{error}");
            return ExitCode::FAILURE;
        }
    };
    let shape = match read_shape(shape_path) {
        Ok(shape) => shape,
        Err(code) => return code,
    };
    let table = match shape.generate() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("compartments: {shape_path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let (nose, stern) = table.hull_span();
    let issues = spec.validate_compartments((nose, stern));
    let covered: f32 = spec.compartments.iter().map(Compartment::length_m).sum();
    println!(
        "{}: {} отсеков, прочный корпус {nose:.2}…{stern:.2} м ({:.2} м)",
        spec.id,
        spec.compartments.len(),
        stern - nose
    );
    println!("    z от     z до  длина  назначение          подпись");
    for part in &spec.compartments {
        println!(
            "  {:>7.2}  {:>7.2}  {:>5.2}  {:<18}  {}",
            part.z_from,
            part.z_to,
            part.length_m(),
            part.kind.label(),
            part.label
        );
    }
    println!(
        "  покрытие: {covered:.2} м против {:.2} м корпуса",
        stern - nose
    );
    for part in &spec.compartments {
        println!("  {}: {}", part.name, part.equipment.join(", "));
    }
    if issues.is_empty() {
        println!("  замечаний нет");
    }
    for issue in &issues {
        println!("  {issue}");
    }

    if issues.iter().any(|issue| issue.starts_with("ошибка")) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::sections::{HullShape, ShapeStation};

    fn station(z: f32, half_width: f32, deck_y: f32) -> ShapeStation {
        ShapeStation {
            z,
            keel_y: 0.0,
            widest_y: 1.2,
            half_width,
            deck_y,
            deck_half_width: half_width * 0.6,
        }
    }

    fn shape_with_deck_top(deck_y: f32) -> HullShape {
        HullShape {
            id: "test".to_owned(),
            sections: 9,
            ring_points: 24,
            bilge_exponent: 2.0,
            deck_chine: false,
            stations: vec![
                station(-10.0, 0.5, 2.0),
                station(0.0, 2.4, 2.4),
                station(10.0, 0.5, 2.0),
            ],
            deck: vec![
                station(-11.0, 0.6, deck_y),
                station(0.0, 3.0, deck_y),
                station(11.0, 0.6, deck_y),
            ],
            deck_sections: 9,
            deck_bilge: 3.0,
            tower: Vec::new(),
            tower_sections: 0,
            tower_bilge: 2.0,
        }
    }

    /// Палуба ниже прочного корпуса — дефект, который ловится только
    /// геометрией: плавучесть от него не меняется, зато с борта видно
    /// гребень прочного корпуса поперёк настила.
    #[test]
    fn deck_below_hull_is_reported() {
        let low = shape_with_deck_top(2.0).generate().expect("обводы валидны");
        assert!(!deck_covers_hull(&low).is_empty());

        let high = shape_with_deck_top(2.8).generate().expect("обводы валидны");
        assert_eq!(deck_covers_hull(&high), Vec::<String>::new());
    }

    /// Свес палубы за прочным корпусом — норма (штевни), а не дефект.
    #[test]
    fn overhang_is_not_an_issue() {
        let mut shape = shape_with_deck_top(2.8);
        shape.deck.insert(0, station(-14.0, 0.2, 1.5));
        shape.deck.push(station(14.0, 0.2, 1.5));
        let table = shape.generate().expect("обводы валидны");
        assert_eq!(deck_covers_hull(&table), Vec::<String>::new());
    }

    /// Боевые обводы VIIB должны проходить проверку без замечаний.
    #[test]
    fn type_viib_deck_covers_hull() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/boats/type_viib_shape.ron"
        );
        let text = std::fs::read_to_string(path).expect("type_viib_shape.ron читается");
        let shape = HullShape::from_ron(&text).expect("type_viib_shape.ron разбирается");
        let table = shape.generate().expect("обводы валидны");
        assert_eq!(deck_covers_hull(&table), Vec::<String>::new());
    }
}
