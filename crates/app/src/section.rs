//! Разрез лодки: `--section=dp|frame` (M4).
//!
//! Задача вехи — показать, что внутри, и сделать это **данными, а не
//! картинкой**. Поэтому здесь нет ни нарисованных «отсеков на глаз», ни
//! вырезания меша по экранной плоскости:
//!
//! * половинка обшивки строится из той же таблицы сечений, что читает
//!   плавучесть ([`crate::vessel::half_shell`],
//!   [`crate::vessel::truncated_shell`]), — кромка разреза идёт ровно по
//!   диаметрали;
//! * объёмы отсеков — из списка `compartments` в `assets/boats/<id>.ron`:
//!   границы по z оттуда же, а ширина и высота — по фактическим сечениям
//!   прочного корпуса в этих границах;
//! * наружное (обшивка лёгкого корпуса, рубка, навесное) прячется по метке
//!   [`Exterior`], которую навесили ещё в M3. Пересобирать меш лодки для
//!   переключения вида не нужно.
//!
//! Подписи отсеков — не часть 3D-сцены: они живут в интерфейсе окна осмотра и
//! каждый кадр ставятся на проекцию середины отсека. Поэтому снимок разреза
//! повторяем командой: `--inspect --inspect-view=beam --inspect-zoom=0.70
//! --section=dp --shot-window=inspect --shot=…`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use game_data::CompartmentKind;
use game_data::sections::{SectionRing, Sections};

use crate::detail::Exterior;
use crate::dev::{Args, Section};
use crate::inspect::InspectCamera;
use crate::vessel::{BoatMesh, BoatShape, half_shell, truncated_shell};
use crate::{ScaleRod, SeaSurface};

/// Отступ объёма отсека от обшивки снизу, м: под отсеками — междудонные
/// балки и балластные цистерны, и коробка отсека не должна лежать на днище.
///
/// Не «на глаз»: коробка не должна протыкать скулу (иначе на разрезе видно
/// цветной клин снаружи корпуса) и не должна сливаться с обшивкой в одну
/// поверхность — на кромке разреза это даёт z-fighting.
const BOTTOM_INSET_M: f32 = 0.32;
/// Отступ сверху, м: над отсеками — настил, палуба-цистерна и палубные
/// цистерны. Больше нижнего намеренно: полоса обшивки над отсеками и есть то,
/// по чему на разрезе видно, что это лодка, а не ряд ящиков.
const TOP_INSET_M: f32 = 0.95;
/// Доля полуширины корпуса, которую занимает объём отсека.
///
/// Меньше половины: объём отсека — то, что внутри переборок, а не «весь
/// корпус». С полной шириной отсеки на виде с борта закрывают обшивку целиком,
/// и разрез читается стеной ящиков.
const WIDTH_SHARE: f32 = 0.62;
/// Длина одного среза отсека, м.
///
/// Отсек строится не одной коробкой, а рядом срезов: корпус сужается к штевням,
/// и одна коробка на весь отсек вылезает за обшивку на узком конце (у носового
/// отсека — на добрый метр). Срезы идут вплотную и читаются одним объёмом.
const PIECE_M: f32 = 2.0;
/// Толщина переборки на разрезе, м. Не ноль: плоскость нулевой толщины
/// исчезает от малейшего сдвига камеры.
const BULKHEAD_M: f32 = 0.07;
/// Сколько точек по длине усредняется на отсек.
///
/// Ширина берётся **средняя**: у носа прочный корпус сходится на нет, и отсек,
/// построенный по носовому шпангоуту, был бы иглой в 60 см, хотя в середине он
/// полный. Это не подгонка формы, а честное «в среднем по отсеку».
const SAMPLES: usize = 9;
/// Кегль подписи отсека в окне осмотра, логические пиксели.
const LABEL_SIZE: f32 = 14.0;
/// Насколько поднять подпись над серединой отсека, пиксели: первый ряд.
const LABEL_LIFT: f32 = 30.0;
/// Второй ряд подписей — чуть выше середины отсека. Два ряда нужны потому,
/// что соседние отсеки разной длины, а подписи — нет: в один ряд длинное
/// название кормы налезает на моторный отсек.
const LABEL_LIFT_ALT: f32 = 6.0;

/// Разрез открыт, подписи есть куда ставить.
#[derive(Resource)]
pub struct SectionView {
    /// Камера, к которой привязаны подписи (окно осмотра).
    pub camera: Entity,
    /// Куда смотрит камера осмотра в разрезе — в координатах корпуса.
    ///
    /// Не начало координат: прочный корпус несимметричен (он идёт от −32 до
    /// 23,1 м), и в разрезе в кадре именно он. Камера, нацеленная на `z = 0`,
    /// ставит лодку вполкадра вправо — так и было на первом снимке.
    pub focus: Vec3,
}

/// Подпись отсека, привязанная к точке в координатах корпуса.
#[derive(Component)]
pub struct CompartmentLabel {
    /// Середина отсека в координатах корпуса, м.
    pub anchor: Vec3,
    /// Полуширина подписи в пикселях: подпись ставится по центру отсека.
    pub half_width: f32,
    /// Сдвиг по вертикали в пикселях: подписи соседних отсеков идут в двух
    /// рядах, иначе длинное «Кормовой торпедный» налезает на «Электромоторный» —
    /// отсек кормы всего 5,6 м против 10 м у моторного.
    pub lift: f32,
}

/// Ставить ли разрез: `--section=<dp|frame>`.
pub fn requested(args: Option<Res<Args>>) -> bool {
    args.is_some_and(|args| args.section.on())
}

/// Цвет отсека по назначению: торпедный, аккумуляторный, дизельный, жилой…
///
/// Цвет не украшение: по нему на разрезе видно, что дизельный отсек — самый
/// длинный, а аккумуляторный стоит между торпедным и центральным постом.
fn kind_color(kind: CompartmentKind) -> Color {
    match kind {
        CompartmentKind::Torpedo => Color::srgb(0.34, 0.15, 0.12),
        CompartmentKind::Battery => Color::srgb(0.27, 0.27, 0.11),
        CompartmentKind::Control => Color::srgb(0.19, 0.25, 0.33),
        CompartmentKind::Living => Color::srgb(0.35, 0.29, 0.21),
        CompartmentKind::Diesel => Color::srgb(0.33, 0.21, 0.10),
        CompartmentKind::Motor => Color::srgb(0.17, 0.27, 0.28),
    }
}

/// Слабое собственное свечение в тон материала.
///
/// Отсеки изнутри освещены только небом: переборка, повёрнутая от солнца,
/// читается чёрной дырой. Небольшая прибавка к цвету делает срез читаемым, но
/// не превращает разрез в неон — это подсветка чертежа, а не источник света.
fn dim_glow(color: Color) -> LinearRgba {
    let linear = color.to_linear();
    LinearRgba::new(
        linear.red * 0.12,
        linear.green * 0.12,
        linear.blue * 0.12,
        1.0,
    )
}

/// Объём отсека внутри прочного корпуса: центр и габарит коробки.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Interior {
    centre: Vec3,
    size: Vec3,
}

/// Ассеты, которые нужны разрезу: меши, материалы и шрифт подписей.
///
/// Отдельной группой, а не шестью параметрами: у системы разреза и без того
/// семь аргументов, и «ещё три» превращают сигнатуру в нечитаемую.
#[derive(SystemParam)]
pub struct SectionAssets<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    fonts: Res<'w, AssetServer>,
}

/// Вписать отрезок `[from, to]` в прочный корпус.
fn interior(sections: &Sections, from: f32, to: f32) -> Option<Interior> {
    let rings = &sections.hull;
    if rings.len() < 2 || to - from < 0.2 {
        return None;
    }
    let (mut bottom, mut top, mut half) = (0.0_f32, 0.0_f32, 0.0_f32);
    for step in 0..SAMPLES {
        let t = step as f32 / (SAMPLES - 1) as f32;
        let ring = nearest_ring(rings, from + (to - from) * t)?;
        bottom += ring.bottom();
        top += ring.top();
        half += ring.half_width();
    }
    let count = SAMPLES as f32;
    let bottom = bottom / count + BOTTOM_INSET_M;
    let top = top / count - TOP_INSET_M;
    let half = half / count * WIDTH_SHARE;
    let length = to - from;
    if top <= bottom || half <= 0.0 || length <= 0.0 {
        return None;
    }
    Some(Interior {
        centre: Vec3::new(0.0, 0.5 * (bottom + top), 0.5 * (from + to)),
        size: Vec3::new(2.0 * half, top - bottom, length),
    })
}

/// Ближайшее сечение к позиции `z`.
fn nearest_ring(rings: &[SectionRing], z: f32) -> Option<&SectionRing> {
    rings
        .iter()
        .min_by(|a, b| (a.z - z).abs().total_cmp(&(b.z - z).abs()))
}

/// Оценка полуширины подписи в пикселях.
///
/// Точная ширина текста до отрисовки неизвестна, а ждать раскладки UI, чтобы
/// сдвинуть подпись, — значит показывать её на кадр позже. Для кегля
/// [`LABEL_SIZE`] средний глиф DejaVu Sans — 0,62 кегля; ошибка в пару
/// пикселей подпись не портит.
fn label_half_width(text: &str) -> f32 {
    let glyphs = text.chars().count() as f32;
    0.5 * (glyphs * 0.62 * LABEL_SIZE + 10.0)
}

/// Что в сцене прячется в разрезе: вода и мерная рейка.
type SceneProps<'w, 's> =
    Query<'w, 's, &'static mut Visibility, Or<(With<SeaSurface>, With<ScaleRod>)>>;

/// Спрятать то, что мешает смотреть внутрь лодки: воду и мерную рейку.
///
/// Это не «убрать море из игры»: разрез — режим осмотра, и в нём сцена важнее
/// декораций. Вода полупрозрачная и лежит выше отсеков, а рейка стоит между
/// камерой приёмки и корпусом.
pub fn hide_scene(mut scene: SceneProps) {
    for mut visibility in &mut scene {
        *visibility = Visibility::Hidden;
    }
}

/// Построить разрез: спрятать наружное, поставить обшивку и отсеки.
///
/// Запускается на старте после `vessel::setup_vessel` (нужны обводы и корень
/// лодки) и после `inspect::setup_inspect` (подписи ставятся в окно осмотра).
pub fn setup_section(
    mut commands: Commands,
    args: Res<Args>,
    shape: Option<Res<BoatShape>>,
    roots: Query<Entity, With<BoatMesh>>,
    mut exterior: Query<&mut Visibility, With<Exterior>>,
    inspect_cameras: Query<Entity, With<InspectCamera>>,
    mut assets: SectionAssets,
) {
    if !args.section.on() {
        return;
    }
    let Some(shape) = shape else {
        warn!("разрез: нет обводов лодки — резать нечего");
        return;
    };
    let Ok(root) = roots.single() else {
        warn!("разрез: не найден корень лодки");
        return;
    };
    let shell = match args.section {
        Section::Diametral => half_shell(&shape.sections.hull),
        Section::Frame => match truncated_shell(&shape.sections.hull, args.section_z) {
            Some(mesh) => mesh,
            None => {
                warn!(
                    "разрез: шпангоут z = {:.1} м вне корпуса — резать нечего",
                    args.section_z
                );
                return;
            }
        },
        Section::Off => return,
    };

    // Наружное — прочь. Метка `Exterior` ставилась в M3 именно для этого:
    // прячется и лёгкий корпус с настилом, и рубка, и всё навесное — одним
    // запросом, без пересборки меша.
    let mut hidden = 0;
    for mut visibility in &mut exterior {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
            hidden += 1;
        }
    }

    // Обшивка разреза. `double_sided` нужен не «на всякий случай»: камера
    // смотрит на внутреннюю сторону оставленного борта, и с отсечением задних
    // граней её бы просто не было в кадре. Нормали шейдер разворачивает сам.
    // Цвет светлее внешней обшивки: изнутри корпус освещён ambient'ом, и с
    // тёмной сталью разрез читался чёрной полосой без обвода.
    commands.spawn((
        Name::new("section_shell"),
        ChildOf(root),
        Mesh3d(assets.meshes.add(shell)),
        MeshMaterial3d(assets.materials.add(StandardMaterial {
            base_color: Color::srgb(0.44, 0.46, 0.45),
            emissive: dim_glow(Color::srgb(0.44, 0.46, 0.45)),
            perceptual_roughness: 0.68,
            metallic: 0.28,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
    ));

    let cube = assets.meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let kinds = [
        CompartmentKind::Torpedo,
        CompartmentKind::Battery,
        CompartmentKind::Control,
        CompartmentKind::Living,
        CompartmentKind::Diesel,
        CompartmentKind::Motor,
    ];
    let paint: Vec<(CompartmentKind, Handle<StandardMaterial>)> = kinds
        .into_iter()
        .map(|kind| {
            let material = assets.materials.add(StandardMaterial {
                base_color: kind_color(kind),
                emissive: dim_glow(kind_color(kind)),
                perceptual_roughness: 0.78,
                metallic: 0.04,
                ..default()
            });
            (kind, material)
        })
        .collect();
    let bulkhead = assets.materials.add(StandardMaterial {
        base_color: Color::srgb(0.30, 0.31, 0.30),
        emissive: dim_glow(Color::srgb(0.30, 0.31, 0.30)),
        perceptual_roughness: 0.66,
        metallic: 0.38,
        ..default()
    });

    let (hull_nose, hull_stern) = shape.sections.hull_span();
    // Что уже снято секущей плоскостью: у разреза по шпангоуту это всё, что
    // впереди него, — отсеки там не рисуются, иначе они висели бы в воздухе.
    let cut_at = match args.section {
        Section::Frame => args.section_z,
        _ => hull_nose - 1.0,
    };

    let mut anchors: Vec<(String, String, Vec3)> = Vec::new();
    for part in &shape.compartments {
        if part.z_to <= cut_at + 1e-3 {
            continue;
        }
        let from = part.z_from.max(cut_at).max(hull_nose);
        let to = part.z_to.min(hull_stern);
        let Some(middle) = interior(&shape.sections, from, to) else {
            warn!(
                "разрез: отсек `{}` не влез в обводы (z {from:.1}…{to:.1} м)",
                part.name
            );
            continue;
        };
        let material = paint
            .iter()
            .find(|(kind, _)| *kind == part.kind)
            .map(|(_, handle)| handle.clone())
            .unwrap_or_else(|| bulkhead.clone());

        // Отсек — ряд срезов по 2 м, а не одна коробка: см. [`PIECE_M`].
        let pieces = (((to - from) / PIECE_M).round() as usize).max(1);
        for piece in 0..pieces {
            let a = from + (to - from) * piece as f32 / pieces as f32;
            let b = from + (to - from) * (piece + 1) as f32 / pieces as f32;
            let Some(volume) = interior(&shape.sections, a, b) else {
                continue;
            };
            commands.spawn((
                Name::new(format!("compartment_{}_{piece:02}", part.name)),
                ChildOf(root),
                Mesh3d(cube.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(volume.centre).with_scale(volume.size),
            ));
        }

        // Переборка на носовой границе: без неё отсеки — разноцветные кирпичи
        // в одной трубе, а не отдельные помещения.
        if part.z_from > cut_at + 1e-3 && part.z_from > hull_nose + 1e-3 {
            if let Some(plate) = interior(&shape.sections, part.z_from - 0.25, part.z_from + 0.25) {
                commands.spawn((
                    Name::new(format!("bulkhead_{}", part.name)),
                    ChildOf(root),
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(bulkhead.clone()),
                    Transform::from_translation(Vec3::new(0.0, plate.centre.y, part.z_from))
                        .with_scale(Vec3::new(
                            plate.size.x * 1.06,
                            plate.size.y * 1.02,
                            BULKHEAD_M,
                        )),
                ));
            }
        }

        anchors.push((
            part.name.clone(),
            part.label.clone(),
            Vec3::new(0.0, middle.centre.y, middle.centre.z),
        ));
    }

    // Куда смотреть в разрезе: середина прочного корпуса по длине и по высоте
    // отсеков. Прочный корпус идёт от −32 до 23,1 м, поэтому прицел в начало
    // координат сдвигал бы лодку вполкадра вправо.
    let middle_y = if anchors.is_empty() {
        nearest_ring(&shape.sections.hull, 0.5 * (hull_nose + hull_stern))
            .map_or(0.0, |ring| 0.5 * (ring.bottom() + ring.top()))
    } else {
        anchors.iter().map(|(_, _, anchor)| anchor.y).sum::<f32>() / anchors.len() as f32
    };

    // Подписи — в окно осмотра: главное окно пиксельное (640×360), и текст
    // там или рассыпается, или перекрывает лодку. Без `--inspect` разрез
    // остаётся без подписей: это ограничение названо, а не спрятано.
    let Ok(camera) = inspect_cameras.single() else {
        info!(
            "разрез: скрыто наружного {hidden}, отсеков {} — подписи только с `--inspect`",
            anchors.len()
        );
        return;
    };
    commands.insert_resource(SectionView {
        camera,
        focus: Vec3::new(0.0, middle_y, 0.5 * (hull_nose + hull_stern)),
    });

    // Подписи — только на продольном разрезе. В поперечном отсеки стоят друг
    // за другом вдоль луча зрения, их середины проецируются в одну точку, и
    // подписи наезжают одна на другую: там видно срез и то, что за ним.
    if args.section != Section::Diametral {
        info!(
            "разрез: скрыто наружного {hidden}, отсеков {} — срез по шпангоуту {}, без подписей",
            anchors.len(),
            args.section_z
        );
        return;
    }

    let font: Handle<Font> = assets.fonts.load("fonts/DejaVuSans.ttf");
    for (index, (name, label, anchor)) in anchors.iter().enumerate() {
        let lift = if index % 2 == 0 {
            -LABEL_LIFT
        } else {
            -LABEL_LIFT_ALT
        };
        commands.spawn((
            Name::new(format!("section_label_{name}")),
            Text::new(label.clone()),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(LABEL_SIZE),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.96, 0.93)),
            TextBackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.74)),
            Node {
                position_type: PositionType::Absolute,
                // До первого кадра — за кадром: поза считается по камере, а
                // она выставляется в тот же кадр, что и подпись.
                left: px(-4000.0),
                top: px(-4000.0),
                padding: UiRect::axes(px(5.0), px(1.0)),
                ..default()
            },
            UiTargetCamera(camera),
            CompartmentLabel {
                anchor: *anchor,
                half_width: label_half_width(label),
                lift,
            },
        ));
    }
    info!(
        "разрез: скрыто наружного {hidden}, отсеков {} — подписи в окне осмотра",
        anchors.len()
    );
}

/// Поставить подписи на проекции середин отсеков.
///
/// Подпись — не 3D-объект, а узел интерфейса: он читается в нативном
/// разрешении окна, не мылится сглаживанием и не загораживает корпус при
/// повороте камеры. Если отсек ушёл за спину камеры — подпись скрывается, а не
/// прилипает к краю кадра.
pub fn place_labels(
    view: Option<Res<SectionView>>,
    boats: Query<&GlobalTransform, With<BoatMesh>>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    mut labels: Query<(&CompartmentLabel, &mut Node)>,
) {
    let Some(view) = view else {
        return;
    };
    let Ok(boat) = boats.single() else {
        return;
    };
    let Ok((camera, camera_transform)) = cameras.get(view.camera) else {
        return;
    };
    for (label, mut node) in &mut labels {
        let world = boat.transform_point(label.anchor);
        match camera.world_to_viewport(camera_transform, world) {
            Ok(point) => {
                node.left = px(point.x - label.half_width);
                node.top = px(point.y + label.lift);
                node.display = Display::Flex;
            }
            Err(_) => node.display = Display::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::BoatSpec;
    use game_data::sections::HullShape;

    const VIIB: &str = include_str!("../../../assets/boats/type_viib.ron");
    const SHAPE: &str = include_str!("../../../assets/boats/type_viib_shape.ron");

    fn sections() -> Sections {
        HullShape::from_ron(SHAPE)
            .expect("обводы VIIB должны разбираться")
            .generate()
            .expect("обводы VIIB должны достраиваться")
    }

    fn spec() -> BoatSpec {
        BoatSpec::from_ron(VIIB).expect("данные VIIB должны разбираться")
    }

    /// Отсек в разрезе лежит внутри прочного корпуса, а не «примерно там».
    ///
    /// Проверка простая и жёсткая: полуширина коробки не больше полуширины
    /// обшивки на той же позиции, а верх и низ — внутри контура. Иначе на
    /// разрезе цветной объём торчит наружу, и лодка выглядит распоротой, а не
    /// разрезанной.
    #[test]
    fn every_compartment_sits_inside_the_pressure_hull() {
        let sections = sections();
        let (nose, stern) = sections.hull_span();

        for part in &spec().compartments {
            let from = part.z_from.max(nose);
            let to = part.z_to.min(stern);
            let volume = interior(&sections, from, to)
                .unwrap_or_else(|| panic!("отсек `{}` не влез в обводы", part.name));
            let ring = nearest_ring(&sections.hull, part.centre_z())
                .expect("на позиции отсека есть сечение");

            assert!(
                (volume.centre.z - part.centre_z()).abs() < 1e-3,
                "{}: центр отсека съехал с данных",
                part.name
            );
            assert!(
                0.5 * volume.size.x < ring.half_width(),
                "{}: отсек шире корпуса ({:.2} против {:.2})",
                part.name,
                0.5 * volume.size.x,
                ring.half_width()
            );
            assert!(
                volume.centre.y - 0.5 * volume.size.y > ring.bottom() - 1e-3,
                "{}: отсек ниже днища",
                part.name
            );
            assert!(
                volume.centre.y + 0.5 * volume.size.y < ring.top() + 1e-3,
                "{}: отсек выше палубы",
                part.name
            );
            assert!(
                volume.size.z > 0.0 && volume.size.y > 0.0 && volume.size.x > 0.0,
                "{}: пустой объём",
                part.name
            );
        }
    }

    /// Список отсеков проходит ту же валидацию, что и в приёмке M4.
    #[test]
    fn the_compartments_cover_the_hull() {
        let sections = sections();
        let issues = spec().validate_compartments(sections.hull_span());
        assert!(issues.is_empty(), "отсеки: {issues:?}");
    }

    /// Подписи ставятся на середины отсеков, а не на края: середина — то, что
    /// видно на разрезе и что не задевает переборку.
    #[test]
    fn labels_mark_the_middle_of_each_compartment() {
        let sections = sections();
        for part in &spec().compartments {
            let volume = interior(&sections, part.z_from, part.z_to)
                .unwrap_or_else(|| panic!("отсек `{}` не влез в обводы", part.name));
            assert!((volume.centre.z - part.centre_z()).abs() < 1e-3);
            let width = label_half_width(&part.label);
            assert!(
                (5.0..100.0).contains(&width),
                "{}: подпись шириной {width:.0} px не влезает в отсек",
                part.name
            );
        }
    }

    /// Цвета отсеков различаются: на разрезе назначение читается по цвету, и
    /// два почти одинаковых цвета означали бы, что один из них — ошибка.
    #[test]
    fn every_purpose_has_its_own_colour() {
        let kinds = [
            CompartmentKind::Torpedo,
            CompartmentKind::Battery,
            CompartmentKind::Control,
            CompartmentKind::Living,
            CompartmentKind::Diesel,
            CompartmentKind::Motor,
        ];
        for (index, first) in kinds.iter().enumerate() {
            for second in &kinds[index + 1..] {
                let (a, b) = (
                    kind_color(*first).to_srgba(),
                    kind_color(*second).to_srgba(),
                );
                let distance =
                    (a.red - b.red).abs() + (a.green - b.green).abs() + (a.blue - b.blue).abs();
                assert!(
                    distance > 0.05,
                    "{first:?} и {second:?} почти одного цвета: {distance:.3}"
                );
            }
        }
    }
}
