extends SceneTree
## Дымовой тест редактора лодок: окно не нужно, но дёргаем ровно те же методы,
## что и кнопки в окне — «корпус/разрез», слои, отсеки, сохранение JSON.
##
## Запуск: godot --headless --path . --script res://tools/editor_smoke.gd

var _fails := 0


func _initialize() -> void:
	await _run()
	print("РЕЗУЛЬТАТ: %s" % ("PASS" if _fails == 0 else "FAIL (%d)" % _fails))
	quit(1 if _fails > 0 else 0)


func _check(condition: bool, what: String) -> void:
	print(("  OK   " if condition else "  ФЕЙЛ ") + what)
	if not condition:
		_fails += 1


func _run() -> void:
	var packed: PackedScene = load("res://src/editor/boat_editor.tscn")
	var editor: Variant = packed.instantiate()
	root.add_child(editor)
	await process_frame
	await process_frame

	_check(editor._spec != null, "лодка загрузилась: %s" % editor._path)
	_check(editor._parts.has("hull"), "корпус собран")
	_check(not (editor._parts["interior"] as Node3D).visible, "в режиме «корпус» интерьер скрыт")

	editor._set_cutaway(true)
	_check(editor._cutaway and (editor._parts["interior"] as Node3D).visible,
		"«разрез» снимает борт и включает интерьер")
	_check((editor._view_buttons[1] as Button).button_pressed, "кнопка «разрез» подсвечена")

	editor._set_cutaway(false)
	_check(not editor._cutaway and (editor._view_buttons[0] as Button).button_pressed,
		"«корпус» возвращает целую обшивку")

	var key := InputEventKey.new()
	key.pressed = true
	key.keycode = KEY_X
	editor._on_hotkey(key)
	_check(editor._cutaway, "клавиша X включает разрез")
	editor._on_hotkey(key)
	_check(not editor._cutaway, "клавиша X выключает разрез")

	var interior: CheckBox = editor._toggles["interior"]
	var was_pressed: bool = interior.button_pressed
	editor._toggle_layer("interior")
	_check(interior.button_pressed != was_pressed, "клавиша I переключает интерьер")
	editor._toggle_layer("interior")

	editor._fit_camera()
	_check(absf(editor._dist - clampf(editor._spec.length_m * 1.35, 12.0, 1600.0)) < 0.01,
		"F вписывает кадр: %.0f м" % editor._dist)

	# Точки правки: маркеры на модели и захват кликом по экранной проекции.
	# По умолчанию они скрыты (чтобы не торчали жёлтыми шарами на снимках),
	# поэтому тест включает их так же, как это делает галочка в окне.
	editor._show_handles = true
	editor._build_handles()
	_check(editor._handles.size() >= 5, "на модели 5 точек правки размеров")
	editor._apply()
	editor._apply()
	var handle_nodes := 0
	for child: Node in (editor._boat_root as Node3D).get_children():
		if child.name == "Handles":
			handle_nodes += 1
	_check(handle_nodes == 1, "пересборка модели не копит узлы точек правки (%d)" % handle_nodes)
	var plus: MeshInstance3D = editor._handles.get("length_plus", null)
	if plus != null:
		var screen: Vector2 = (editor._camera as Camera3D).unproject_position(plus.global_position)
		_check(editor._try_grab_handle(screen), "клик по точке «корма» захватывает её")
		_check(editor._handle_drag == "length_plus"
			and absf(editor._handle_value - editor._spec.length_m) < 0.01,
			"хэндл помнит длину: %.1f м" % editor._handle_value)
		editor._handle_drag = ""
	else:
		_check(false, "хэндл «корма» есть на модели")

	# Отчёт раскладки: у открытой лодки отсеки обязаны влезать.
	_check(bool(editor._layout.get("fits", false)),
		"раскладка отсеков: %.1f из %.1f м, ярусов %d" % [
			float(editor._layout.get("used_m", 0.0)), float(editor._layout.get("capacity_m", 0.0)),
			int(editor._layout.get("levels", 0))])

	# Отсеки правим на копии, чтобы не трогать data/subs.
	var copy := "user://smoke_boat.json"
	var file := FileAccess.open(copy, FileAccess.WRITE)
	file.store_string(FileAccess.get_file_as_string(editor._path))
	file.close()
	editor._open_path(copy)
	var before: int = (editor._data["compartments"] as Array).size()
	editor._add_compartment("galley")
	_check((editor._data["compartments"] as Array).size() == before + 1, "+ отсек добавляет запись")
	editor._pack_compartments()
	editor._save()
	var saved: Variant = JSON.parse_string(FileAccess.get_file_as_string(copy))
	_check(saved is Dictionary and (saved["compartments"] as Array).size() == before + 1,
		"JSON пишется с новым отсеком")
	var fields_ok := true
	for comp: Variant in (saved["compartments"] as Array):
		var entry: Dictionary = comp
		if not entry.has("kind") or not entry.has("length_m") or not entry.has("level"):
			fields_ok = false
	_check(fields_ok, "у отсеков в файле есть kind, length_m и level")

	editor._remove_compartment((editor._data["compartments"] as Array).size() - 1)
	_check((editor._data["compartments"] as Array).size() == before, "✕ убирает отсек")

	# Переполнение: добавляем 20 камбузов, редактор должен предложить убрать лишние.
	for i in 20:
		editor._add_compartment("galley")
	_check(not bool(editor._layout.get("fits", true)), "переполнение видно в отчёте")
	var packed_count: int = (editor._data["compartments"] as Array).size()
	editor._remove_blocked()
	_check(bool(editor._layout.get("fits", true))
		and (editor._data["compartments"] as Array).size() < packed_count,
		"«убрать не влезающие» удаляет лишние отсеки")
	DirAccess.remove_absolute(ProjectSettings.globalize_path(copy))
