//! Under Water — точка входа.
//!
//! M0 — каркас сборки: окно 1280×720, 3D-картинка рисуется в текстуру 640×360
//! и растягивается в окно целым множителем с `nearest`, интерфейс — в нативном
//! разрешении окна. Так игра получает «низкополигональную» картинку 90-х и
//! чёткие приборы, не расплачиваясь за это пиксельными шрифтами.
//!
//! Флаги запуска см. в `dev::Args::USAGE`.

mod dev;

use bevy::camera::RenderTarget;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::view::screenshot::{Capturing, Screenshot, save_to_disk};

use dev::Args;

/// Внутреннее разрешение 3D-картинки.
pub const INTERNAL_WIDTH: u32 = 640;
pub const INTERNAL_HEIGHT: u32 = 360;

/// Уровень моря, м. Совпадает с `sim::water::Water::flat().mean_level`.
pub const SEA_LEVEL: f32 = 0.0;

/// Спрайт, который показывает отрендеренную 3D-картинку в окне.
#[derive(Component)]
struct SceneView;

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
        .add_systems(Startup, (sanity_check, setup))
        .add_systems(
            Update,
            (
                report_gpu,
                fit_integer_scale,
                capture_frame,
                exit_after_probe,
            ),
        )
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

    // --- Море. Пока плоскость: настоящая вода появится в M4 вместе с шейдером ---
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(4000.0, 4000.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.07, 0.14, 0.18),
            perceptual_roughness: 0.55,
            ..default()
        })),
        Transform::from_xyz(0.0, SEA_LEVEL, 0.0),
    ));

    // --- Лодка-эталон: Type VIIB, 67,1 × 6,2 м по корпусу ---
    // Это не модель, это линейка: по ней видно масштаб сцены, пока в M2
    // не появится настоящий корпус из Blender.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(6.2, 4.0, 67.1))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.19, 0.2),
            perceptual_roughness: 0.4,
            metallic: 0.2,
            ..default()
        })),
        Transform::from_xyz(0.0, SEA_LEVEL - 1.0, 0.0),
    ));

    // --- Человек 1,8 м на палубе: проверка масштаба «на глаз» ---
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.6, 1.8, 0.3))),
        MeshMaterial3d(materials.add(Color::srgb(0.75, 0.65, 0.5))),
        Transform::from_xyz(0.0, SEA_LEVEL + 1.9, 0.0),
    ));

    // --- Мерная рейка 10 м по воде: ещё одна проверка масштаба ---
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(10.0, 0.08, 0.3))),
        MeshMaterial3d(materials.add(Color::srgb(0.85, 0.8, 0.55))),
        Transform::from_xyz(18.0, SEA_LEVEL + 0.05, 0.0),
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
    let font: Handle<Font> = asset_server.load("fonts/DejaVuSans.ttf");
    commands.spawn((
        Text::new(
            "UNDER WATER · M0\n\
             3D: 640×360 → окно, целый множитель, nearest\n\
             Интерфейс: нативное разрешение окна\n\
             Кириллица: подводная лодка · дифферент · крен · руль глубины\n\
             Эталон: Type VIIB, 67,1 × 6,2 м; человек 1,8 м; рейка 10 м",
        ),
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
fn fit_integer_scale(windows: Query<&Window>, mut views: Query<&mut Transform, With<SceneView>>) {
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
    capturing: Query<(), With<Capturing>>,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = args.shot.clone() else {
        return;
    };
    *frame += 1;

    if *frame == args.shot_frame {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }

    // Даём кадру отрисоваться и файлу записаться, но не висим вечно.
    let settled = *frame > args.shot_frame + 8 && capturing.is_empty();
    if settled || *frame > args.shot_frame + 180 {
        info!("снимок: готово, выходим");
        exit.write(AppExit::Success);
    }
}
