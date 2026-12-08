//! Окно осмотра обводов: второй экран, куда смотрит своя камера.
//!
//! Зачем отдельное окно, а не ещё один ракурс в главном: главное окно — это
//! 640×360, растянутое целым множителем ради «пиксельной» картинки и чётких
//! приборов. Для приёмки обводов нужен ровно обратный режим — большое
//! сглаженное изображение, которое можно крутить мышью и разглядывать вблизи.
//! Одна камера на оба требования не тянет: включишь сглаживание — разъедется
//! пиксельный стиль, выключишь — на большом экране будут лесенки.
//!
//! Окно необязательное: включается флагом `--inspect`. Без него приложение
//! ведёт себя ровно как раньше — одно окно, один вид.
//!
//! Замысел тот же, что у ракурсов следящей камеры: это инструмент приёмки, а не
//! украшение. Поэтому здесь нет ни свободного полёта, ни WASD: орбита вокруг
//! лодки и четыре фиксированных ракурса — то, что нужно, чтобы сверить силуэт
//! с чертежом, и то, из чего нельзя случайно «улететь».

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::window::WindowRef;

use crate::dev::{Args, InspectView};
use crate::orbit::{self, MAX_PITCH, OrbitInput};
use crate::vessel::Vessel;

/// Ракурс по умолчанию: три четверти с борта — на нём видно и палубу, и скулу.
/// Азимут 0,90 рад — это 52° от кормы: уже не борт (π/2), но ещё и не «с кормы»,
/// поэтому в кадре и ширина палубы, и обводы борта.
pub const DEFAULT_YAW: f32 = 0.90;
/// Возвышение по умолчанию, рад: чуть сверху, чтобы палуба не была линией.
pub const DEFAULT_PITCH: f32 = 0.22;
/// Дистанция по умолчанию в длинах корпуса — как у следящей камеры.
pub const DEFAULT_DISTANCE: f32 = 1.05;

/// Ближе 0,30 длины лодка перестаёт помещаться в кадр целиком.
const MIN_DISTANCE: f32 = 0.30;
/// Дальше трёх длин корпус уже не разглядеть.
const MAX_DISTANCE: f32 = 3.00;
/// Точка взгляда по высоте, в долях длины: середина корпуса по высоте.
const AIM_HEIGHT: f32 = 0.05;

/// Окно осмотра и параметры орбиты вокруг лодки.
#[derive(Resource, Debug)]
pub struct Inspect {
    /// Окно, в которое смотрит камера осмотра.
    pub window: Entity,
    /// Азимут, рад: 0 — с кормы, π/2 — с правого борта, π — с носа.
    pub yaw: f32,
    /// Возвышение, рад: 0 — на уровне воды, положительное — сверху.
    pub pitch: f32,
    /// Дистанция до лодки в длинах корпуса.
    pub distance: f32,
}

/// Отметка камеры осмотра.
///
/// Нужна, чтобы следящая камера из главного окна не перехватывала её: обе
/// камеры — `Camera3d`, и без отметки `follow_boat` двигал бы обе.
#[derive(Component)]
pub struct InspectCamera;

/// Открывать ли второе окно: `--inspect`.
pub fn requested(args: Option<Res<Args>>) -> bool {
    args.is_some_and(|args| args.inspect)
}

/// Ракурс осмотра — пара углов (азимут, возвышение).
///
/// Одна функция на флаг `--inspect-view` и на клавиши `1`–`4`: два списка
/// ракурсов разошлись бы молча, как только один из них поправят.
pub fn preset(view: InspectView) -> (f32, f32) {
    match view {
        InspectView::Default => (DEFAULT_YAW, DEFAULT_PITCH),
        InspectView::Beam => (FRAC_PI_2, DEFAULT_PITCH),
        InspectView::Bow => (PI, DEFAULT_PITCH),
        InspectView::Stern => (0.0, DEFAULT_PITCH),
        InspectView::Top => (DEFAULT_YAW, MAX_PITCH),
    }
}

/// Окно осмотра открыто и его ресурс уже есть.
pub fn ready(inspect: Option<Res<Inspect>>) -> bool {
    inspect.is_some()
}

/// Открыть второе окно и поставить в него камеру.
///
/// Поза камеры здесь не считается: её каждый кадр выставляет [`orbit_inspect`],
/// и второй экземпляр той же математики только разошёлся бы с первым.
pub fn setup_inspect(mut commands: Commands, args: Option<Res<Args>>) {
    let window = commands
        .spawn(Window {
            title: "Under Water — обводы · ЛКМ — вращать · колесо — масштаб · \
                    1 борт · 2 нос · 3 корма · 4 сверху"
                .into(),
            resolution: (1280u32, 720u32).into(),
            resizable: true,
            ..default()
        })
        .id();

    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.38, 0.48, 0.52)),
            ..default()
        },
        // Цель рендера в Bevy 0.20 — отдельный компонент, как у камеры
        // главного окна, которая смотрит в текстуру 640×360.
        RenderTarget::Window(WindowRef::Entity(window)),
        // Главное окно пиксельное, поэтому там MSAA выключено. Здесь задача
        // обратная: 1280×720 без сглаживания — это лес ступенек на скуле.
        Msaa::Sample4,
        AmbientLight {
            color: Color::srgb(0.75, 0.82, 0.9),
            brightness: 900.0,
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0),
        InspectCamera,
    ));

    // Ракурс при открытии: `--inspect-view`, по умолчанию — общий вид.
    // Приближение — `--inspect-zoom`: приёмке разреза нужен кадр, где корпус
    // занимает кадр целиком, а не полосу в середине.
    let (yaw, pitch) = preset(
        args.as_deref()
            .map(|args| args.inspect_view)
            .unwrap_or(InspectView::Default),
    );
    let zoom = args.as_deref().map_or(1.0, |args| args.inspect_zoom);
    commands.insert_resource(Inspect {
        window,
        yaw,
        pitch,
        distance: (DEFAULT_DISTANCE * zoom).clamp(MIN_DISTANCE, MAX_DISTANCE),
    });
}

/// Мышь и клавиши → параметры орбиты → поза камеры осмотра.
pub fn orbit_inspect(
    mut inspect: ResMut<Inspect>,
    vessel: Res<Vessel>,
    section: Option<Res<crate::section::SectionView>>,
    input: OrbitInput,
    windows: Query<&Window>,
    mut cameras: Query<&mut Transform, With<InspectCamera>>,
) {
    let OrbitInput {
        keys,
        buttons,
        motion,
        scroll,
    } = input;
    let length = vessel.boat.params.hull.length().max(1.0);

    // Готовые ракурсы: те же, что у следящей камеры (борт, нос, корма), плюс
    // вид сверху — на нём проверяется палуба в плане. `0` — вернуть исходный.
    for (key, view) in [
        (KeyCode::Digit1, InspectView::Beam),
        (KeyCode::Digit2, InspectView::Bow),
        (KeyCode::Digit3, InspectView::Stern),
        (KeyCode::Digit4, InspectView::Top),
        (KeyCode::Digit0, InspectView::Default),
    ] {
        if keys.just_pressed(key) {
            (inspect.yaw, inspect.pitch) = preset(view);
        }
    }
    // Сброс заодно возвращает дистанцию: `0` — «как было при открытии».
    if keys.just_pressed(KeyCode::Digit0) {
        inspect.distance = DEFAULT_DISTANCE;
    }

    // Мышь слушаем, только когда курсор над окном осмотра: иначе лодка
    // крутилась бы от кликов в главном окне, где мышью никто не целится.
    let hovered = windows
        .get(inspect.window)
        .ok()
        .and_then(Window::cursor_position)
        .is_some();

    if hovered {
        if buttons.pressed(MouseButton::Left) {
            inspect.yaw -= motion.delta.x * orbit::SENSITIVITY;
            inspect.pitch =
                (inspect.pitch - motion.delta.y * orbit::SENSITIVITY).clamp(-MAX_PITCH, MAX_PITCH);
        }
        if scroll.delta.y != 0.0 {
            let scale = (1.0 - scroll.delta.y * orbit::scroll_step(scroll.unit)).clamp(0.5, 2.0);
            inspect.distance = (inspect.distance * scale).clamp(MIN_DISTANCE, MAX_DISTANCE);
        }
    }

    // В разрезе прицел — на середину прочного корпуса: он несимметричен, и
    // прицел в начало координат ставит разрез вполкадра вправо.
    let target = match section.as_deref() {
        Some(section) => vessel.boat.position + vessel.boat.rotation * section.focus,
        None => vessel.boat.position + Vec3::Y * (AIM_HEIGHT * length),
    };
    let offset = orbit::orbit_offset(inspect.yaw, inspect.pitch, inspect.distance, length);
    for mut transform in &mut cameras {
        *transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orbit::orbit_offset;

    const LENGTH: f32 = 66.5;

    #[test]
    fn defaults_fit_the_frame() {
        // Ракурс по умолчанию — три четверти с борта: камера выше воды и
        // сбоку, а не в носу и не в корме.
        let offset = orbit_offset(DEFAULT_YAW, DEFAULT_PITCH, DEFAULT_DISTANCE, LENGTH);
        assert!(offset.y > 0.1 * LENGTH, "камера на воде: {offset:?}");
        assert!(offset.x > 0.5 * LENGTH, "камера не с борта: {offset:?}");
        assert!(offset.z > 0.1 * LENGTH, "камера не за корму: {offset:?}");
        // Дистанция в разумных пределах: лодка влезает целиком.
        assert!((0.9 * LENGTH..1.2 * LENGTH).contains(&offset.length()));
    }

    #[test]
    fn digit_presets_stay_inside_the_limits() {
        // Ракурсы `1`…`4` и `--inspect-view` берут углы из одной функции —
        // проверяем, что ни один не выводит камеру за пределы, которые система
        // потом зажимает.
        let mut top_pitch = f32::MIN;
        for (view, name) in [
            (InspectView::Beam, "борт"),
            (InspectView::Bow, "нос"),
            (InspectView::Stern, "корма"),
            (InspectView::Top, "сверху"),
            (InspectView::Default, "по умолчанию"),
        ] {
            let (yaw, pitch) = preset(view);
            assert!(
                pitch.abs() <= MAX_PITCH,
                "{name}: возвышение вне предела {pitch}"
            );
            let offset = orbit_offset(yaw, pitch, DEFAULT_DISTANCE, LENGTH);
            assert!(
                offset.length() > MIN_DISTANCE * LENGTH,
                "{name}: {offset:?}"
            );
            assert!(
                offset.length() < MAX_DISTANCE * LENGTH,
                "{name}: {offset:?}"
            );
            if view == InspectView::Top {
                top_pitch = pitch;
            }
        }
        // «Сверху» — это сверху: палуба в плане, а не пологий ракурс.
        assert!(
            top_pitch > 1.0,
            "вид сверху смотрит с высоты {top_pitch} рад"
        );
    }
}
