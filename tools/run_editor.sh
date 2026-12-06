#!/usr/bin/env bash
# Редактор лодок из любого каталога: скрипт сам находит project.godot рядом с собой.
#
#   tools/run_editor.sh
#   tools/run_editor.sh -- --boat=ss_kraken_2.json --cutaway
#   tools/run_editor.sh -- --screenshot=/tmp/e.png --shot-frame=40 --yaw=-38
#
# Всё остальное (лодка, разрез, слои, отсеки) переключается уже в окне.
set -euo pipefail

project="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [ ! -f "$project/project.godot" ]; then
	echo "Не найден project.godot в $project" >&2
	exit 1
fi

exec godot --path "$project" res://src/editor/boat_editor.tscn "$@"
