//! Флаги запуска: разбираем руками, зависимость на `clap` ради трёх флагов
//! не нужна.
//!
//! Флаги нужны для объективной проверки сборки: снимок кадра и печать сведений
//! о GPU должны работать без человека и без GUI-манипуляций.

use std::path::PathBuf;

use bevy::prelude::*;

/// Разобранные аргументы командной строки.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// `--shot=<путь>`: сохранить кадр окна в PNG и выйти.
    pub shot: Option<PathBuf>,
    /// `--shot-frame=<N>`: на каком кадре делать снимок.
    pub shot_frame: u32,
    /// `--probe=<что>`: разовая проверка (`gpu`) с выходом.
    pub probe: Option<String>,
    /// `--help`: напечатать справку и выйти.
    pub help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            shot: None,
            shot_frame: 30,
            probe: None,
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
    fn broken_frame_falls_back_to_default() {
        let args = parse(&["--shot-frame=много"]);
        assert_eq!(args.shot_frame, 30);
    }
}
