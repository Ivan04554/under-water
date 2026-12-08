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
use game_data::Compartment;
use game_data::sections::{HullShape, SectionRing, Sections};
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

/// Обводы и отсеки лодки — из этого строится и физика, и разрез.
///
/// Ресурс, а не поле `Vessel`: физике отсеки не нужны (плавучесть считается по
/// прочному корпусу), а разрезу M4 нужны обводы целиком — по ним строится
/// половинка обшивки. Держать это в одном месте — единственный способ не
/// завести «вторую лодку для картинки».
#[derive(Resource, Debug)]
pub struct BoatShape {
    /// Та же таблица сечений, что читает плавучесть.
    pub sections: Sections,
    /// Отсеки из `assets/boats/<id>.ron`: границы, назначение, оборудование.
    pub compartments: Vec<Compartment>,
}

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
    // Отсеки сверяются с **обводами**, а не с ТТХ: прочный корпус 55,1 м, и
    // разрез обязан покрыть именно его. Ошибка здесь — не «красивость»: в M9
    // по этому же списку считается затопление.
    for issue in spec.validate_compartments(sections.hull_span()) {
        warn!("отсеки лодки: {issue}");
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
    // Настил — свой материал: палуба это лист поверх обшивки, и на снимке должно
    // быть видно, где кончается борт. Светлее и шершавее стали борта: настил
    // деревянный — доски поверх обшивки, как и делали на лодках тех лет.
    // Доски, швы и стальной ватервейс вдоль кромки — не отдельные детали, а
    // цвет вершин: материал один, меш один, а рисунок настила остаётся.
    let planking = materials.add(StandardMaterial {
        base_color: Color::srgb(0.33, 0.30, 0.24),
        perceptual_roughness: 0.92,
        metallic: 0.02,
        ..default()
    });
    for (name, rings, color, roughness, metallic) in shells {
        if rings.len() < 2 {
            continue;
        }
        let Loft { shell, deck } = loft(rings);
        commands.spawn((
            // Имя и метка «это снаружи»: по ним разрез M4 спрячет лёгкий
            // корпус, оставив прочный, — резать меш не придётся.
            Name::new(name),
            Exterior,
            ChildOf(root),
            Mesh3d(meshes.add(shell)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                perceptual_roughness: roughness,
                metallic,
                ..default()
            })),
        ));
        if let Some(deck) = deck {
            commands.spawn((
                Name::new(format!("{name}_planking")),
                Exterior,
                ChildOf(root),
                Mesh3d(meshes.add(deck)),
                MeshMaterial3d(planking.clone()),
            ));
        }
    }
    let kit = detail::Kit::new(&mut meshes, &mut materials);
    detail::spawn(&mut commands, &sections, root, &kit);

    // Обводы и отсеки — в ресурс: по ним M4 строит разрез. Это те же числа,
    // что ушли в физику, а не отдельная «модель для картинки».
    commands.insert_resource(BoatShape {
        sections: sections.clone(),
        compartments: spec.compartments.clone(),
    });

    commands.insert_resource(Vessel {
        boat,
        autopilot,
        water,
    });
}

/// Меши лофта: обшивка и — если верх сечения плоский — настил отдельной лентой.
///
/// Палуба отделена от борта не геометрией (контур один и тот же), а материалом:
/// настил — лист поверх обшивки, и на снимке должно быть видно, где кончается
/// борт и начинается палуба. Дублировать поверхность, подняв её на пару
/// сантиметров, значило бы ловить z-fighting и ступеньки на седловатости;
/// поэтому плоская полоса верха просто вырезается из обшивки и уходит в свой меш.
struct Loft {
    /// Борта и днище, с заглушками на концах.
    shell: Mesh,
    /// Настил: плоский верх сечения, разбитый на доски (цвет — вершинный).
    /// `None`, если верх сходится в диаметраль (прочный корпус) — крыть нечего.
    deck: Option<Mesh>,
}

/// Меш лофтом по сечениям: кольца, сшитые в ленту, плюс заглушки на концах.
///
/// Строится из той же таблицы, что уходит в [`Hull`]: если контур кривой, то
/// кривым будет и то, что видно, и то, что плавает.
///
/// Лента рвётся на **скуловом шве** — в точках наибольшей полуширины — и на
/// **кромках настила**. Вершины там дублируются, поэтому нормали по обе стороны
/// шва считаются отдельно, и излом борта виден как ребро, а не как мягкий
/// перегиб: сглаживание нормалей через общую вершину съело бы его так же, как
/// съедало скулу суперэллипса.
fn loft(rings: &[SectionRing]) -> Loft {
    // Полосы режет срединное сечение: у штевней контур вырожден, а структура
    // полос у всех сечений набора одна и та же — она задана построением.
    let bands = bands(&rings[rings.len() / 2].outline);
    let shell = band_mesh(rings, &bands.shell, true);
    let deck = bands.deck.map(|band| planking_mesh(rings, band));
    Loft { shell, deck }
}

/// Настил досками: полоса верха, разбитая на доски, швы и ватервейс.
///
/// Палуба VIIB — деревянные доски по стальному ватервейсу вдоль кромки. На
/// однотонном листе этого не видно: палуба читается куском краски, и весь
/// настил пропадает. Разбиение идёт **долями полуширины**, а не метрами: к
/// штевням палуба сходится, и доски постоянной ширины там либо вылезли бы за
/// кромку, либо выродились в ноль. Доля даёт ту же разводку, что на чертеже:
/// доски сбегаются к форштевню вместе с палубой.
///
/// Цвет — **вершинный**: `StandardMaterial` умножает свой цвет на цвет вершины,
/// поэтому доски, швы и ватервейс — один меш с одним материалом, а не сотня
/// полосок-деталей. Швы при этом остаются в геометрии: без разбиения на
/// колонки цвет вершины размазался бы по всей полуширине и дал градиент вместо
/// доски.
fn planking_mesh(rings: &[SectionRing], band: (usize, usize)) -> Mesh {
    /// Досок на половину палубы. Восемь — ровно столько, сколько читается в
    /// окне осмотра; больше превращается в муар на снимке 640×360.
    const PLANKS: usize = 8;
    /// Шов: 0,018 полуширины — на миделе лёгкого корпуса это 5 см.
    const SEAM: f32 = 0.018;
    /// Ватервейс — стальная полоса вдоль кромки палубы.
    const WATERWAY: f32 = 0.10;
    /// Доска светлее или темнее соседней: ровный лист краски читается
    /// пластиком, а разводка досок — деревом.
    const SHADES: [f32; 3] = [1.0, 0.94, 1.06];
    /// Шов и ватервейс — множители к тому же цвету материала. У ватервейса он
    /// сдвинут в холодный тон: сталь, а не доска.
    const SEAM_COLOR: [f32; 4] = [0.40, 0.38, 0.34, 1.0];
    const WATERWAY_COLOR: [f32; 4] = [0.46, 0.48, 0.52, 1.0];

    // Колонки половины палубы от диаметрали к кромке: (от, до, множитель).
    // В центре — половина шва: с другой половиной он складывается в один шов
    // по диаметрали, как у настоящего настила.
    let seams = PLANKS as f32 - 0.5;
    let plank = (1.0 - WATERWAY - SEAM * seams) / PLANKS as f32;
    let mut columns: Vec<(f32, f32, [f32; 4])> = Vec::with_capacity(2 * PLANKS + 1);
    columns.push((0.0, SEAM * 0.5, SEAM_COLOR));
    let mut u = SEAM * 0.5;
    for index in 0..PLANKS {
        let shade = SHADES[index % SHADES.len()];
        columns.push((u, u + plank, [shade, shade * 0.97, shade * 0.90, 1.0]));
        u += plank;
        if index + 1 < PLANKS {
            columns.push((u, u + SEAM, SEAM_COLOR));
            u += SEAM;
        }
    }
    columns.push((u, 1.0, WATERWAY_COLOR));

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for side in [1.0_f32, -1.0] {
        for &(from, to, color) in &columns {
            for row in 0..rings.len() - 1 {
                // Кромка палубы в этом сечении: её полуширина и высота. Верх
                // ровный по построению контура, поэтому доска — плоскость.
                let near = &rings[row];
                let far = &rings[row + 1];
                let (near_edge, far_edge) = (near.outline[band.0], far.outline[band.0]);
                let base = positions.len() as u32;
                for (ring, edge) in [(near, near_edge), (far, far_edge)] {
                    for step in [from, to] {
                        positions.push([side * step * edge[0], edge[1], ring.z]);
                        colors.push(color);
                    }
                }
                // Обход — как у обшивки: полоса идёт от диаметрали к кромке,
                // поэтому у правого борта винты развёрнуты.
                let (a, b, d, c) = (base, base + 1, base + 2, base + 3);
                if side > 0.0 {
                    indices.extend_from_slice(&[a, c, b, a, d, c]);
                } else {
                    indices.extend_from_slice(&[a, b, c, a, c, d]);
                }
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh.compute_normals();
    mesh
}

/// Полосы ленты: обшивка (более одной — когда есть скула и настил) и настил.
#[derive(Debug)]
struct Bands {
    /// Полосы обшивки: (от, до) включительно; `до` может быть ≥ длины кольца —
    /// лента замыкается через остаток.
    shell: Vec<(usize, usize)>,
    /// Полоса настила, если верх плоский.
    deck: Option<(usize, usize)>,
}

/// Разложить кольцо на полосы: днище, два борта, настил.
fn bands(outline: &[[f32; 2]]) -> Bands {
    let ring = outline.len();
    // Сечение сходится в диаметраль (нос прочного корпуса): рвать нечего.
    let Some((starboard, port)) = chine_seams(outline) else {
        return Bands {
            shell: vec![(0, ring)],
            deck: None,
        };
    };
    let Some((first, last)) = planking_edges(outline) else {
        // Настила нет: борт и палуба — одна лента через верх.
        return Bands {
            shell: vec![(starboard, port), (port, starboard + ring)],
            deck: None,
        };
    };
    Bands {
        shell: vec![
            // Правый борт: от скулы к кромке настила.
            (starboard, first),
            // Днище: через киль под другой борт.
            (port, starboard + ring),
            // Левый борт: от кромки настила к скуле.
            (last, port),
        ],
        deck: Some((first, last)),
    }
}

/// Лента по полосам. У каждой полосы свои вершины: на швах нормали ломаются, и
/// ребро скулы не сглаживается.
fn band_mesh(rings: &[SectionRing], bands: &[(usize, usize)], caps: bool) -> Mesh {
    let ring = rings[0].outline.len();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for &(from, to) in bands {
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
    if caps {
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

/// Полоса настила: две кромки палубы и точка на диаметрали между ними.
///
/// Верх сечения строится как «кромка палубы → точка на диаметрали → другая
/// кромка», поэтому настил — ровно эта полоса. Нет её у прочного корпуса: он
/// сходится в диаметраль с полушириной 2 см, и «палубой» там была бы щель.
fn planking_edges(outline: &[[f32; 2]]) -> Option<(usize, usize)> {
    /// Настил уже 15 см — это не палуба, а кромка.
    const MIN_WIDTH: f32 = 0.15;

    let top = outline
        .iter()
        .map(|point| point[1])
        .fold(f32::MIN, f32::max);
    let mut starboard = (0_usize, f32::MIN);
    let mut port = (0_usize, f32::MAX);
    for (index, point) in outline.iter().enumerate() {
        if (point[1] - top).abs() > 1.0e-3 {
            continue;
        }
        if point[0] > starboard.1 {
            starboard = (index, point[0]);
        }
        if point[0] < port.1 {
            port = (index, point[0]);
        }
    }
    if starboard.1 - port.1 < MIN_WIDTH {
        return None;
    }
    Some((starboard.0, port.0))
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

/// Половинка обшивки — разрез по диаметральной плоскости (M4).
///
/// Оставляем **левый** борт: контур сечения собран как «киль → правый борт →
/// палуба по диаметрали → левый борт», поэтому левая половина — это хвост
/// кольца от точки на диаметрали (`ring/2`) до киля (`0`). Обе крайние точки
/// контура лежат ровно на `x = 0`, поэтому кромка разреза идёт по диаметрали, а
/// не по «примерно середине»: резать готовый меш по экранной плоскости значило
/// бы получить рваный край и открытые торцы вместо обвода.
///
/// Обход вершин тот же, что у целой ленты, поэтому нормали смотрят наружу;
/// материал разреза рисуется с `cull_mode: None`, и внутренняя сторона борта
/// видна с правого борта — оттуда и смотрит камера приёмки.
pub(crate) fn half_shell(rings: &[SectionRing]) -> Mesh {
    let ring = rings[0].outline.len();
    let half = ring / 2;
    // Точки от диаметрали до киля включительно: она же — кромка разреза.
    let arc = ring - half + 1;

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(rings.len() * arc);
    for section in rings {
        for step in 0..arc {
            let point = section.outline[(half + step) % ring];
            positions.push([point[0], point[1], section.z]);
        }
    }

    let mut indices: Vec<u32> = Vec::with_capacity((rings.len() - 1) * (arc - 1) * 6);
    for row in 0..rings.len() - 1 {
        for step in 0..arc - 1 {
            let a = (row * arc + step) as u32;
            let b = a + 1;
            let d = a + arc as u32;
            let c = d + 1;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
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

/// Сечение на произвольной позиции `z` — «шпангоут» между табличными.
///
/// Резать по ближайшему табличному сечению значило бы, что `--section-z=8,5`
/// режет там, где стоит шпангоут (9,3 м), и флаг перестал бы быть
/// воспроизводимым. Точки соседних контуров соответствуют друг другу (это одно
/// и то же кольцо), поэтому линейная интерполяция даёт настоящий шпангоут на
/// заданной позиции.
pub(crate) fn ring_at(rings: &[SectionRing], z: f32) -> Option<SectionRing> {
    let first = rings.iter().position(|ring| ring.z >= z)?;
    let aft = &rings[first];
    if (aft.z - z).abs() < 1e-4 {
        return Some(aft.clone());
    }
    let before = rings.get(first.checked_sub(1)?)?;
    let span = aft.z - before.z;
    if span.abs() < f32::EPSILON {
        return Some(aft.clone());
    }
    let t = (z - before.z) / span;
    let outline = before
        .outline
        .iter()
        .zip(aft.outline.iter())
        .map(|(a, b)| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
        .collect();
    Some(SectionRing { z, outline })
}

/// Обшивка без носовой части — разрез по шпангоуту `z_cut` (M4).
///
/// Остаётся кормовая часть от точного шпангоута на `z_cut`; торец разреза не
/// закрывается заглушкой (`caps: false`), иначе вместо «внутри лодки» в кадре
/// была бы закрашенная плоскость. Полосы считаются по среднему сечению
/// оставшейся части — скуловой шов и кромка настила те же, что у целой лодки.
///
/// `None`, если резать нечего: секущая плоскость вне корпуса.
pub(crate) fn truncated_shell(rings: &[SectionRing], z_cut: f32) -> Option<Mesh> {
    let cut = ring_at(rings, z_cut)?;
    let first = rings.iter().position(|ring| ring.z > z_cut)?;
    let mut aft: Vec<SectionRing> = Vec::with_capacity(rings.len() - first + 1);
    aft.push(cut);
    aft.extend_from_slice(&rings[first..]);
    if aft.len() < 2 {
        return None;
    }
    let bands = bands(&aft[aft.len() / 2].outline);
    Some(band_mesh(&aft, &bands.shell, false))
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
pub fn update_hud(
    vessel: Res<Vessel>,
    args: Option<Res<Args>>,
    mut hud: Query<&mut Text, With<Hud>>,
) {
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

    // Заголовок называет то, что видно в кадре: снаружи — корпус, в разрезе —
    // отсеки. Иначе снимок разреза подписан «корпус с навесным».
    let section = args.map(|args| args.section).unwrap_or_default();
    let title = match section {
        crate::dev::Section::Diametral => "UNDER WATER · M4 — разрез по диаметрали: отсеки",
        crate::dev::Section::Frame => "UNDER WATER · M4 — разрез по шпангоуту",
        crate::dev::Section::Off => {
            "UNDER WATER · M3 — корпус Type VIIB: скула, киль, настил, мостик, навесное"
        }
    };

    *text = Text::new(format!(
        "{title}\n\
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

    /// Лофт не выходит за свои же сечения.
    ///
    /// Полосы режутся по индексам кольца, и ошибка в индексах даёт не «кривой
    /// борт», а треугольник, улетевший на другой конец лодки. Поэтому проверка
    /// простая: все вершины меша лежат в габарите набора сечений.
    #[test]
    fn the_loft_stays_inside_its_sections() {
        use bevy::mesh::VertexAttributeValues;
        use game_data::sections::HullShape;

        const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
        let sections = HullShape::from_ron(SHAPE)
            .expect("обводы VIIB разбираются")
            .generate()
            .expect("обводы VIIB достраиваются");
        for (name, rings) in [
            ("прочный корпус", &sections.hull),
            ("лёгкий корпус", &sections.deck),
            ("рубка", &sections.tower),
        ] {
            let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for ring in rings {
                for point in &ring.outline {
                    low = low.min(Vec3::new(point[0], point[1], ring.z));
                    high = high.max(Vec3::new(point[0], point[1], ring.z));
                }
            }
            let Loft { shell, deck } = loft(rings);
            for (band, mesh) in [("обшивка", Some(&shell)), ("настил", deck.as_ref())]
            {
                let Some(mesh) = mesh else { continue };
                let Some(VertexAttributeValues::Float32x3(positions)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    continue;
                };
                for position in positions {
                    let point = Vec3::from(*position);
                    assert!(
                        point.cmpge(low - Vec3::splat(1e-3)).all()
                            && point.cmple(high + Vec3::splat(1e-3)).all(),
                        "{name}, {band}: вершина {point:?} вне габарита {low:?}..{high:?}"
                    );
                }
            }
        }
    }

    /// Скуловой шов: на скуле вершины разведены, и нормали по обе стороны
    /// расходятся. Иначе сглаживание через общую вершину съедает излом, и борт
    /// снова выглядит мягким перегибом — как было с суперэллипсом.
    ///
    /// Там же проверяется настил: плоская полоса верха уходит в отдельный меш
    /// (своим материалом), а не остаётся частью обшивки.
    #[test]
    fn loft_keeps_the_chine_edge_hard_and_the_deck_flat() {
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

        let Loft { shell, deck } = loft(rings);
        let deck = deck.expect("плоский верх лёгкого корпуса не отделён в настил");
        let Some(VertexAttributeValues::Float32x3(positions)) =
            shell.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("у меша обшивки нет позиций");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            shell.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("у меша обшивки нет нормалей");
        };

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

        // Настил: плоский (нормали вверх) и разбит на доски — по одному
        // четырёхвершинному квадру на колонку и пролёт, а не по три точки на
        // сечение, как было у однотонного листа.
        let Some(VertexAttributeValues::Float32x3(deck_positions)) =
            deck.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("у настила нет позиций");
        };
        let Some(VertexAttributeValues::Float32x3(deck_normals)) =
            deck.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("у настила нет нормалей");
        };
        assert!(
            deck_positions.len() > rings.len() * 3,
            "настил не разбит на доски: {} вершин",
            deck_positions.len()
        );
        for normal in deck_normals {
            assert!(
                normal[1] > 0.95,
                "настил не горизонтален: нормаль {normal:?}"
            );
        }
    }

    /// Настил — доски до самой кромки палубы, а не полоса краски.
    ///
    /// Проверяются три вещи, и каждая ломается от одной неверной доли в
    /// [`planking_mesh`]: настил лежит на палубе (высота сечения), доходит до
    /// кромки (полуширина сечения) и несёт цвет вершин — без него материал
    /// однотонный, и разбиения не видно, хотя геометрия есть.
    #[test]
    fn the_deck_is_planked_to_the_edge() {
        use bevy::mesh::VertexAttributeValues;
        use game_data::sections::HullShape;

        const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
        let sections = HullShape::from_ron(SHAPE)
            .expect("обводы VIIB разбираются")
            .generate()
            .expect("обводы VIIB достраиваются");
        let rings = &sections.deck;
        let (first, _) =
            planking_edges(&rings[rings.len() / 2].outline).expect("у лёгкого корпуса есть настил");
        // Полуширина настила по длине: на неё сверяется край доски.
        let widest = rings
            .iter()
            .map(|ring| ring.outline[first][0])
            .fold(0.0_f32, f32::max);

        let Loft { deck, .. } = loft(rings);
        let deck = deck.expect("плоский верх лёгкого корпуса не отделён в настил");
        let Some(VertexAttributeValues::Float32x3(positions)) =
            deck.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("у настила нет позиций");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = deck.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("у настила нет цвета вершин — доски не будут видны");
        };

        // Каждая вершина лежит на палубе своего сечения и не выходит за кромку.
        for position in positions {
            let z = position[2];
            let ring = rings
                .iter()
                .find(|ring| (ring.z - z).abs() < 1e-4)
                .unwrap_or_else(|| panic!("вершина настила на z = {z} вне сечений"));
            let edge = ring.outline[first];
            assert!(
                (position[1] - edge[1]).abs() < 1e-3,
                "доска не на палубе: {:.3} при палубе {:.3}",
                position[1],
                edge[1]
            );
            assert!(
                position[0].abs() <= edge[0] + 1e-3,
                "доска вылезла за кромку: {:.3} при полуширине {:.3}",
                position[0].abs(),
                edge[0]
            );
        }
        // Доходит ли настил до кромки: иначе вдоль борта осталась бы полоса
        // обшивки без цвета настила.
        let outermost = positions
            .iter()
            .map(|position| position[0].abs())
            .fold(0.0_f32, f32::max);
        assert!(
            (outermost - widest).abs() < 1e-3,
            "настил кончается на {outermost:.3}, а палуба — на {widest:.3}"
        );

        // Цвет: доски в нескольких тонах, шов темнее доски, ватервейс у кромки
        // холоднее (сталь, а не дерево).
        let mut lightest = 0.0_f32;
        let mut darkest = f32::MAX;
        for color in colors {
            let luminance = color[0] + color[1] + color[2];
            lightest = lightest.max(luminance);
            darkest = darkest.min(luminance);
        }
        assert!(
            lightest / darkest > 2.0,
            "настил однотонный: {darkest:.2}…{lightest:.2}"
        );
        let waterway: Vec<&[f32; 4]> = positions
            .iter()
            .zip(colors.iter())
            .filter(|(position, _)| (position[0].abs() - widest).abs() < 1e-3)
            .map(|(_, color)| color)
            .collect();
        assert!(!waterway.is_empty(), "у кромки нет вершин ватервейса");
        for color in waterway {
            assert!(color[2] > color[0], "ватервейс не стальной: цвет {color:?}");
        }
    }

    /// Разрез по диаметрали: остаётся один борт, кромка — ровно по `x = 0`.
    ///
    /// Проверяется то, что видно в кадре и что ломается от одной ошибки в
    /// индексах: ни одной вершины с правого борта (иначе разрез «просвечивает»
    /// полосой), кромка начинается на палубе и кончается на киле (иначе
    /// остаётся щель по диаметрали), и меш доходит до обоих штевней.
    #[test]
    fn the_diametral_cut_keeps_one_board() {
        use bevy::mesh::VertexAttributeValues;
        use game_data::sections::HullShape;

        const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
        let sections = HullShape::from_ron(SHAPE)
            .expect("обводы VIIB разбираются")
            .generate()
            .expect("обводы VIIB достраиваются");
        let rings = &sections.hull;

        let mesh = half_shell(rings);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("у половинки обшивки нет позиций");
        };
        assert_eq!(
            positions.len(),
            rings.len() * (rings[0].outline.len() / 2 + 1),
            "половинка собрана не по половине кольца"
        );

        // Правого борта нет: ось X в корпусе — полуширина, +X — правый борт.
        let starboard = positions
            .iter()
            .map(|position| position[0])
            .fold(f32::MIN, f32::max);
        assert!(
            starboard <= 1e-4,
            "в разрезе остался правый борт: x до {starboard:.3} м"
        );

        // Кромка разреза: на каждом сечении есть точка на палубе и на киле.
        for ring in rings {
            let on_diametral: Vec<&[f32; 3]> = positions
                .iter()
                .filter(|position| (position[2] - ring.z).abs() < 1e-4)
                .filter(|position| position[0].abs() < 1e-4)
                .collect();
            assert_eq!(
                on_diametral.len(),
                2,
                "на z = {:.1} м кромка разреза не от палубы до киля",
                ring.z
            );
            let (low, high) = on_diametral.iter().fold((f32::MAX, f32::MIN), |acc, p| {
                (acc.0.min(p[1]), acc.1.max(p[1]))
            });
            assert!((low - ring.bottom()).abs() < 1e-3, "кромка не на киле");
            assert!((high - ring.top()).abs() < 1e-3, "кромка не на палубе");
        }

        // Разрез идёт по всей длине прочного корпуса, а не по её половине.
        let (nose, stern) = sections.hull_span();
        let (z_min, z_max) = positions.iter().fold((f32::MAX, f32::MIN), |acc, p| {
            (acc.0.min(p[2]), acc.1.max(p[2]))
        });
        assert!((z_min - nose).abs() < 1e-3 && (z_max - stern).abs() < 1e-3);

        // Нормали наружу: на киле смотрят вниз, на палубе — вверх. Иначе
        // внутренняя сторона борта была бы освещена «изнутри» и разрез читался
        // бы вывернутым наизнанку.
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("у половинки обшивки нет нормалей");
        };
        for (position, normal) in positions.iter().zip(normals.iter()) {
            if position[1] < 0.2 {
                assert!(normal[1] < -0.5, "нормаль киля не вниз: {normal:?}");
            }
            if position[1] > 4.5 {
                assert!(normal[1] > 0.5, "нормаль палубы не вверх: {normal:?}");
            }
        }
    }

    /// Разрез по шпангоуту: носовая часть снята, кормовая на месте.
    ///
    /// Торец не заглушен — иначе в кадре была бы плоскость вместо внутренностей.
    /// Поэтому проверяется, что меш кончается точно на секущей плоскости и что
    /// треугольников меньше, чем у целой обшивки, но не ноль.
    #[test]
    fn the_frame_cut_drops_the_bow() {
        use bevy::mesh::VertexAttributeValues;
        use game_data::sections::HullShape;

        const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");
        let sections = HullShape::from_ron(SHAPE)
            .expect("обводы VIIB разбираются")
            .generate()
            .expect("обводы VIIB достраиваются");
        let rings = &sections.hull;
        let (nose, stern) = sections.hull_span();

        let cut = 0.0;
        for cut in [cut, 8.5, -19.0] {
            let mesh = truncated_shell(rings, cut).expect("шпангоут внутри корпуса режется");
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("у обрезанной обшивки нет позиций");
            };
            let (z_min, z_max) = positions.iter().fold((f32::MAX, f32::MIN), |acc, p| {
                (acc.0.min(p[2]), acc.1.max(p[2]))
            });
            assert!(
                (z_min - cut).abs() < 1e-3,
                "срез не на шпангоуте {cut}: {z_min}"
            );
            assert!((z_max - stern).abs() < 1e-3, "корма потерялась: {z_max}");
            assert!(z_min > nose + 1.0, "нос не снят: {z_min}");
        }

        // Резать нечего: секущая плоскость за кормой или вплотную к срезу.
        assert!(truncated_shell(rings, stern + 1.0).is_none());
        assert!(truncated_shell(rings, stern).is_none());
        assert!(truncated_shell(rings, nose - 1.0).is_none());
        // Нос — это не «меньше двух сечений», а законный разрез: остаётся всё.
        assert!(truncated_shell(rings, nose).is_some());
    }
}
