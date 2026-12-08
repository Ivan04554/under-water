//! Under Water — точка входа.
//!
//! M0 — каркас сборки: окно 1280×720, 3D-картинка рисуется в текстуру 640×360
//! и растягивается в окно целым множителем с `nearest`, интерфейс — в нативном
//! разрешении окна. Так игра получает «низкополигональную» картинку 90-х и
//! чёткие приборы, не расплачиваясь за это пиксельными шрифтами.
//!
//! Флаги запуска см. в `dev::Args::USAGE`.

mod detail;
mod dev;
mod inspect;
mod orbit;
mod section;
mod vessel;

use bevy::camera::RenderTarget;
use bevy::image::ImageSampler;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::view::screenshot::{Capturing, Screenshot, save_to_disk};
use bevy::window::PrimaryWindow;

use dev::Args;
use inspect::{orbit_inspect, setup_inspect};
use vessel::{CameraOrbit, Hud, drive_vessel, follow_boat, orbit_chase, setup_vessel, update_hud};

/// Внутреннее разрешение 3D-картинки.
pub const INTERNAL_WIDTH: u32 = 640;
pub const INTERNAL_HEIGHT: u32 = 360;

/// Уровень моря, м. Совпадает с `sim::water::Water::flat().mean_level`.
pub const SEA_LEVEL: f32 = 0.0;

/// Спрайт, который показывает отрендеренную 3D-картинку в окне.
#[derive(Component)]
struct SceneView;

/// Плоскость моря.
///
/// Метка нужна разрезу: вода полупрозрачная и накрывает всё, что ниже
/// ватерлинии, — а отсеки почти целиком ниже неё. В виде «внутри лодки» воду
/// прячут, иначе вместо разреза в кадре плавают мутные ящики.
#[derive(Component)]
pub struct SeaSurface;

/// Мерная рейка 10 м по воде — проверка масштаба «на глаз» в главном окне.
///
/// В разрезе она оказывается между камерой и лодкой и читается столбом посреди
/// корпуса, поэтому там её тоже прячут.
#[derive(Component)]
pub struct ScaleRod;

/// Следящая камера главного окна.
///
/// Метка нужна потому, что камер в приложении две: эта и камера окна осмотра
/// (`inspect::InspectCamera`). Без неё `follow_boat` перетаскивал бы и чужую.
#[derive(Component)]
pub struct ChaseCamera;

fn main() {
    let args = Args::parse();
    if args.help {
        println!("{}", Args::USAGE);
        return;
    }

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Under Water".into(),
                        resolution: (1280u32, 720u32).into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: dev::assets_dir(),
                    ..default()
                }),
        )
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(args)
        .init_resource::<CameraOrbit>()
        .add_systems(Startup, (sanity_check, setup, setup_vessel))
        .add_systems(
            Startup,
            setup_inspect.after(setup_vessel).run_if(inspect::requested),
        )
        .add_systems(
            Startup,
            (
                section::hide_scene,
                section::setup_section
                    .after(setup_vessel)
                    .after(setup_inspect),
            )
                .chain()
                .after(setup)
                .run_if(section::requested),
        )
        .add_systems(
            Update,
            (
                report_gpu,
                fit_integer_scale,
                orbit_chase,
                drive_vessel,
                follow_boat,
                update_hud,
                capture_frame,
                exit_after_probe,
            )
                .chain(),
        )
        .add_systems(Update, orbit_inspect.run_if(inspect::ready))
        .add_systems(Update, section::place_labels)
        .run();
}

/// `--probe=gpu`: дать кадру отрисоваться, напечатать сведения и выйти.
fn exit_after_probe(args: Res<Args>, mut frame: Local<u32>, mut exit: MessageWriter<AppExit>) {
    let Some(probe) = args.probe.as_deref() else {
        return;
    };
    *frame += 1;
    if *frame > 3 {
        match probe {
            "gpu" => info!("probe gpu: готово, выходим"),
            other => warn!("probe '{other}': неизвестная проба, выходим"),
        }
        exit.write(AppExit::Success);
    }
}

/// Проверка на старте: данные лодки разбираются, физика считает.
///
/// Это не «украшение»: если `sim` и `data` перестанут стыковаться с игрой,
/// ошибка вылезет сразу в логе, а не через неделю в геймплее.
fn sanity_check() {
    const HOLLAND: &str = include_str!("../../../assets/boats/holland_vi.ron");
    match game_data::BoatSpec::from_ron(HOLLAND) {
        Ok(spec) => info!(
            "Данные: {} ({}, {}) — замечаний: {}",
            spec.id,
            spec.name_ru,
            spec.laid_down,
            spec.validate().len()
        ),
        Err(error) => error!("Данные лодки не разбираются: {error}"),
    }

    let hull = sim::hull::Hull::box_hull(67.1, 6.2, 4.0, 32);
    let water = sim::water::Water::flat();
    let submerged = hull.submerged(&water, Vec3::new(0.0, -1.0, 0.0), Quat::IDENTITY, 0.0);
    info!(
        "Эталон 67,1×6,2×4,0 м на глубине 1 м: объём {:.1} м³, сила Архимеда {:.0} кН",
        submerged.volume_m3,
        submerged.force_n / 1000.0
    );
}

fn setup(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // --- Что рисует 3D-камера: текстура 640×360 с nearest-фильтром ---
    let mut image = Image::new_target_texture(
        INTERNAL_WIDTH,
        INTERNAL_HEIGHT,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    );
    image.sampler = ImageSampler::nearest();
    let scene_target = images.add(image);

    // --- Море. Пока плоскость: настоящая вода появится в M4 вместе с шейдером.
    // Нарисовано с обеих сторон: из-под воды поверхность должна быть видна,
    // иначе лодка «висит в пустоте». Полупрозрачность нужна не «для красоты»:
    // при непрозрачной воде снаружи видно только надводный борт, и лодка
    // читается плоской доской (так и было до M2.1).
    // Тени море не бросает: плоскость 4×4 км над лодкой иначе кладёт под водой
    // сплошную тень, и корпус на глубине превращается в чёрный силуэт.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(4000.0, 4000.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.07, 0.14, 0.18, 0.72),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.55,
            cull_mode: None,
            ..default()
        })),
        Transform::from_xyz(0.0, SEA_LEVEL, 0.0),
        NotShadowCaster,
        SeaSurface,
    ));

    // --- Лодку спавнит `vessel::setup_vessel`: корпус из тех же сечений,
    // по которым считается плавучесть. Здесь остаётся только масштаб сцены.
    // Мерная рейка 10 м по воде: проверка масштаба «на глаз».
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(10.0, 0.08, 0.3))),
        MeshMaterial3d(materials.add(Color::srgb(0.85, 0.8, 0.55))),
        Transform::from_xyz(18.0, SEA_LEVEL + 0.05, 0.0),
        ScaleRod,
    ));

    // --- Свет ---
    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::ZYX, 0.0, 0.7, -0.9)),
    ));

    // --- Камера, которая рисует сцену в текстуру ---
    commands.spawn((
        Camera3d::default(),
        // Пиксельная картинка: MSAA размывает края внутри 640×360, а потом
        // nearest-апскейл растягивает эту размытость в крупные пятна.
        Msaa::Off,
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.38, 0.48, 0.52)),
            ..default()
        },
        AmbientLight {
            color: Color::srgb(0.75, 0.82, 0.9),
            brightness: 900.0,
            ..default()
        },
        RenderTarget::Image(scene_target.clone().into()),
        Transform::from_xyz(52.0, 17.0, 44.0).looking_at(Vec3::new(0.0, 0.0, 0.0), Vec3::Y),
        ChaseCamera,
    ));

    // --- Камера окна: показывает текстуру и владеет интерфейсом ---
    commands.spawn((
        Camera2d,
        IsDefaultUiCamera,
        Camera {
            order: 1,
            ..default()
        },
    ));
    commands.spawn((
        Sprite::from_image(scene_target),
        Transform::from_scale(Vec3::splat(2.0)),
        SceneView,
    ));

    // --- Интерфейс в нативном разрешении: кириллица через DejaVu Sans ---
    // Текст заполняет `vessel::update_hud` каждый кадр.
    let font: Handle<Font> = asset_server.load("fonts/DejaVuSans.ttf");
    commands.spawn((
        Text::new("UNDER WATER"),
        TextFont {
            font: font.into(),
            font_size: FontSize::Px(20.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(18),
            left: px(22),
            ..default()
        },
        Hud,
    ));
}

/// Печатает, на каком GPU мы на самом деле работаем (Vulkan ли это).
fn report_gpu(info: Option<Res<RenderAdapterInfo>>, mut reported: Local<bool>) {
    if *reported {
        return;
    }
    *reported = true;
    match info {
        Some(info) => info!(
            "GPU: {} ({:?}, {:?}), драйвер {}",
            info.name, info.backend, info.device_type, info.driver
        ),
        None => warn!("GPU: сведения об адаптере недоступны"),
    }
}

/// Целочисленное растяжение: 640×360 → 1280×720 (×2), 1920×1080 (×3).
///
/// Считается по главному окну: с `--inspect` окон два, и `single()` на всех
/// окнах сразу уже не годится.
fn fit_integer_scale(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut views: Query<&mut Transform, With<SceneView>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let scale = (window.width() / INTERNAL_WIDTH as f32)
        .min(window.height() / INTERNAL_HEIGHT as f32)
        .floor()
        .max(1.0);
    for mut transform in &mut views {
        if transform.scale != Vec3::splat(scale) {
            transform.scale = Vec3::splat(scale);
        }
    }
}

/// `--shot=`: снять кадр окна и выйти. Без этого флага ничего не делает.
fn capture_frame(
    mut commands: Commands,
    args: Res<Args>,
    inspect: Option<Res<inspect::Inspect>>,
    capturing: Query<(), With<Capturing>>,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = args.shot.clone() else {
        return;
    };
    *frame += 1;

    if *frame == args.shot_frame {
        let shot = match (args.shot_window, inspect.as_deref()) {
            (dev::ShotWindow::Inspect, Some(inspect)) => Screenshot::window(inspect.window),
            (dev::ShotWindow::Inspect, None) => {
                warn!("--shot-window=inspect без --inspect: снимаем главное окно");
                Screenshot::primary_window()
            }
            (dev::ShotWindow::Primary, _) => Screenshot::primary_window(),
        };
        commands.spawn(shot).observe(save_to_disk(path));
    }

    // Даём кадру отрисоваться и файлу записаться, но не висим вечно.
    let settled = *frame > args.shot_frame + 8 && capturing.is_empty();
    if settled || *frame > args.shot_frame + 180 {
        info!("снимок: готово, выходим");
        exit.write(AppExit::Success);
    }
}
