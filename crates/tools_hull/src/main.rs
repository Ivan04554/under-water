//! `tools_hull` — инструменты пайплайна, которые не нужны игре в рантайме.
//!
//! В M0 здесь есть только `check` (проверка данных лодки) и объявленные
//! команды `sections` и `silhouette`. Они появятся в M2 вместе с первым
//! корпусом из Blender; сейчас важно, что интерфейс командной строки есть и
//! `cargo run -p tools_hull -- check ...` работает.

use std::process::ExitCode;

use game_data::BoatSpec;

mod hull_cmd;
mod silhouette;

const USAGE: &str = "\
tools_hull — инструменты пайплайна Under Water

  check <лодка.ron>                  проверить данные лодки
  sections <обводы.ron> [таблица.ron]
                                     построить сечения, показать объём
  silhouette <обводы.ron> <вид.svg> [--save-etalon <эталон.ron>] [--compare <эталон.ron>]
                                     силуэт сбоку и сверху; --compare — IoU и RMS
                                     кромок против эталона, приёмка M3
  compartments <лодка.ron> <обводы.ron>
                                     отсеки: границы, покрытие корпуса, стыки — приёмка M4
  help                               эта справка";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("help") | Some("--help") | Some("-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("check") => match args.get(1) {
            Some(path) => check(path),
            None => {
                eprintln!("check: нужен путь к RON-файлу лодки");
                ExitCode::FAILURE
            }
        },
        Some("sections") => match args.get(1) {
            Some(path) => hull_cmd::sections(path, args.get(2).map(String::as_str)),
            None => {
                eprintln!("sections: нужен путь к RON-файлу обводов");
                ExitCode::FAILURE
            }
        },
        Some("silhouette") => match (args.get(1), args.get(2)) {
            (Some(shape), Some(out)) => hull_cmd::silhouette(shape, out, &args[3..]),
            _ => {
                eprintln!("silhouette: нужны путь к обводам и путь к SVG");
                ExitCode::FAILURE
            }
        },
        Some("compartments") => match (args.get(1), args.get(2)) {
            (Some(boat), Some(shape)) => hull_cmd::compartments(boat, shape),
            _ => {
                eprintln!("compartments: нужны путь к лодке и путь к обводам");
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("Неизвестная команда: {other}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

/// Прочитать RON-описание лодки и проверить его на физическую честность.
fn check(path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("check: не читается {path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let spec = match BoatSpec::from_ron(&text) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("check: {path} не разбирается:\n{error}");
            return ExitCode::FAILURE;
        }
    };

    let issues = spec.validate();
    println!(
        "{} ({}, {}): {} замечаний",
        spec.id,
        spec.name_ru,
        spec.laid_down,
        issues.len()
    );
    for issue in &issues {
        println!("  {issue}");
    }

    if issues.iter().any(|issue| issue.starts_with("ошибка")) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
