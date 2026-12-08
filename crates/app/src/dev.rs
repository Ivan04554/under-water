//! Флаги запуска: разбираем руками, зависимость на `clap` ради трёх флагов
//! не нужна.
//!
//! Флаги нужны для объективной проверки сборки: снимок кадра и печать сведений
//! о GPU должны работать без человека и без GUI-манипуляций.

use std::path::PathBuf;

use bevy::prelude::*;

/// Разобранные аргументы командной строки.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct Args {
    /// `--shot=<путь>`: сохранить кадр окна в PNG и выйти.
    pub shot: Option<PathBuf>,
    /// `--shot-frame=<N>`: на каком кадре делать снимок.
    pub shot_frame: u32,
    /// `--probe=<что>`: разовая проверка (`gpu`) с выходом.
    pub probe: Option<String>,
    /// `--depth=<м>`: с какой глубины начинать (для снимков и проверок).
    pub depth: f32,
    /// `--view=<ракурс>`: откуда смотрит камера (для снимков прототипа).
    pub view: View,
    /// `--inspect`: открыть второе окно с чистой 3D-картинкой и орбитой мышью.
    pub inspect: bool,
    /// `--shot-window=<primary|inspect>`: какое окно снимать по `--shot`.
    pub shot_window: ShotWindow,
    /// `--inspect-view=<ракурс>`: откуда смотрит окно осмотра при открытии.
    pub inspect_view: InspectView,
    /// `--inspect-zoom=<множитель>`: дистанция окна осмотра в долях обычной.
    pub inspect_zoom: f32,
    /// `--section=<разрез>`: снять наружную обшивку, показать отсеки.
    pub section: Section,
    /// `--section-z=<м>`: где режет шпангоут (`--section=frame`), по умолчанию мидель.
    pub section_z: f32,
    /// `--help`: напечатать справку и выйти.
    pub help: bool,
}

/// Ракурс следящей камеры.
///
/// Нужен не «для красоты»: обводы проверяются с нескольких сторон, и снимок
/// с кормы не покажет ни скулу, ни седловатость палубы. Ракурс — часть
/// инструмента приёмки, как и метрики силуэта.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// С кормы и сверху: видно дифферент, глубину и кильватерный след.
    #[default]
    Stern,
    /// С борта: силуэт целиком, как на чертеже.
    Beam,
    /// С носа и сверху: обводы форштевня и палуба в плане.
    Bow,
}

impl View {
    /// Смещение камеры от лодки в долях её длины.
    ///
    /// Ракурс живёт здесь, а не в системе камеры, потому что это же число —
    /// точка отсчёта для мыши: орбита в главном окне поворачивает именно
    /// этот вектор, поэтому `--view` остаётся «как настроено», а мышь —
    /// отклонение от него.
    ///
    /// Дистанция подобрана по кадру 640×360 (поле зрения 45° по вертикали,
    /// 16:9 по горизонтали): на 0,8 длины нос и корма уже срезаются, поэтому
    /// «три четверти» отодвинуты до ~1,04 длины.
    pub fn offset(self) -> Vec3 {
        match self {
            View::Stern => Vec3::new(0.50, 0.32, 0.85),
            View::Beam => Vec3::new(0.95, 0.16, 0.0),
            View::Bow => Vec3::new(0.50, 0.32, -0.85),
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "stern" => Some(Self::Stern),
            "beam" => Some(Self::Beam),
            "bow" => Some(Self::Bow),
            _ => None,
        }
    }
}

/// Ракурс окна осмотра при открытии: `--inspect-view=`.
///
/// Ракурсы те же, что на клавишах `1`–`4`, но флаг нужен для приёмки: рисунок
/// настила, люки и леера видны только сверху, а снимок, который нельзя
/// повторить командой, — не приёмка, а картинка. Умолчание — три четверти с
/// борта, как и было до появления флага.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectView {
    /// Три четверти с борта — общий вид по умолчанию.
    #[default]
    Default,
    /// С борта: силуэт целиком.
    Beam,
    /// С носа.
    Bow,
    /// С кормы.
    Stern,
    /// Сверху: палуба в плане — настил, люки, орудие.
    Top,
}

impl InspectView {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Default),
            "beam" => Some(Self::Beam),
            "bow" => Some(Self::Bow),
            "stern" => Some(Self::Stern),
            "top" => Some(Self::Top),
            _ => None,
        }
    }
}

/// Разрез лодки: `--section=`.
///
/// Вид «в разрезе» — не украшение, а проверка: отсеки, их границы и объёмы
/// строятся из тех же данных, что читает физика (обводы прочного корпуса и
/// список отсеков). Поэтому разрез ловится объективно: если отсек не покрывает
/// корпус или налезает на соседний, это видно и в тесте, и в кадре.
///
/// Секущая плоскость — не «спрятать половину меша на глаз»: половинка обшивки
/// строится заново по тем же сечениям (`vessel::half_shell`), поэтому кромка
/// разреза идёт точно по диаметрали, а не по пикселям экрана.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Section {
    /// Снаружи: лодка как есть, разрез выключен.
    #[default]
    Off,
    /// По диаметральной плоскости: снят правый борт, виден левый изнутри.
    Diametral,
    /// По шпангоуту: снята носовая часть до `--section-z`, виден срез.
    Frame,
}

impl Section {
    /// Разрез включён (любой, кроме `Off`).
    pub fn on(self) -> bool {
        self != Section::Off
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            // «dp» — по диаметральной плоскости (в плане — ДП), как в чертежах.
            "dp" | "diametral" => Some(Self::Diametral),
            "frame" => Some(Self::Frame),
            _ => None,
        }
    }
}

/// Какое окно снимать по `--shot`.
///
/// Окон теперь два, и они показывают разное: главное — пиксельную картинку с
/// приборами, окно осмотра — чистые 3D в нативном разрешении. Для README нужны
/// и те, и другие, поэтому выбор окна — флаг, а не догадка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShotWindow {
    /// Главное окно: 640×360, растянутое целым множителем, с приборами.
    #[default]
    Primary,
    /// Окно осмотра: 3D без пиксельного апскейла (`--inspect`).
    Inspect,
}

impl ShotWindow {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "primary" => Some(Self::Primary),
            "inspect" => Some(Self::Inspect),
            _ => None,
        }
    }
}

impl Default for Args {
    fn default() -> Self {
        Self {
            shot: None,
            shot_frame: 30,
            probe: None,
            depth: 0.0,
            view: View::default(),
            inspect: false,
            shot_window: ShotWindow::default(),
            inspect_view: InspectView::default(),
            inspect_zoom: 1.0,
            section: Section::default(),
            section_z: 0.0,
            help: false,
        }
    }
}

/// Каталог ассетов: первый существующий из кандидатов.
///
/// `cargo run -p app` запускает бинарь с CWD = корень workspace, а Bevy по
/// умолчанию ищет `assets` рядом с манифестом крейта, то есть в
/// `crates/app/assets`. Поэтому путь ищем сами: корень проекта, `crates/app`,
/// каталог исполняемого файла (для собранной игры).
pub fn assets_dir() -> String {
    let mut candidates = vec![PathBuf::from("assets"), PathBuf::from("../../assets")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets"));
        }
    }
    candidates
        .into_iter()
        .find(|path| path.is_dir())
        .and_then(|path| std::fs::canonicalize(path).ok())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| "assets".to_owned())
}

impl Args {
    pub const USAGE: &'static str = "\
Under Water

  --shot=<путь>     сохранить кадр окна в PNG и выйти
  --shot-frame=<N>  номер кадра для снимка (по умолчанию 30)
  --depth=<м>       начать с этой глубины (лодка сразу на ней)
  --view=<ракурс>   stern (по умолчанию) | beam | bow — откуда смотрит камера
  --inspect         второе окно: чистое 3D лодки, орбита мышью, ракурсы 1–4
  --inspect-view=V  окно осмотра: default | beam | bow | stern | top
  --inspect-zoom=Z  окно осмотра: дистанция в долях обычной (0,70 — крупнее)
  --shot-window=W   primary (по умолчанию) | inspect — какое окно снимать
  --section=S       разрез: off (по умолчанию) | dp — по диаметрали | frame — по шпангоуту
  --section-z=<м>   где режет шпангоут (по умолчанию 0 — мидель)
  --probe=gpu       напечатать сведения о GPU и выйти
  --help            эта справка";

    /// Разобрать аргументы процесса.
    pub fn parse() -> Self {
        Self::parse_from(std::env::args().skip(1))
    }

    /// Разобрать произвольный набор аргументов (так это тестируется).
    pub fn parse_from<I>(arguments: I) -> Self
    where
        I: IntoIterator<Item = String>,
    {
        let mut args = Self::default();
        for arg in arguments {
            if let Some(value) = arg.strip_prefix("--shot=") {
                args.shot = Some(PathBuf::from(value));
            } else if let Some(value) = arg.strip_prefix("--shot-frame=") {
                args.shot_frame = value.parse().unwrap_or(args.shot_frame);
            } else if let Some(value) = arg.strip_prefix("--probe=") {
                args.probe = Some(value.to_owned());
            } else if let Some(value) = arg.strip_prefix("--depth=") {
                args.depth = value.parse().unwrap_or(args.depth);
            } else if let Some(value) = arg.strip_prefix("--view=") {
                match View::parse(value) {
                    Some(view) => args.view = view,
                    None => warn!("Неизвестный ракурс: {value} (stern | beam | bow)"),
                }
            } else if let Some(value) = arg.strip_prefix("--shot-window=") {
                match ShotWindow::parse(value) {
                    Some(window) => args.shot_window = window,
                    None => warn!("Неизвестное окно: {value} (primary | inspect)"),
                }
            } else if let Some(value) = arg.strip_prefix("--inspect-view=") {
                match InspectView::parse(value) {
                    Some(view) => args.inspect_view = view,
                    None => warn!(
                        "Неизвестный ракурс осмотра: {value} (default | beam | bow | stern | top)"
                    ),
                }
            } else if let Some(value) = arg.strip_prefix("--inspect-zoom=") {
                // Ноль и отрицательное значение — не «крупнее», а камера
                // внутри корпуса; такое число отбрасываем.
                match value.parse::<f32>() {
                    Ok(zoom) if zoom.is_finite() && zoom > 0.0 => args.inspect_zoom = zoom,
                    _ => warn!("Неверное приближение осмотра: {value}"),
                }
            } else if let Some(value) = arg.strip_prefix("--section-z=") {
                args.section_z = value.parse().unwrap_or(args.section_z);
            } else if let Some(value) = arg.strip_prefix("--section=") {
                match Section::parse(value) {
                    Some(section) => args.section = section,
                    None => warn!("Неизвестный разрез: {value} (off | dp | frame)"),
                }
            } else if arg == "--inspect" {
                args.inspect = true;
            } else if arg == "--help" || arg == "-h" {
                args.help = true;
            } else {
                warn!("Неизвестный аргумент: {arg}");
            }
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(list: &[&str]) -> Args {
        Args::parse_from(list.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn defaults_are_sane() {
        let args = parse(&[]);
        assert_eq!(args, Args::default());
        assert_eq!(args.shot_frame, 30);
        assert!(args.shot.is_none());
    }

    #[test]
    fn shot_and_frame_are_parsed() {
        let args = parse(&["--shot=shots/m0.png", "--shot-frame=7"]);
        assert_eq!(args.shot, Some(PathBuf::from("shots/m0.png")));
        assert_eq!(args.shot_frame, 7);
        assert!(args.shot.is_some());
    }

    #[test]
    fn probe_and_help_are_parsed() {
        let args = parse(&["--probe=gpu", "--help"]);
        assert_eq!(args.probe.as_deref(), Some("gpu"));
        assert!(args.help);
    }

    #[test]
    fn depth_is_parsed() {
        let args = parse(&["--depth=40"]);
        assert!((args.depth - 40.0).abs() < 1e-6);
        let broken = parse(&["--depth=глубоко"]);
        assert_eq!(broken.depth, 0.0);
    }

    #[test]
    fn view_is_parsed() {
        assert_eq!(parse(&[]).view, View::Stern);
        assert_eq!(parse(&["--view=beam"]).view, View::Beam);
        assert_eq!(parse(&["--view=bow"]).view, View::Bow);
        // Опечатка не должна молча превращать кадр в «с кормы».
        let broken = parse(&["--view=сверху"]);
        assert_eq!(broken.view, View::Stern);
        assert_eq!(broken, Args::default());
    }

    #[test]
    fn broken_frame_falls_back_to_default() {
        let args = parse(&["--shot-frame=много"]);
        assert_eq!(args.shot_frame, 30);
    }

    #[test]
    fn inspect_is_opt_in() {
        // Второе окно не должно появляться само: снимки `--shot` снимаются с
        // главного окна, а лишняя 3D-камера тянет ещё один проход рендера.
        assert!(!parse(&[]).inspect);
        assert!(parse(&["--inspect"]).inspect);
        assert!(parse(&["--inspect", "--depth=25"]).inspect);
    }

    #[test]
    fn shot_window_is_parsed() {
        assert_eq!(parse(&[]).shot_window, ShotWindow::Primary);
        assert_eq!(
            parse(&["--shot-window=inspect"]).shot_window,
            ShotWindow::Inspect
        );
        assert_eq!(
            parse(&["--shot-window=primary"]).shot_window,
            ShotWindow::Primary
        );
        // Опечатка не должна молча менять окно снимка.
        let broken = parse(&["--shot-window=оба"]);
        assert_eq!(broken.shot_window, ShotWindow::Primary);
        assert_eq!(broken, Args::default());
    }

    #[test]
    fn inspect_zoom_is_parsed_and_rejected_when_meaningless() {
        // Умолчание — кадр как раньше: снимки окна осмотра не должны съезжать
        // от появления флага.
        assert_eq!(parse(&[]).inspect_zoom, 1.0);
        assert!((parse(&["--inspect-zoom=0.78"]).inspect_zoom - 0.78).abs() < 1e-6);
        // Ноль, минус и мусор — не «приближение», а камера внутри лодки.
        for bad in ["0", "-0.5", "ближе", "inf"] {
            let args = parse(&[&format!("--inspect-zoom={bad}")]);
            assert_eq!(args.inspect_zoom, 1.0, "{bad}");
            assert_eq!(args, Args::default(), "{bad}");
        }
    }

    #[test]
    fn section_is_parsed() {
        // По умолчанию лодка снаружи: разрез — это отдельный режим, и он не
        // должен включаться от появления флага в разборе аргументов.
        assert_eq!(parse(&[]).section, Section::Off);
        assert!(!parse(&[]).section.on());

        assert_eq!(parse(&["--section=dp"]).section, Section::Diametral);
        assert_eq!(
            parse(&["--section=diametral"]).section,
            Section::Diametral,
            "полное имя — это тот же разрез по диаметрали"
        );
        assert_eq!(parse(&["--section=frame"]).section, Section::Frame);
        assert_eq!(parse(&["--section=off"]).section, Section::Off);
        assert!(parse(&["--section=frame"]).section.on());

        // Опечатка не должна молча резать лодку.
        let broken = parse(&["--section=пополам"]);
        assert_eq!(broken.section, Section::Off);
        assert_eq!(broken, Args::default());

        // Шпангоут по умолчанию — мидель, и `--section-z` его двигает.
        assert_eq!(parse(&[]).section_z, 0.0);
        assert!((parse(&["--section-z=8.5"]).section_z - 8.5).abs() < 1e-6);
        assert_eq!(parse(&["--section-z=середина"]).section_z, 0.0);
    }

    #[test]
    fn inspect_view_is_parsed() {
        // Умолчание — тот же общий вид, что был до флага: иначе снимки
        // окна осмотра сдвинулись бы от одного появления аргумента.
        assert_eq!(parse(&[]).inspect_view, InspectView::Default);
        for (name, view) in [
            ("beam", InspectView::Beam),
            ("bow", InspectView::Bow),
            ("stern", InspectView::Stern),
            ("top", InspectView::Top),
        ] {
            assert_eq!(
                parse(&[&format!("--inspect-view={name}")]).inspect_view,
                view
            );
        }
        // Опечатка не должна молча оставлять ракурс по умолчанию.
        let broken = parse(&["--inspect-view=сверху"]);
        assert_eq!(broken.inspect_view, InspectView::Default);
        assert_eq!(broken, Args::default());
    }
}
