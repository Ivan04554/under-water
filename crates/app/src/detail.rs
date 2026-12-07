//! Навесное оборудование корпуса: винты, рули, рубочные люки, перископы, орудие.
//!
//! Всё это — отдельные сущности-дети корпуса, а не часть лофта. У каждой есть
//! [`Name`] и метка [`Exterior`]: когда лодку начнут показывать «в разрезе»
//! (M4), внешнее спрячется по этим меткам, а внутрь встанут переборки, цистерны
//! и дизели. Держать навесное в меше корпуса значило бы резать геометрию при
//! каждом переключении вида.
//!
//! Размеры не из головы. Точка на палубе берётся из той же таблицы сечений,
//! что уходит в физику ([`Sections`]): высота орудия — от палубы **в его
//! точке**, перископ — от верха рубки, винт — под кормовым срезом прочного
//! корпуса. Поправят обводы — навесное съедет вместе с ними, а не повиснет в
//! воздухе.

use bevy::prelude::*;
use game_data::sections::{SectionRing, Sections};
use std::f32::consts::FRAC_PI_2;

/// Метка «это снаружи»: обшивка, винты, орудие. Прячется в виде «в разрезе».
#[derive(Component, Debug)]
pub struct Exterior;

/// Что навесному надо знать о корпусе в точке `z`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deck {
    /// Высота настила, м.
    pub y: f32,
    /// Полуширина настила — по его краю, а не по скуле, м.
    pub half_beam: f32,
    /// Низ корпуса на этой позиции, м: от него считается вылет винта.
    pub bottom: f32,
}

/// Палуба на позиции `z`, м: линейная интерполяция по верхам сечений.
///
/// Берётся **лёгкий** корпус: по нему ходят и на него ставят орудие. Если
/// лёгкого нет — палуба по прочному. За пределами таблицы остаётся крайнее
/// сечение: одно промахнувшееся `z` не должно уронить деталь в воду.
pub fn deck(sections: &Sections, z: f32) -> Deck {
    let rings = if sections.deck.is_empty() {
        &sections.hull
    } else {
        &sections.deck
    };
    structure_top(rings, z)
}

/// Верх произвольного набора сечений на позиции `z`: настил, его полуширина, низ.
///
/// Одна функция и на палубу корпуса, и на верх рубки: и то и другое — «верх
/// набора», и считать его надо одинаково, иначе ограждение мостика встанет не
/// по той линии, по которой нарисован настил.
fn structure_top(rings: &[SectionRing], z: f32) -> Deck {
    match rings.len() {
        0 => Deck {
            y: 0.0,
            half_beam: 0.0,
            bottom: 0.0,
        },
        1 => deck_of(&rings[0], &rings[0], 0.0),
        _ => {
            let first = &rings[0];
            let last = &rings[rings.len() - 1];
            if z <= first.z {
                deck_of(first, first, 0.0)
            } else if z >= last.z {
                deck_of(last, last, 0.0)
            } else {
                let next = rings
                    .iter()
                    .position(|ring| ring.z >= z)
                    .unwrap_or(rings.len() - 1)
                    .max(1);
                let (a, b) = (&rings[next - 1], &rings[next]);
                let span = b.z - a.z;
                let t = if span.abs() > f32::EPSILON {
                    (z - a.z) / span
                } else {
                    0.0
                };
                deck_of(a, b, t)
            }
        }
    }
}

fn deck_of(a: &SectionRing, b: &SectionRing, t: f32) -> Deck {
    Deck {
        y: lerp(a.top(), b.top(), t),
        half_beam: lerp(top_half_beam(a), top_half_beam(b), t),
        bottom: lerp(a.bottom(), b.bottom(), t),
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Низ **прочного** корпуса на позиции `z`, м: по нему идёт киль.
///
/// [`deck`] отдаёт низ лёгкого корпуса — он выше, потому что облегает прочный.
/// Киль же стоит на днище прочного, и это разные линии: перепутать их значит
/// повесить балку в воздух под обшивкой.
pub fn hull_bottom(sections: &Sections, z: f32) -> f32 {
    let rings = &sections.hull;
    match rings.len() {
        0 => 0.0,
        1 => rings[0].bottom(),
        _ => {
            let first = &rings[0];
            let last = &rings[rings.len() - 1];
            if z <= first.z {
                first.bottom()
            } else if z >= last.z {
                last.bottom()
            } else {
                let next = rings
                    .iter()
                    .position(|ring| ring.z >= z)
                    .unwrap_or(rings.len() - 1)
                    .max(1);
                let (a, b) = (&rings[next - 1], &rings[next]);
                let span = b.z - a.z;
                let t = if span.abs() > f32::EPSILON {
                    (z - a.z) / span
                } else {
                    0.0
                };
                lerp(a.bottom(), b.bottom(), t)
            }
        }
    }
}

/// Полуширина **настила**: самые верхние точки контура, а не скула.
///
/// У лёгкого корпуса наибольшая ширина лежит на 1,3–1,5 м ниже верха (скуловые
/// були), поэтому [`SectionRing::half_width`] для расстановки по палубе не
/// годится: деталь уехала бы за борт. Окно в 1 мм, а не «почти верх»: у
/// суперэллипса борт уходит от настила круто, и точка на 0,12 м ниже верха уже
/// на полметра шире края палубы.
fn top_half_beam(ring: &SectionRing) -> f32 {
    let top = ring.top();
    ring.outline
        .iter()
        .filter(|point| (point[1] - top).abs() <= 1.0e-3)
        .map(|point| point[0].abs())
        .fold(0.0_f32, f32::max)
}

/// Форма детали: единичный куб или единичный цилиндр.
///
/// Масштаб берётся из [`Part::scale`], поэтому на всё навесное хватает двух
/// мешей в памяти: три десятка деталей — три десятка трансформов, а не три
/// десятка геометрий.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Куб 1 × 1 × 1.
    Box,
    /// Цилиндр радиусом 0,5 и высотой 1 вдоль местной оси Y.
    Cylinder,
}

/// Из чего деталь: сталь, бронза или конструкция рубки.
///
/// Винты на VIIB бронзовые, и это не только историческая правда: на тёмном
/// корпусе стальной винт сливается с обшивкой, а бронза читается.
///
/// Ограждение мостика и площадка наблюдателей — [`Finish::Structure`]: это
/// продолжение рубки, а не навесное оборудование. Тёмной сталью они читались
/// чёрной решёткой поверх светлой рубки; материал рубки связывает их с ней.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Steel,
    Bronze,
    Structure,
}

/// Деталь навесного оборудования в координатах корпуса.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Имя узла: по нему ищут в инспекторе сцены и прячут в разрезе.
    pub name: String,
    pub shape: Shape,
    pub finish: Finish,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

/// Где что стоит. Отдельно от спавна: таблицу можно проверить тестом, не
/// поднимая окно и GPU.
pub fn layout(sections: &Sections) -> Vec<Part> {
    let mut parts = Vec::new();
    if sections.hull.len() < 2 {
        return parts;
    }
    let (length, beam, _) = sections.dimensions();
    let half_len = length * 0.5;
    let bow_hull = sections.hull.first().map_or(-half_len, |ring| ring.z);
    let stern_hull = sections.hull.last().map_or(half_len, |ring| ring.z);
    let stern_tip = sections.deck.last().map_or(half_len, |ring| ring.z);

    let mut push = |name: &str, shape: Shape, translation: Vec3, rotation: Quat, scale: Vec3| {
        parts.push(Part {
            name: name.to_owned(),
            shape,
            finish: Finish::Steel,
            translation,
            rotation,
            scale,
        });
    };
    let along_z = Quat::from_rotation_x(FRAC_PI_2);
    let boxed = Shape::Box;
    let tube = Shape::Cylinder;

    // --- Кормовое: винты, гребные валы, кронштейны, руль, кормовые рули ---
    //
    // Винты висят под кормовым свесом: у VIIB они открыты, а не в тоннелях,
    // поэтому с борта видно, как лопасти выходят из-под обшивки.
    let prop_z = stern_hull + 0.45 * (stern_tip - stern_hull);
    let prop_bottom = deck(sections, prop_z).bottom;
    // Диаметр 1,7 м — по справочнику для VIIB; лопастей три.
    let prop_radius = 0.85;
    let prop_y = prop_bottom - 0.35;
    let shaft_x = (0.17 * beam).max(0.6);
    for (side, x) in [("port", shaft_x), ("starboard", -shaft_x)] {
        push(
            &format!("propeller_{side}"),
            tube,
            Vec3::new(x, prop_y, prop_z),
            along_z,
            Vec3::new(0.28, 0.50, 0.28),
        );
        for blade in 0..3 {
            let angle = blade as f32 * std::f32::consts::TAU / 3.0;
            let offset = Quat::from_rotation_z(angle) * Vec3::new(0.0, prop_radius * 0.47, 0.0);
            push(
                &format!("propeller_{side}_blade_{blade}"),
                boxed,
                Vec3::new(x, prop_y, prop_z) + offset,
                // Лопасть развёрнута по шагу винта: иначе с борта она видна
                // ребром и винт читается как палка.
                Quat::from_rotation_z(angle) * Quat::from_rotation_y(0.7),
                Vec3::new(0.06, prop_radius * 0.86, 0.42),
            );
        }
        let shaft_from = stern_hull - 2.0;
        push(
            &format!("shaft_{side}"),
            tube,
            Vec3::new(x, prop_y, (shaft_from + prop_z) * 0.5),
            along_z,
            Vec3::new(0.18, prop_z - shaft_from, 0.18),
        );
        push(
            &format!("shaft_bracket_{side}"),
            boxed,
            Vec3::new(x, prop_y + 0.28, prop_z - 1.6),
            Quat::IDENTITY,
            Vec3::new(0.08, 0.60, 0.90),
        );
    }
    push(
        "rudder",
        boxed,
        Vec3::new(0.0, 1.75, stern_tip - 1.2),
        Quat::IDENTITY,
        Vec3::new(0.14, 1.70, 1.00),
    );
    for (side, x) in [("port", -1.0), ("starboard", 1.0)] {
        push(
            &format!("stern_plane_{side}"),
            boxed,
            Vec3::new(x, 2.30, stern_tip - 1.8),
            Quat::IDENTITY,
            Vec3::new(1.50, 0.09, 0.80),
        );
    }

    // --- Носовое: носовые рули глубины ---
    //
    // У VIIB они убираются в ниши, поэтому показаны полувыпущенными: наружу
    // выходит только законцовка, иначе с носа торчали бы «крылья».
    let bow_plane_z = bow_hull + 2.0;
    for (side, x) in [("port", -0.85), ("starboard", 0.85)] {
        push(
            &format!("bow_plane_{side}"),
            boxed,
            Vec3::new(x, 2.55, bow_plane_z),
            Quat::IDENTITY,
            Vec3::new(1.20, 0.08, 0.60),
        );
    }

    // --- Рубка: мостик, площадка наблюдателей, перископы, люк ---
    //
    // Верх рубки — не крыша, а открытый мостик: по нему ходят и на нём стоят у
    // ограждения. Раньше по верху лежали четыре прямых бруска во всю длину
    // рубки, 5 см толщиной и 32 см высотой: кромка верха в плане сужается к
    // концам, бруски её не повторяли — и на снимке это читалось как забор,
    // положенный на крышу, а не как ограждение мостика.
    //
    // Теперь: бульверк по кромке плоской части верха, лобовой щит с
    // волноотбойником, кормовой порог и за ним — площадка наблюдателей
    // («винтергартен») со своим леером, на полметра ниже мостика.
    if let Some(back) = sections.tower.last() {
        let at = |z: f32| structure_top(&sections.tower, z);
        let crest = sections
            .tower
            .iter()
            .map(SectionRing::top)
            .fold(f32::MIN, f32::max);
        // Мостик — плоская часть верха: не ниже 15 см от гребня рубки. Дальше
        // к корме верх сходит, и там уже площадка наблюдателей.
        let flat: Vec<&SectionRing> = sections
            .tower
            .iter()
            .filter(|ring| ring.top() >= crest - 0.15)
            .collect();
        if let (Some(&bridge_front), Some(&bridge_back)) = (flat.first(), flat.last()) {
            let (from, to) = (bridge_front.z, bridge_back.z);
            // Бульверк — стенка, а не прут: 5 см в кадре не читаются, а 10 см и
            // высота по грудь дают второй ярус, который видно с борта.
            let bulwark_height = 0.55;
            let bulwark_thickness = 0.10;
            let inset = 0.05;
            let step = 0.6;
            for (side, sign) in [("port", 1.0_f32), ("starboard", -1.0)] {
                let mut z = from;
                let mut index = 0;
                while z < to - 1e-3 {
                    let next = (z + step).min(to);
                    let (a, b) = (at(z), at(next));
                    let start = Vec3::new(sign * (a.half_beam - inset), a.y, z);
                    let end = Vec3::new(sign * (b.half_beam - inset), b.y, next);
                    let along = end - start;
                    push(
                        &format!("bridge_bulwark_{side}_{index:02}"),
                        boxed,
                        start + along * 0.5 + Vec3::Y * bulwark_height * 0.5,
                        Quat::from_rotation_arc(Vec3::Z, along.normalize()),
                        Vec3::new(bulwark_thickness, bulwark_height, along.length()),
                    );
                    // Привальный брус поверх стенки: без него бульверк читается
                    // набором отдельных панелей, а с ним — одной стеной.
                    push(
                        &format!("bridge_cap_{side}_{index:02}"),
                        boxed,
                        start + along * 0.5 + Vec3::Y * (bulwark_height + 0.03),
                        Quat::from_rotation_arc(Vec3::Z, along.normalize()),
                        Vec3::new(bulwark_thickness + 0.06, 0.06, along.length()),
                    );
                    z = next;
                    index += 1;
                }
            }
            let fore = at(from);
            let fore_half = (fore.half_beam - inset).max(0.12);
            push(
                "bridge_screen",
                boxed,
                Vec3::new(0.0, fore.y + 0.34, from + 0.05),
                Quat::IDENTITY,
                Vec3::new(2.0 * fore_half, 0.68, bulwark_thickness),
            );
            // Волноотбойник — наклонённый назад лист поверх лобового щита:
            // узнаваемая деталь VIIB, без него мостик читается коробкой.
            push(
                "bridge_wind_deflector",
                boxed,
                Vec3::new(0.0, fore.y + 0.80, from - 0.02),
                Quat::from_rotation_x(0.5),
                Vec3::new(2.0 * fore_half, 0.26, 0.05),
            );
            let aft = at(to);
            push(
                "bridge_sill",
                boxed,
                Vec3::new(0.0, aft.y + 0.10, to),
                Quat::IDENTITY,
                Vec3::new(2.0 * (aft.half_beam - inset).max(0.12), 0.20, 0.08),
            );
            let hatch_z = 0.5 * (from + to);
            push(
                "bridge_hatch",
                boxed,
                Vec3::new(0.0, at(hatch_z).y + 0.03, hatch_z),
                Quat::IDENTITY,
                Vec3::new(0.62, 0.06, 0.62),
            );
            // Перископы: атаки — впереди, зенитный — сзади. Опущены, как на
            // стоянке, поэтому над ограждением торчат короткие стволы.
            for (name, z) in [
                ("periscope_attack", from + 1.1),
                ("periscope_sky", to - 0.55),
            ] {
                push(
                    name,
                    tube,
                    Vec3::new(0.0, at(z).y + 0.45, z),
                    Quat::IDENTITY,
                    Vec3::new(0.14, 0.90, 0.14),
                );
            }
            for part in wintergarten(back.z, to, &at) {
                push(
                    &part.name,
                    part.shape,
                    part.translation,
                    part.rotation,
                    part.scale,
                );
            }
        }
    }

    // --- Палуба: орудие, люки, гюйсшток ---
    //
    // Орудие стоит впереди рубки — там, где у VIIB площадка; высота берётся от
    // палубы в этой точке, поэтому на седловатой палубе оно не висит.
    if let Some(front) = sections.tower.first() {
        let gun_z = front.z - 4.4;
        let gun_deck = deck(sections, gun_z);
        push(
            "deck_gun_pedestal",
            tube,
            Vec3::new(0.0, gun_deck.y + 0.18, gun_z),
            Quat::IDENTITY,
            Vec3::new(0.84, 0.36, 0.84),
        );
        push(
            "deck_gun_cradle",
            boxed,
            Vec3::new(0.0, gun_deck.y + 0.50, gun_z),
            Quat::IDENTITY,
            Vec3::new(0.50, 0.32, 0.70),
        );
        push(
            "deck_gun_barrel",
            tube,
            Vec3::new(0.0, gun_deck.y + 0.62, gun_z - 1.05),
            Quat::from_rotation_x(-FRAC_PI_2),
            Vec3::new(0.20, 2.10, 0.20),
        );
        push(
            "deck_gun_shield",
            boxed,
            Vec3::new(0.0, gun_deck.y + 0.75, gun_z + 0.45),
            Quat::IDENTITY,
            Vec3::new(1.40, 0.85, 0.05),
        );
    }
    for (name, z) in [
        ("hatch_torpedo_bow", -12.0),
        ("hatch_engine_room", 9.0),
        ("hatch_torpedo_stern", 16.5),
    ] {
        let point = deck(sections, z);
        push(
            name,
            boxed,
            Vec3::new(0.0, point.y + 0.03, z),
            Quat::IDENTITY,
            Vec3::new(0.72, 0.06, 0.95),
        );
    }
    let jack = deck(sections, bow_hull + 1.2);
    push(
        "jackstaff",
        tube,
        Vec3::new(0.0, jack.y + 0.55, bow_hull + 1.2),
        Quat::IDENTITY,
        Vec3::new(0.07, 1.30, 0.07),
    );

    // --- Киль: балка по днищу прочного корпуса ---
    //
    // Плоский низ у круглого прочного корпуса стоил бы 18 м³ плавучести (877 т
    // вместо справочных 857) — это другая лодка. Поэтому корпус остаётся
    // круглым, а киль навесной: полоса по линии днища, на которую лодка встаёт
    // в доке. Сегменты идут по этой линии — у штевней она поднимается, и прямая
    // доска под всей лодкой торчала бы из-под кормы.
    //
    // Шаг 1,5 м, а не 4,5: линия днища у носа изгибается, и длинная прямая
    // балка срезала бы дугу — верх доски ушёл бы внутрь обшивки. Верх сегмента
    // берётся по самой глубокой точке пролёта, чтобы он не врезался в корпус.
    //
    // Ширина 0,7 м и высота 0,30 м — не «толще для красоты»: киль в 15 см в
    // кадре 640×360 занимает три пикселя под обшивкой и не читается, а
    // выраженный киль — половина узнаваемого профиля VIIB.
    let keel_half_beam = 0.35;
    let keel_height = 0.30;
    let keel_from = bow_hull + 6.0;
    let keel_to = stern_hull - 2.0;
    let mut keel_z = keel_from;
    let mut keel_index = 0;
    while keel_z < keel_to - 0.05 {
        let next = (keel_z + 1.5).min(keel_to);
        let (start, end) = (hull_bottom(sections, keel_z), hull_bottom(sections, next));
        // Верх — по хорде линии днища, но не выше самой глубокой точки пролёта:
        // на шаге 1,5 м дуга уходит от хорды на сантиметр-два, и без этой
        // поправки борт киля врезается в обшивку. Минимум по концам не годится:
        // на крутом участке он отрывает киль от корпуса.
        let top = (0.5 * (start + end)).min(hull_bottom(sections, 0.5 * (keel_z + next)));
        let run = next - keel_z;
        let rise = end - start;
        push(
            &format!("keel_{keel_index:02}"),
            boxed,
            Vec3::new(0.0, top - keel_height * 0.5, 0.5 * (keel_z + next)),
            // Наклон по линии днища: поворот вокруг `x` поднимает кормовой конец.
            Quat::from_rotation_x(-rise.atan2(run)),
            Vec3::new(2.0 * keel_half_beam, keel_height, run.hypot(rise)),
        );
        keel_z = next;
        keel_index += 1;
    }

    // --- Кнехты и киповые планки ---
    //
    // У VIIB они съёмные и на ходу убирались, но на стоянке стоят: без них
    // палуба читается как чистый лист железа, а швартовы вести некуда. Кнехт —
    // стойка с поперечиной, киповая планка — низкая колодка у кромки.
    for (part, z) in [("bow", bow_hull + 7.0), ("stern", stern_hull - 3.0)] {
        let point = deck(sections, z);
        for (side, sign) in [("port", 1.0_f32), ("starboard", -1.0)] {
            let x = sign * (point.half_beam - 0.45);
            push(
                &format!("bollard_{part}_{side}"),
                tube,
                Vec3::new(x, point.y + 0.20, z),
                Quat::IDENTITY,
                Vec3::new(0.18, 0.40, 0.18),
            );
            push(
                &format!("bollard_{part}_{side}_bar"),
                boxed,
                Vec3::new(x, point.y + 0.42, z),
                Quat::IDENTITY,
                Vec3::new(0.56, 0.09, 0.12),
            );
        }
    }
    for (part, z) in [("bow", bow_hull + 2.2), ("stern", stern_tip - 3.2)] {
        let point = deck(sections, z);
        for (side, sign) in [("port", 1.0_f32), ("starboard", -1.0)] {
            let x = sign * (point.half_beam - 0.14).max(0.12);
            push(
                &format!("fairlead_{part}_{side}"),
                boxed,
                Vec3::new(x, point.y + 0.05, z),
                Quat::IDENTITY,
                Vec3::new(0.30, 0.10, 0.36),
            );
        }
    }

    // --- Леера по кромке палубы ---
    //
    // Приёмка M3 требует их видеть на снимке с борта: стойки по кромке настила
    // и две тетивы по стойкам. Тетивы — отрезками между стойками, а не одной
    // прямой: кромка палубы в плане кривая, и прямая тетива ушла бы внутрь
    // корпуса на скуле.
    //
    // Диапазон — там, где настил шире 1,2 м: у самых штевней палуба сходится в
    // узкую полоску, и стойки двух бортов встали бы друг на друга, читаясь
    // лестницей в воздухе.
    let rail_half_beam_min = 1.2;
    // Толщина — не «как в жизни»: прут 40 мм в кадре 640×360 тоньше пикселя, и
    // растеризатор рвёт его на чёрточки. 10 см читаются полосой, 4 см — пунктиром.
    let rail_height = 0.78;
    let rail_thickness = 0.10;
    let post_thickness = 0.12;
    let rail_step = 4.0;
    let mut rail_from = bow_hull;
    while rail_from < stern_hull - 1.0 && deck(sections, rail_from).half_beam < rail_half_beam_min {
        rail_from += 0.5;
    }
    let mut rail_to = stern_hull;
    while rail_to > rail_from + 1.0 && deck(sections, rail_to).half_beam < rail_half_beam_min {
        rail_to -= 0.5;
    }
    for (side, sign) in [("port", 1.0_f32), ("starboard", -1.0)] {
        let mut posts: Vec<Vec3> = Vec::new();
        let mut z = rail_from;
        while z <= rail_to + 1e-3 {
            let point = deck(sections, z);
            let x = sign * (point.half_beam - 0.07);
            push(
                &format!("railing_{side}_post_{:02}", posts.len()),
                tube,
                Vec3::new(x, point.y + rail_height * 0.5, z),
                Quat::IDENTITY,
                Vec3::new(post_thickness, rail_height, post_thickness),
            );
            posts.push(Vec3::new(x, point.y, z));
            z += rail_step;
        }
        for (index, pair) in posts.windows(2).enumerate() {
            for (level, height) in [("top", 0.74_f32), ("mid", 0.40)] {
                let start = Vec3::new(pair[0].x, pair[0].y + height, pair[0].z);
                let end = Vec3::new(pair[1].x, pair[1].y + height, pair[1].z);
                let along = end - start;
                push(
                    &format!("railing_{side}_{level}_{index:02}"),
                    boxed,
                    start + along * 0.5,
                    Quat::from_rotation_arc(Vec3::Z, along.normalize()),
                    Vec3::new(rail_thickness, rail_thickness, along.length()),
                );
            }
        }
    }

    // Винты — бронза, ограждение мостика — металл рубки, остальное — сталь.
    // Красится здесь, а не в каждом `push`: деталей много, а исключений мало.
    for part in &mut parts {
        if part.name.starts_with("propeller") {
            part.finish = Finish::Bronze;
        } else if part.name.starts_with("bridge_") || part.name.starts_with("wintergarten_") {
            part.finish = Finish::Structure;
        }
    }

    parts
}

/// Леер площадки наблюдателей за мостиком.
///
/// У VIIB за мостиком остаётся полка верха рубки, обнесённая низким леером:
/// оттуда смотрят по сторонам, когда лодка идёт в надводном положении. Стойки
/// стоят по кромке настила (тот же [`structure_top`], что и у мостика), а
/// тетивы идут отрезками между стойками: кромка в плане кривая, и одна прямая
/// планка ушла бы внутрь рубки.
///
/// Отдельной функцией, потому что это единственный узел навесного, который
/// целиком живёт на верху рубки: держать его в общем `layout` — значит
/// утопить в трёхстах строках.
fn wintergarten(stern_z: f32, bridge_aft_z: f32, at: &impl Fn(f32) -> Deck) -> Vec<Part> {
    let rail_height = 0.46;
    let post_thickness = 0.10;
    let rail_thickness = 0.08;
    let mut parts = Vec::new();
    let mut push = |name: String, shape: Shape, translation: Vec3, rotation: Quat, scale: Vec3| {
        parts.push(Part {
            name,
            shape,
            finish: Finish::Steel,
            translation,
            rotation,
            scale,
        });
    };

    // Три стойки на борт: у порога мостика, посередине и в кормовом срезе.
    let stops = [
        bridge_aft_z + 0.20,
        0.5 * (bridge_aft_z + stern_z),
        stern_z - 0.12,
    ];
    let mut aft_corners: Vec<Vec3> = Vec::new();
    for (side, sign) in [("port", 1.0_f32), ("starboard", -1.0)] {
        let mut posts: Vec<Vec3> = Vec::new();
        for (index, z) in stops.iter().enumerate() {
            let point = at(*z);
            let x = sign * (point.half_beam - 0.06).max(0.10);
            push(
                format!("wintergarten_{side}_post_{index:02}"),
                Shape::Cylinder,
                Vec3::new(x, point.y + rail_height * 0.5, *z),
                Quat::IDENTITY,
                Vec3::new(post_thickness, rail_height, post_thickness),
            );
            posts.push(Vec3::new(x, point.y, *z));
        }
        for (index, pair) in posts.windows(2).enumerate() {
            for (level, height) in [("top", 0.42_f32), ("mid", 0.22)] {
                let along = pair[1] - pair[0];
                push(
                    format!("wintergarten_{side}_{level}_{index:02}"),
                    Shape::Box,
                    pair[0] + along * 0.5 + Vec3::Y * height,
                    Quat::from_rotation_arc(Vec3::Z, along.normalize()),
                    Vec3::new(rail_thickness, rail_thickness, along.length()),
                );
            }
        }
        aft_corners.push(posts[posts.len() - 1]);
    }

    // Кормовая тетива замыкает леер поперёк: без неё площадка открыта в корму
    // и читается просто полкой на верху рубки.
    for (level, height) in [("top", 0.42_f32), ("mid", 0.22)] {
        let (port, starboard) = (aft_corners[0], aft_corners[1]);
        push(
            format!("wintergarten_aft_{level}"),
            Shape::Box,
            Vec3::new(
                0.5 * (port.x + starboard.x),
                0.5 * (port.y + starboard.y) + height,
                port.z,
            ),
            Quat::IDENTITY,
            Vec3::new((port.x - starboard.x).abs(), rail_thickness, rail_thickness),
        );
    }

    parts
}

/// Меши и материалы навесного: два единичных примитива и три металла.
pub struct Kit {
    pub cube: Handle<Mesh>,
    pub cylinder: Handle<Mesh>,
    pub steel: Handle<StandardMaterial>,
    pub bronze: Handle<StandardMaterial>,
    pub structure: Handle<StandardMaterial>,
}

impl Kit {
    /// Завести примитивы и материалы в общих ассетах.
    pub fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        Self {
            cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
            cylinder: meshes.add(Cylinder::new(0.5, 1.0)),
            // Темнее обшивки: на снимке видно, что это навесное, а не
            // продолжение корпуса.
            steel: materials.add(StandardMaterial {
                base_color: Color::srgb(0.11, 0.12, 0.13),
                perceptual_roughness: 0.55,
                metallic: 0.45,
                ..default()
            }),
            bronze: materials.add(StandardMaterial {
                base_color: Color::srgb(0.42, 0.29, 0.16),
                perceptual_roughness: 0.35,
                metallic: 0.80,
                ..default()
            }),
            // Тон рубки, но своя ручка: ограждение мостика — её продолжение,
            // однако шов между лофтом и навесным должен читаться, иначе
            // ограждение «срастается» с рубкой в одну литую форму.
            structure: materials.add(StandardMaterial {
                base_color: Color::srgb(0.22, 0.23, 0.22),
                perceptual_roughness: 0.70,
                metallic: 0.30,
                ..default()
            }),
        }
    }

    fn material(&self, finish: Finish) -> Handle<StandardMaterial> {
        match finish {
            Finish::Steel => self.steel.clone(),
            Finish::Bronze => self.bronze.clone(),
            Finish::Structure => self.structure.clone(),
        }
    }
}

/// Навесить оборудование на корпус.
///
/// `root` — сущность лодки. Дети едут вместе с ней, потому что физика двигает
/// только корень: иначе каждый винт пришлось бы обновлять отдельным запросом, и
/// они разъезжались бы на поворотах.
pub fn spawn(commands: &mut Commands, sections: &Sections, root: Entity, kit: &Kit) {
    for part in layout(sections) {
        let mesh = match part.shape {
            Shape::Box => kit.cube.clone(),
            Shape::Cylinder => kit.cylinder.clone(),
        };
        commands.spawn((
            Name::new(part.name),
            ChildOf(root),
            Mesh3d(mesh),
            MeshMaterial3d(kit.material(part.finish)),
            Transform::from_translation(part.translation)
                .with_rotation(part.rotation)
                .with_scale(part.scale),
            Exterior,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::sections::HullShape;

    const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");

    fn sections() -> Sections {
        HullShape::from_ron(SHAPE)
            .expect("обводы VIIB должны разбираться")
            .generate()
            .expect("обводы VIIB должны достраиваться")
    }

    #[test]
    fn deck_follows_the_shear_line() {
        let sections = sections();
        let midship = deck(&sections, 0.0);
        assert!(
            (midship.y - 4.91).abs() < 0.05,
            "палуба на миделе не по таблице: {}",
            midship.y
        );
        // Седловатость: у носа палуба выше, к корме опускается.
        let bow = deck(&sections, -30.5);
        let stern = deck(&sections, 31.0);
        assert!(bow.y > midship.y, "у носа палуба не поднята: {bow:?}");
        assert!(stern.y < midship.y, "к корме палуба не опущена: {stern:?}");
        // За пределами таблицы — крайнее сечение, а не экстраполяция в никуда.
        let far = deck(&sections, 1.0e4);
        assert_eq!(far, deck(&sections, 33.25));
    }

    #[test]
    fn deck_width_is_the_planking_not_the_bilge() {
        let sections = sections();
        // На миделе лёгкий корпус 6,2 м по скуле и ≈4,4 м по настилу.
        let midship = deck(&sections, 0.0);
        assert!(
            midship.half_beam < 2.4,
            "полуширина палубы взята по скуле: {}",
            midship.half_beam
        );
        assert!(
            midship.half_beam > 1.9,
            "настил неожиданно узкий: {}",
            midship.half_beam
        );
    }

    /// Габарит детали по осям корпуса с учётом поворота.
    ///
    /// Масштаб у цилиндра вдоль `z` — это его длина, а не радиус: проверять
    /// «торчит ли за борт» по наибольшей компоненте масштаба значило бы ругаться
    /// на каждый гребной вал.
    fn reach(part: &Part) -> Vec3 {
        let half = part.scale.abs() * 0.5;
        Mat3::from_quat(part.rotation).abs() * half
    }

    #[test]
    fn fittings_stay_on_the_hull() {
        let sections = sections();
        let (length, beam, _) = sections.dimensions();
        for part in layout(&sections) {
            let reach = reach(&part);
            assert!(
                part.translation.z.abs() + reach.z <= length * 0.5 + 0.5,
                "{} торчит за корпус по длине: {part:?}",
                part.name
            );
            assert!(
                part.translation.x.abs() + reach.x <= beam * 0.5 + 0.5,
                "{} торчит за корпус по ширине: {part:?}",
                part.name
            );
            assert!(
                part.translation.y >= -0.5,
                "{} ушёл ниже киля: {part:?}",
                part.name
            );
        }
    }

    #[test]
    fn propellers_hang_below_the_stern_so_they_are_visible() {
        let sections = sections();
        let parts = layout(&sections);
        let blade = parts
            .iter()
            .find(|part| part.name == "propeller_port_blade_0")
            .expect("лопасть левого винта");
        let bottom = deck(&sections, blade.translation.z).bottom;
        let lowest = blade.translation.y - blade.scale.y * 0.5;
        assert!(
            lowest < bottom,
            "винт спрятан в обшивке: низ {lowest:.2} против днища {bottom:.2}"
        );
    }

    #[test]
    fn propellers_are_bronze_and_the_rest_is_steel() {
        // Краска — тоже данные: бронзовый винт виден на корпусе, стальной нет.
        let parts = layout(&sections());
        let prop_finishes: Vec<Finish> = parts
            .iter()
            .filter(|part| part.name.starts_with("propeller"))
            .map(|part| part.finish)
            .collect();
        assert!(!prop_finishes.is_empty(), "винтов нет");
        assert!(
            prop_finishes.iter().all(|finish| *finish == Finish::Bronze),
            "винт остался стальным: {prop_finishes:?}"
        );
        let rudder = parts
            .iter()
            .find(|part| part.name == "rudder")
            .expect("руль");
        assert_eq!(rudder.finish, Finish::Steel);
    }

    #[test]
    fn gun_stands_on_the_deck_not_in_the_air() {
        let sections = sections();
        let parts = layout(&sections);
        let pedestal = parts
            .iter()
            .find(|part| part.name == "deck_gun_pedestal")
            .expect("тумба орудия");
        let plank = deck(&sections, pedestal.translation.z).y;
        let base = pedestal.translation.y - pedestal.scale.y * 0.5;
        assert!(
            (base - plank).abs() < 0.02,
            "тумба не стоит на палубе: низ {base:.2}, палуба {plank:.2}"
        );
    }

    /// Киль идёт по днищу прочного корпуса: сверху не врезается, снизу не висит.
    ///
    /// Полоса шириной 0,7 м, встроенная в сечения, стоила бы 18 м³ плавучести
    /// (877 т вместо 857), поэтому киль — навесная деталь. Проверка держит его
    /// там, где он есть: под обшивкой, но не в воздухе.
    #[test]
    fn the_keel_runs_along_the_bottom_of_the_pressure_hull() {
        let sections = sections();
        let mut keels = 0;
        for part in layout(&sections) {
            if !part.name.starts_with("keel_") {
                continue;
            }
            keels += 1;
            let bottom = hull_bottom(&sections, part.translation.z);
            let top = part.translation.y + part.scale.y * 0.5;
            assert!(
                top <= bottom + 0.02,
                "{} врезается в корпус: верх {top:.2}, днище {bottom:.2}",
                part.name
            );
            assert!(
                top >= bottom - 0.30,
                "{} висит под днищем: верх {top:.2}, днище {bottom:.2}",
                part.name
            );
        }
        assert!(keels >= 5, "киль из {keels} сегментов — это не киль");
    }

    /// Леера стоят на кромке настила: низ стойки на палубе, сама стойка у борта.
    #[test]
    fn railings_stand_on_the_deck_edge() {
        let sections = sections();
        let mut posts = 0;
        for part in layout(&sections) {
            if !part.name.contains("railing_port_post_") {
                continue;
            }
            posts += 1;
            let point = deck(&sections, part.translation.z);
            let base = part.translation.y - part.scale.y * 0.5;
            assert!(
                (base - point.y).abs() < 0.01,
                "{}: низ {base:.2}, палуба {:.2}",
                part.name,
                point.y
            );
            let x = part.translation.x;
            assert!(
                x <= point.half_beam && x > point.half_beam - 0.20,
                "{} не у кромки: x {x:.2}, кромка {:.2}",
                part.name,
                point.half_beam
            );
        }
        assert!(posts >= 8, "стоек леера всего {posts}");
    }

    /// Кнехты и киповые планки — на палубе у борта, а не в воздухе.
    #[test]
    fn bollards_and_fairleads_sit_on_the_deck() {
        let sections = sections();
        let mut bollards = 0;
        let mut fairleads = 0;
        for part in layout(&sections) {
            let (count, height) =
                if part.name.starts_with("bollard_") && !part.name.ends_with("_bar") {
                    (Some(&mut bollards), part.scale.y * 0.5)
                } else if part.name.starts_with("fairlead_") {
                    (Some(&mut fairleads), part.scale.y * 0.5)
                } else {
                    (None, 0.0)
                };
            let Some(counter) = count else { continue };
            *counter += 1;
            let point = deck(&sections, part.translation.z);
            let base = part.translation.y - height;
            assert!(
                (base - point.y).abs() < 0.03,
                "{}: низ {base:.2}, палуба {:.2}",
                part.name,
                point.y
            );
            assert!(
                part.translation.x.abs() <= point.half_beam,
                "{} за кромкой палубы: x {:.2}, кромка {:.2}",
                part.name,
                part.translation.x,
                point.half_beam
            );
        }
        assert_eq!(bollards, 4, "кнехтов {bollards}");
        assert_eq!(fairleads, 4, "киповых планок {fairleads}");
    }

    /// Мостик — открытая рубка, а не забор на крыше.
    ///
    /// Бульверк стоит **по кромке** плоской части верха: низ на настиле, сам он
    /// не шире настила и не ниже пояса. Раньше это были две прямые балки во всю
    /// длину рубки: кромка верха сужается к концам, балки её не повторяли — и на
    /// снимке получался забор, лежащий поверх крыши.
    #[test]
    fn the_bridge_bulwark_stands_on_the_roof_edge() {
        let sections = sections();
        let parts = layout(&sections);
        let mut segments = 0;
        for part in &parts {
            if !part.name.starts_with("bridge_bulwark_") {
                continue;
            }
            segments += 1;
            let point = structure_top(&sections.tower, part.translation.z);
            let height = part.scale.y;
            let base = part.translation.y - height * 0.5;
            assert!(
                (base - point.y).abs() < 0.05,
                "{}: низ {base:.2}, верх рубки {:.2}",
                part.name,
                point.y
            );
            assert!(
                height > 0.4,
                "{}: ограждение высотой {height:.2} — это полка, а не стенка",
                part.name
            );
            let reach = reach(part).x;
            assert!(
                part.translation.x.abs() + reach <= point.half_beam + 0.05,
                "{} свисает с кромки: x {:.2} + {reach:.2} против кромки {:.2}",
                part.name,
                part.translation.x,
                point.half_beam
            );
        }
        assert!(segments >= 6, "стенок бульверка всего {segments}");
        // Лобовой щит, волноотбойник и кормовой порог — то, что делает верх
        // рубки мостиком, а не площадкой с бортиком.
        for name in ["bridge_screen", "bridge_wind_deflector", "bridge_sill"] {
            assert!(
                parts.iter().any(|part| part.name == name),
                "нет детали {name}"
            );
        }
    }

    /// Площадка наблюдателей: леер в корме верха рубки, стойки — на настиле.
    #[test]
    fn the_wintergarten_is_railed_aft_of_the_bridge() {
        let sections = sections();
        let parts = layout(&sections);
        let crest = sections
            .tower
            .iter()
            .map(SectionRing::top)
            .fold(f32::MIN, f32::max);
        let bridge_aft = sections
            .tower
            .iter()
            .filter(|ring| ring.top() >= crest - 0.15)
            .map(|ring| ring.z)
            .fold(f32::MIN, f32::max);

        let mut posts = 0;
        for part in &parts {
            if !part.name.starts_with("wintergarten_") || part.name.contains("_top_") {
                continue;
            }
            if part.name.contains("_mid_") || part.name.starts_with("wintergarten_aft_") {
                continue;
            }
            posts += 1;
            let point = structure_top(&sections.tower, part.translation.z);
            let height = part.scale.y;
            let base = part.translation.y - height * 0.5;
            assert!(
                (base - point.y).abs() < 0.03,
                "{}: низ {base:.2}, верх рубки {:.2}",
                part.name,
                point.y
            );
            assert!(
                (0.35..=0.60).contains(&height),
                "{}: стойка высотой {height:.2}",
                part.name
            );
            assert!(
                part.translation.x.abs() <= point.half_beam,
                "{} за кромкой настила: x {:.2}, кромка {:.2}",
                part.name,
                part.translation.x,
                point.half_beam
            );
            assert!(
                part.translation.z > bridge_aft,
                "{} стоит впереди мостика: z {:.2}, срез мостика {bridge_aft:.2}",
                part.name,
                part.translation.z
            );
        }
        assert!(posts >= 6, "стоек площадки всего {posts}");
        let aft_rails = parts
            .iter()
            .filter(|part| part.name.starts_with("wintergarten_aft_"))
            .count();
        assert_eq!(aft_rails, 2, "кормовая тетива не замкнута: {aft_rails}");
    }
}
