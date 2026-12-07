# корпус
# godot --path . res://src/editor/boat_editor.tscn -- --boat=ss_kraken_2.json --yaw=-38 --pitch=8 --dist=86
# разрез
# godot --path . res://src/editor/boat_editor.tscn -- --boat=ss_kraken_2.json --cutaway --yaw=-90 --pitch=6 --dist=70
# панель отсеков (инспектор уже прокручен вниз)
# godot --path . res://src/editor/boat_editor.tscn -- --boat=ss_kraken_1.json --scroll=bottom
extends Node3D
## Редактор подводных лодок: отдельная сцена, не трогает игру.
##
## Запуск:  godot --path . res://src/editor/boat_editor.tscn
## Снимок:  godot --path . res://src/editor/boat_editor.tscn -- --screenshot=/tmp/e.png --shot-frame=40
## На воде:  ... --sea (по умолчанию включено); без воды: ... --no-sea
##
## Всё переключается в окне, аргументы нужны только для снимков: список лодок
## слева, «Открыть»/«Сохранить», «Снимок», «Вид: корпус | разрез», галочки
## слоёв и панель «Отсеки» справа. Горячие клавиши: X — разрез, I — интерьер,
## F — вписать в кадр.
##
## Окружение — как в игре: небо, солнце с тенями, заполняющий свет и тёмное
## море по ватерлинию. «Море» можно снять — тогда виден весь корпус, включая
## антифоулинг ниже воды; «стапель» добавляет сетку 10 м на уровне киля.
## Точки правки размеров по умолчанию скрыты, чтобы не торчать жёлтыми шарами
## на снимках.
##
## Чертеж и ТТХ живут в одном JSON (data/subs/*.json): правишь параметры —
## сразу видишь силуэт, интерьер и сходимость проекта с физикой (масса/балласт).
## Сохранение пишет JSON на диск, поэтому редактор — это дизайн-инструмент,
## а не отдельный формат данных.

const SPEC_DIR := "res://data/subs"

var _camera: Camera3D
var _boat_root: Node3D
var _parts: Dictionary = {}
var _materials: Dictionary = {}

var _path := ""
var _data: Dictionary = {}
var _spec: SubmarineSpec

var _list: ItemList
var _status: Label
var _metrics: Label
var _station_box: VBoxContainer
var _comp_box: VBoxContainer
var _inspector: VBoxContainer
var _scroll: ScrollContainer
var _boat_arg := ""
var _dragging := false
var _capturing := false
var _want_interior := false
var _want_cutaway := false
var _want_scroll_bottom := false
var _want_sea := false
var _want_no_sea := false
var _cutaway := false

# Орбитальная камера
var _yaw := -38.0
var _pitch := 9.0
var _dist := 70.0
var _focus := Vector3.ZERO

var _screenshot_path := ""
var _shot_frame := 40
var _frames := 0

var _toggles := {}
var _view_buttons: Array[Button] = []

# Раскладка отсеков и её проблемы (переполнение, нехватка высоты и т.п.).
var _layout: Dictionary = {}
var _size_spins: Dictionary = {}

# Точки правки размеров прямо на модели: тянем нос/корму/верх/низ/борт.
var _handles_root: Node3D
var _handles: Dictionary = {}
var _handle_drag := ""
var _handle_axis := Vector3.ZERO
var _handle_origin := Vector2.ZERO
var _handle_value := 0.0
var _show_handles := false
var _grid: MeshInstance3D
var _sea: MeshInstance3D
var _sea_check: CheckBox


func _ready() -> void:
	_parse_args()
	_widen_window()
	_build_scene()
	_build_ui()
	_scan_boats()
	_shot_frame = maxi(2, _shot_frame)


func _parse_args() -> void:
	for arg: String in OS.get_cmdline_args() + OS.get_cmdline_user_args():
		if arg.begins_with("--screenshot="):
			_screenshot_path = arg.trim_prefix("--screenshot=")
		elif arg.begins_with("--shot-frame="):
			_shot_frame = int(arg.trim_prefix("--shot-frame="))
		elif arg.begins_with("--boat="):
			_boat_arg = arg.trim_prefix("--boat=")
		elif arg.begins_with("--yaw="):
			_yaw = float(arg.trim_prefix("--yaw="))
		elif arg.begins_with("--pitch="):
			_pitch = float(arg.trim_prefix("--pitch="))
		elif arg.begins_with("--dist="):
			_dist = float(arg.trim_prefix("--dist="))
		elif arg == "--interior":
			_want_interior = true
		elif arg == "--cutaway":
			_want_cutaway = true
		elif arg == "--sea":
			_want_sea = true
		elif arg == "--no-sea":
			_want_no_sea = true
		elif arg == "--scroll=bottom":
			_want_scroll_bottom = true


## Игра рисуется в 320x180; редактору нужен нормальный размер интерфейса.
func _widen_window() -> void:
	var win := get_window()
	win.content_scale_mode = Window.CONTENT_SCALE_MODE_DISABLED
	win.content_scale_size = Vector2i(1280, 720)


func _build_scene() -> void:
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	var sky_material := ProceduralSkyMaterial.new()
	sky_material.sky_top_color = Color(0.16, 0.29, 0.44)
	sky_material.sky_horizon_color = Color(0.48, 0.57, 0.65)
	sky_material.ground_bottom_color = Color(0.07, 0.11, 0.14)
	sky_material.ground_horizon_color = Color(0.36, 0.43, 0.50)
	sky_material.sun_angle_max = 24.0
	sky_material.sun_curve = 0.12
	var sky := Sky.new()
	sky.sky_material = sky_material
	env.sky = sky
	env.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	env.ambient_light_energy = 0.50
	env.tonemap_mode = Environment.TONE_MAPPER_FILMIC
	env.tonemap_exposure = 1.0
	# Глубинный туман, а не экспоненциальный: лодка в 80 метрах остаётся
	# контрастной, а горизонт уходит в дымку. Экспоненциальный с density
	# 0.0012 вымывал краску в бледно-розовый уже на дистанции выстрела.
	env.fog_enabled = true
	env.fog_mode = Environment.FOG_MODE_DEPTH
	env.fog_depth_begin = 140.0
	env.fog_depth_end = 3400.0
	env.fog_depth_curve = 1.5
	env.fog_light_color = Color(0.55, 0.66, 0.74)
	env.fog_light_energy = 0.9
	env.fog_sky_affect = 0.4
	var world_env := WorldEnvironment.new()
	world_env.environment = env
	add_child(world_env)

	var sun := DirectionalLight3D.new()
	# Азимут +125°: свет с носа-левого борта, то есть на ту сторону, которую
	# видит камера по умолчанию. При -125° видимый борт всегда в тени и лодка
	# читается чёрным силуэтом, сколько ни поднимай Exposure.
	sun.rotation_degrees = Vector3(-42.0, 125.0, 0.0)
	sun.light_energy = 1.35
	sun.light_color = Color(1.0, 0.96, 0.90)
	sun.shadow_enabled = true
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	sun.directional_shadow_max_distance = 220.0
	sun.shadow_blur = 1.4
	add_child(sun)

	# Заполняющий свет с противоположного борта: без него тёмная краска
	# в тени выгорает в чёрный силуэт и объём корпуса не читается.
	var fill := DirectionalLight3D.new()
	fill.name = "Fill"
	fill.rotation_degrees = Vector3(-18.0, -60.0, 0.0)
	fill.light_energy = 0.45
	fill.light_color = Color(0.55, 0.68, 0.88)
	add_child(fill)

	_camera = Camera3D.new()
	_camera.fov = 32.0
	_camera.near = 0.1
	_camera.far = 6000.0
	add_child(_camera)
	_camera.current = true
	_update_camera()

	_sea = _make_sea()
	_sea.visible = true
	add_child(_sea)
	_grid = _make_grid()
	add_child(_grid)
	_grid.visible = false

	_boat_root = Node3D.new()
	_boat_root.name = "Boat"
	add_child(_boat_root)


## Море вместо коричневой сетки: редактор показывает лодку так, как её
## увидит игрок, — по ватерлинию, с бликом и отражением неба.
func _make_sea() -> MeshInstance3D:
	var plane := PlaneMesh.new()
	plane.size = Vector2(6000.0, 6000.0)
	var sea := MeshInstance3D.new()
	sea.name = "Sea"
	sea.mesh = plane
	sea.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	var material := StandardMaterial3D.new()
	# Матовое тёмное море: зеркальный блеск на большой плоскости превращал
	# воду в белое молоко и пересвечивал корпус. Убираем френель (metallic_specular
	# = 0) — остаётся тёмная диффузная вода, которая принимает тень от лодки.
	material.albedo_color = Color(0.065, 0.135, 0.175, 0.98)
	material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	material.roughness = 0.85
	material.metallic = 0.0
	material.metallic_specular = 0.0
	sea.material_override = material
	return sea


## Сетка «стапеля»: 10 м клетка, оси красная/синяя.
func _make_grid() -> MeshInstance3D:
	var vertices := PackedVector3Array()
	var colors := PackedColorArray()
	var half := 160
	for i in range(-half, half + 1, 10):
		var color := Color(0.30, 0.36, 0.40, 1.0)
		if i == 0:
			color = Color(0.55, 0.30, 0.28, 1.0)
		vertices.append(Vector3(float(i), 0.0, -half))
		vertices.append(Vector3(float(i), 0.0, half))
		colors.append(color)
		colors.append(color)
		var cross_color := Color(0.30, 0.36, 0.40, 1.0) if i != 0 else Color(0.28, 0.34, 0.55, 1.0)
		vertices.append(Vector3(-half, 0.0, float(i)))
		vertices.append(Vector3(half, 0.0, float(i)))
		colors.append(cross_color)
		colors.append(cross_color)
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = vertices
	arrays[Mesh.ARRAY_COLOR] = colors
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_LINES, arrays)
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.vertex_color_use_as_albedo = true
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.material_override = material
	return instance


# --- Интерфейс ---

func _build_ui() -> void:
	var layer := CanvasLayer.new()
	add_child(layer)
	var root := Control.new()
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(root)

	# Левая колонка: каталог лодок, вид, видимость слоев, сводка ТТХ.
	var left := PanelContainer.new()
	left.position = Vector2(12.0, 12.0)
	left.anchor_bottom = 1.0
	left.offset_bottom = -56.0
	left.custom_minimum_size = Vector2(238.0, 0.0)
	root.add_child(left)
	var left_box := VBoxContainer.new()
	left_box.add_theme_constant_override("separation", 7)
	left.add_child(left_box)
	left_box.add_child(_title("Лодки"))
	_list = ItemList.new()
	_list.custom_minimum_size = Vector2(222.0, 110.0)
	_list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_list.item_selected.connect(_on_list_selected)
	left_box.add_child(_list)
	var buttons := HBoxContainer.new()
	buttons.add_child(_button("Открыть", _open_selected))
	buttons.add_child(_button("Сохранить", _save))
	buttons.add_child(_button("Снимок", _save_screenshot))
	left_box.add_child(buttons)

	# Режим просмотра — двумя кнопками, чтобы «разрез» не искали в слоях.
	left_box.add_child(_title("Вид"))
	var view_row := HBoxContainer.new()
	var full := _button("корпус", func() -> void: _set_cutaway(false))
	full.tooltip_text = "целый корпус: палуба, рубка, обшивка с обоих бортов"
	var cut := _button("разрез", func() -> void: _set_cutaway(true))
	cut.tooltip_text = "снять левый борт и половину палубы — видно отсеки (X)"
	var view_group := ButtonGroup.new()
	for button: Button in [full, cut]:
		button.toggle_mode = true
		button.button_group = view_group
		view_row.add_child(button)
	left_box.add_child(view_row)
	_view_buttons = [full, cut]
	_sync_view_buttons()

	left_box.add_child(_title("Слои"))
	var layers := GridContainer.new()
	layers.columns = 2
	for key in ["hull", "deck", "tower", "details", "interior"]:
		var check := CheckBox.new()
		check.text = _layer_name(key)
		check.button_pressed = key != "interior"
		check.toggled.connect(func(_pressed: bool) -> void: _apply_visibility())
		layers.add_child(check)
		_toggles[key] = check
	var wire := CheckBox.new()
	wire.text = "рёбра"
	wire.toggled.connect(func(_pressed: bool) -> void: _apply_edges())
	layers.add_child(wire)
	_toggles["wire"] = wire
	var handles := CheckBox.new()
	handles.text = "точки правки"
	handles.button_pressed = _show_handles
	handles.tooltip_text = "тяните жёлтые точки мышью: нос, корма, верх, низ, борт"
	handles.toggled.connect(func(pressed: bool) -> void:
		_show_handles = pressed
		_build_handles())
	layers.add_child(handles)
	_toggles["handles"] = handles
	left_box.add_child(layers)

	# Окружение: море и стапель — отдельно от слоёв самой лодки.
	var scene_row := HBoxContainer.new()
	var sea_check := CheckBox.new()
	sea_check.text = "море"
	sea_check.button_pressed = true
	sea_check.tooltip_text = "показывать лодку по ватерлинию, как в игре"
	sea_check.toggled.connect(func(pressed: bool) -> void:
		if _sea != null:
			_sea.visible = pressed
		_update_focus())
	scene_row.add_child(sea_check)
	_sea_check = sea_check
	var grid_check := CheckBox.new()
	grid_check.text = "стапель"
	grid_check.button_pressed = false
	grid_check.tooltip_text = "сетка 10 м на уровне киля — для проверки размерений"
	grid_check.toggled.connect(func(pressed: bool) -> void:
		if _grid != null:
			_grid.visible = pressed)
	scene_row.add_child(grid_check)
	left_box.add_child(scene_row)

	left_box.add_child(_title("Проект"))
	_metrics = _label("", 12)
	left_box.add_child(_metrics)

	# Правая колонка: инспектор параметров.
	var right := PanelContainer.new()
	right.anchor_left = 1.0
	right.anchor_right = 1.0
	right.anchor_top = 0.0
	right.anchor_bottom = 1.0
	right.offset_left = -346.0
	right.offset_right = -12.0
	right.offset_top = 12.0
	right.offset_bottom = -12.0
	root.add_child(right)
	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	right.add_child(scroll)
	_scroll = scroll
	_inspector = VBoxContainer.new()
	_inspector.custom_minimum_size = Vector2(306.0, 0.0)
	_inspector.add_theme_constant_override("separation", 6)
	scroll.add_child(_inspector)
	_build_inspector()

	# Статус и подсказка идут справа от панели, чтобы не наезжать на сводку.
	_status = _label("", 12)
	_status.anchor_top = 1.0
	_status.anchor_bottom = 1.0
	_status.offset_left = 264.0
	_status.offset_right = 920.0
	_status.offset_top = -26.0
	_status.offset_bottom = -6.0
	root.add_child(_status)

	var hint := _label("ЛКМ — вращение · СКМ — сдвиг · колесо — зум · F — вписать · X — разрез · I — интерьер", 11)
	hint.anchor_top = 1.0
	hint.anchor_bottom = 1.0
	hint.offset_left = 264.0
	hint.offset_right = 920.0
	hint.offset_top = -46.0
	hint.offset_bottom = -28.0
	hint.add_theme_color_override("font_color", Color(0.70, 0.78, 0.84))
	root.add_child(hint)

	# Аргументы командной строки перекрывают состояние переключателей.
	if _want_interior:
		if _toggles.has("interior"):
			(_toggles["interior"] as CheckBox).button_pressed = true
		if _toggles.has("hull"):
			(_toggles["hull"] as CheckBox).button_pressed = false
	if _want_cutaway:
		_cutaway = true
		_sync_view_buttons()
		if _toggles.has("interior"):
			(_toggles["interior"] as CheckBox).set_pressed_no_signal(true)
		# Разрез читается с борта, а не с ракурса: ставим камеру по траверзу.
		if absf(_yaw) < 20.0:
			_yaw = -90.0
	if _want_sea and _sea_check != null:
		_sea_check.button_pressed = true
		if _sea != null:
			_sea.visible = true
	if _want_no_sea and _sea_check != null:
		_sea_check.button_pressed = false
		if _sea != null:
			_sea.visible = false
		_update_focus()


func _title(text: String) -> Label:
	var label := _label(text, 14)
	label.add_theme_color_override("font_color", Color(0.86, 0.94, 0.99))
	return label


func _label(text: String, size: int) -> Label:
	var label := Label.new()
	label.text = text
	label.add_theme_font_size_override("font_size", size)
	return label


func _button(caption: String, callback: Callable) -> Button:
	var button := Button.new()
	button.text = caption
	button.add_theme_font_size_override("font_size", 13)
	button.pressed.connect(callback)
	return button


static func _layer_name(key: String) -> String:
	match key:
		"hull":
			return "корпус"
		"deck":
			return "палуба"
		"tower":
			return "рубка"
		"details":
			return "детали"
		"interior":
			return "интерьер"
	return key


# --- Инспектор ---

func _build_inspector() -> void:
	if _data.is_empty() or not _data.has("hull"):
		_inspector.add_child(_label("Нет открытой лодки", 12))
		return
	_inspector.add_child(_title("Размерения и масса"))
	_add_size_spin("length_m", "длина, м", 8.0, 240.0, 0.5)
	_add_size_spin("beam_m", "ширина, м", 1.5, 40.0, 0.1)
	_add_size_spin("height_m", "высота корпуса, м", 1.5, 26.0, 0.1)
	_add_size_spin("volume_m3", "объём, м³", 20.0, 60000.0, 1.0)
	_add_size_spin("dry_mass_kg", "сухая масса, кг", 5000.0, 80000000.0, 1000.0)
	_add_size_spin("crush_depth_m", "предел, м", 20.0, 600.0, 5.0)

	_inspector.add_child(_title("Обвод"))
	var era := CheckBox.new()
	era.text = "обводы 1890–1910-х: плоская палуба, скулы"
	era.button_pressed = float((_data["geometry"] as Dictionary).get("ring_power", 2.0)) > 2.5
	era.tooltip_text = "снять — гладкая «сигара», включить — коробчатый корпус эпохи"
	era.toggled.connect(func(pressed: bool) -> void:
		(_data["geometry"] as Dictionary)["ring_power"] = 4.5 if pressed else 2.0
		_apply())
	_inspector.add_child(era)

	_inspector.add_child(_title("Шпангоуты (w, h, y)"))
	var station_buttons := HBoxContainer.new()
	station_buttons.add_child(_button("+ станция", func() -> void: _set_station_count(1)))
	station_buttons.add_child(_button("− станция", func() -> void: _set_station_count(-1)))
	_inspector.add_child(station_buttons)
	_station_box = VBoxContainer.new()
	_station_box.add_theme_constant_override("separation", 2)
	_inspector.add_child(_station_box)
	_rebuild_station_rows()

	_inspector.add_child(_title("Палуба-надстройка"))
	_add_geo_spin("deck", "t0", "начало", 0.0, 1.0, 0.01)
	_add_geo_spin("deck", "t1", "конец", 0.0, 1.0, 0.01)
	_add_geo_spin("deck", "width", "ширина", 0.3, 1.2, 0.01)
	_add_geo_spin("deck", "height", "высота, м", 0.1, 2.0, 0.05)
	_add_geo_spin("deck", "lift", "подъём, м", -0.2, 0.6, 0.01)

	_inspector.add_child(_title("Рубка"))
	_add_geo_spin("tower", "t", "положение", 0.05, 0.95, 0.01)
	_add_geo_spin("tower", "length_m", "длина, м", 1.0, 30.0, 0.1)
	_add_geo_spin("tower", "width_m", "ширина, м", 1.0, 14.0, 0.1)
	_add_geo_spin("tower", "height_m", "высота, м", 0.8, 10.0, 0.1)
	var style_row := HBoxContainer.new()
	style_row.add_theme_constant_override("separation", 4)
	var style_label := _label("силуэт", 12)
	style_label.custom_minimum_size = Vector2(136.0, 0.0)
	style_row.add_child(style_label)
	var style_pick := OptionButton.new()
	style_pick.custom_minimum_size = Vector2(150.0, 0.0)
	var styles := ["streamlined", "box", "dome"]
	for caption: String in ["обтекаемая", "коробчатая", "купол"]:
		style_pick.add_item(caption)
	var tower_block: Dictionary = (_data["geometry"] as Dictionary).get("tower", {})
	style_pick.select(maxi(0, styles.find(str(tower_block.get("style", "streamlined")))))
	style_pick.item_selected.connect(func(index: int) -> void:
		_write_geo("tower", "style", styles[clampi(index, 0, styles.size() - 1)])
		_apply())
	style_row.add_child(style_pick)
	_inspector.add_child(style_row)

	_inspector.add_child(_title("Детали"))
	_add_fit_spin("deck_gun_t", "орудие, t", 0.02, 0.9, 0.01)
	_add_fit_check("saddle_tanks", "бортовые цистерны")
	_add_fit_check("net_cutter", "сетерез")
	_add_fit_check("wire", "антенный провод")
	_add_fit_check("era_details", "детали эпохи")
	_add_fit_check("bilge_keels", "скуловые кили", false)
	_add_fit_check("skeg", "кормовой киль", false)
	_add_fit_check("shaft_struts", "кронштейны вала")

	_inspector.add_child(_title("Отсеки (нос → корма)"))
	_inspector.add_child(_label(
		"Тип задаёт начинку. Объём участвует в затоплении, центр — в дифференте.", 11))
	var add_row := HBoxContainer.new()
	add_row.add_theme_constant_override("separation", 4)
	var picker := OptionButton.new()
	picker.custom_minimum_size = Vector2(186.0, 0.0)
	for kind: String in CompartmentCatalog.kinds():
		picker.add_item(CompartmentCatalog.title_of(kind))
	picker.select(0)
	add_row.add_child(picker)
	add_row.add_child(_button("+ отсек", func() -> void: _add_compartment(
		CompartmentCatalog.kinds()[maxi(0, picker.selected)])))
	_inspector.add_child(add_row)
	var pack_row := HBoxContainer.new()
	pack_row.add_theme_constant_override("separation", 4)
	var pack := _button("стыковать отсеки", _pack_compartments)
	pack.tooltip_text = "разложить отсеки подряд от носа к корме, сохранив длины"
	pack_row.add_child(pack)
	var drop := _button("убрать не влезающие", _remove_blocked)
	drop.tooltip_text = "удалить отсеки, которым не хватило длины или высоты корпуса"
	pack_row.add_child(drop)
	_inspector.add_child(pack_row)
	_comp_box = VBoxContainer.new()
	_comp_box.add_theme_constant_override("separation", 4)
	_inspector.add_child(_comp_box)
	_rebuild_comp_rows()


func _rebuild_inspector() -> void:
	_size_spins.clear()
	for child in _inspector.get_children():
		_inspector.remove_child(child)
		child.queue_free()
	_build_inspector()


func _spin_row(caption: String, value: float, min_value: float, max_value: float, step: float,
		callback: Callable) -> SpinBox:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 4)
	var label := _label(caption, 12)
	label.custom_minimum_size = Vector2(136.0, 0.0)
	row.add_child(label)
	var spin := SpinBox.new()
	spin.min_value = min_value
	spin.max_value = max_value
	spin.step = step
	spin.custom_minimum_size = Vector2(150.0, 0.0)
	spin.set_value_no_signal(value)
	spin.value_changed.connect(callback)
	row.add_child(spin)
	_inspector.add_child(row)
	return spin


func _add_size_spin(key: String, caption: String, min_value: float, max_value: float, step: float) -> void:
	var hull: Dictionary = _data["hull"]
	var spin := _spin_row(caption, float(hull.get(key, 1.0)), min_value, max_value, step,
		func(value: float) -> void:
			(_data["hull"] as Dictionary)[key] = value
			_apply())
	_size_spins[key] = spin


func _add_geo_spin(section: String, key: String, caption: String, min_value: float,
		max_value: float, step: float) -> void:
	var block: Dictionary = (_data["geometry"] as Dictionary).get(section, {})
	_spin_row(caption, float(block.get(key, 0.0)), min_value, max_value, step,
		func(value: float) -> void:
			_write_geo(section, key, value)
			_apply())


func _add_fit_spin(key: String, caption: String, min_value: float, max_value: float, step: float) -> void:
	var fit: Dictionary = (_data["geometry"] as Dictionary).get("fittings", {})
	_spin_row(caption, float(fit.get(key, 0.0)), min_value, max_value, step,
		func(value: float) -> void:
			_write_geo("fittings", key, value)
			_apply())


func _add_fit_check(key: String, caption: String, default_value := true) -> void:
	var fit: Dictionary = (_data["geometry"] as Dictionary).get("fittings", {})
	var check := CheckBox.new()
	check.text = caption
	check.button_pressed = bool(fit.get(key, default_value))
	check.toggled.connect(func(pressed: bool) -> void:
		_write_geo("fittings", key, pressed)
		_apply())
	_inspector.add_child(check)


func _write_geo(section: String, key: String, value: Variant) -> void:
	var geo: Dictionary = _data["geometry"]
	var block: Dictionary = geo.get(section, {})
	block[key] = value
	geo[section] = block
	_data["geometry"] = geo


func _rebuild_station_rows() -> void:
	for child in _station_box.get_children():
		_station_box.remove_child(child)
		child.queue_free()
	var stations: Array = (_data["geometry"] as Dictionary).get("stations", [])
	for i in stations.size():
		var s: Dictionary = stations[i]
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 2)
		var caption := _label("t=%.3f" % float(s.get("t", 0.0)), 11)
		caption.custom_minimum_size = Vector2(64.0, 0.0)
		row.add_child(caption)
		for key in ["w", "h", "y"]:
			var spin := SpinBox.new()
			spin.min_value = -0.5 if key == "y" else 0.02
			spin.max_value = 1.2
			spin.step = 0.01
			spin.custom_minimum_size = Vector2(74.0, 0.0)
			spin.tooltip_text = key
			spin.set_value_no_signal(float(s.get(key, 0.0)))
			spin.value_changed.connect(func(value: float) -> void: _set_station(i, key, value))
			row.add_child(spin)
		_station_box.add_child(row)


func _set_station(index: int, key: String, value: float) -> void:
	var geo: Dictionary = _data["geometry"]
	var stations: Array = geo.get("stations", [])
	if index < 0 or index >= stations.size():
		return
	(stations[index] as Dictionary)[key] = value
	geo["stations"] = stations
	_apply()


func _set_station_count(delta: int) -> void:
	var geo: Dictionary = _data["geometry"]
	var old: Array = geo.get("stations", [])
	if old.is_empty():
		return
	var count := clampi(old.size() + delta, 4, 24)
	var rebuilt: Array = []
	for i in count:
		var t := float(i) / float(count - 1)
		var section := HullBuilder.section_at(old, t)
		rebuilt.append({"t": t, "w": section.x, "h": section.y, "y": section.z})
	geo["stations"] = rebuilt
	_apply()
	_rebuild_station_rows()
	_status.text = "Шпангоутов: %d" % count


# --- Отсеки: список типов из CompartmentCatalog, свойства правятся на месте ---

func _comps() -> Array:
	var arr: Variant = _data.get("compartments", [])
	if not arr is Array:
		arr = []
		_data["compartments"] = arr
	return arr


func _half_len() -> float:
	return float((_data.get("hull", {}) as Dictionary).get("length_m", 50.0)) * 0.5


func _rebuild_comp_rows() -> void:
	if _comp_box == null:
		return
	for child in _comp_box.get_children():
		_comp_box.remove_child(child)
		child.queue_free()
	var comps := _comps()
	if comps.is_empty():
		_comp_box.add_child(_label("Отсеков нет: выбери тип и нажми «+ отсек».", 11))
		return
	for i in comps.size():
		_comp_box.add_child(_comp_row(i, comps[i] as Dictionary))


func _layout_entry(index: int) -> Dictionary:
	for entry: Dictionary in _layout.get("entries", []):
		if int(entry.get("index", -1)) == index:
			return entry
	return {}


func _comp_row(index: int, comp: Dictionary) -> Control:
	var panel := PanelContainer.new()
	var margin := MarginContainer.new()
	for side: String in ["left", "right"]:
		margin.add_theme_constant_override("margin_" + side, 6)
	for side: String in ["top", "bottom"]:
		margin.add_theme_constant_override("margin_" + side, 4)
	panel.add_child(margin)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 2)
	margin.add_child(box)

	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 4)
	var picker := OptionButton.new()
	picker.custom_minimum_size = Vector2(208.0, 0.0)
	var kinds := CompartmentCatalog.kinds()
	var kind := str(comp.get("kind", comp.get("id", "")))
	for i in kinds.size():
		picker.add_item(CompartmentCatalog.title_of(kinds[i]))
		if kinds[i] == kind:
			picker.select(i)
	picker.tooltip_text = CompartmentCatalog.hint_of(kind)
	picker.item_selected.connect(func(selected: int) -> void: _set_comp_kind(index, kinds[selected]))
	head.add_child(picker)
	var remove := _button("✕", func() -> void: _remove_compartment(index))
	remove.tooltip_text = "убрать отсек"
	head.add_child(remove)
	box.add_child(head)

	var grid := GridContainer.new()
	grid.columns = 2
	box.add_child(grid)
	_add_comp_spin(grid, index, comp, "volume_m3", "объём, м³", 2.0, 3000.0, 1.0)
	_add_comp_spin(grid, index, comp, "length_m", "длина, м", 1.0, 60.0, 0.1)
	_add_comp_spin(grid, index, comp, "level", "ярус (0 — низ)", 0.0, 7.0, 1.0)
	var entry := _layout_entry(index)
	if not bool(entry.get("fits", true)):
		var warn := _label("не влезает: " + str(entry.get("reason", "")), 11)
		warn.add_theme_color_override("font_color", Color(1.0, 0.62, 0.48))
		warn.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		box.add_child(warn)
	return panel


func _add_comp_spin(grid: GridContainer, index: int, comp: Dictionary, key: String,
		caption: String, min_value: float, max_value: float, step: float) -> void:
	var label := _label(caption, 11)
	label.custom_minimum_size = Vector2(116.0, 0.0)
	grid.add_child(label)
	var spin := SpinBox.new()
	spin.min_value = min_value
	spin.max_value = max_value
	spin.step = step
	spin.custom_minimum_size = Vector2(110.0, 0.0)
	var value := CompartmentCatalog.center_z(comp) if key == "center_z" else float(comp.get(key, 0.0))
	spin.set_value_no_signal(value)
	spin.value_changed.connect(func(new_value: float) -> void: _set_comp_value(index, key, new_value))
	grid.add_child(spin)


func _set_comp_value(index: int, key: String, value: float) -> void:
	var comps := _comps()
	if index < 0 or index >= comps.size():
		return
	var comp: Dictionary = comps[index]
	if key == "center_z":
		var center: Array = comp.get("center", [0.0, -0.5, 0.0])
		while center.size() < 3:
			center.append(0.0)
		center[2] = value
		comp["center"] = center
	elif key == "level":
		comp["level"] = int(round(value))
	else:
		comp[key] = value
	_apply()


func _set_comp_kind(index: int, kind: String) -> void:
	var comps := _comps()
	if index < 0 or index >= comps.size():
		return
	var comp: Dictionary = comps[index]
	var old_kind := str(comp.get("kind", comp.get("id", "")))
	# Если отсек не правили руками — подставляем типовые размеры нового типа.
	var pristine := str(comp.get("name", "")) == CompartmentCatalog.title_of(old_kind)
	comp["kind"] = kind
	comp["name"] = CompartmentCatalog.title_of(kind)
	if pristine:
		var meta := CompartmentCatalog.by_kind(kind)
		comp["volume_m3"] = float(meta.get("volume_m3", 20.0))
		comp["length_m"] = float(meta.get("length_m", 3.0))
		comp["level"] = int(meta.get("level", 0))
	_apply()
	_rebuild_comp_rows()


func _add_compartment(kind: String) -> void:
	var comps := _comps()
	var half := _half_len()
	var z := -half * 0.6
	if not comps.is_empty():
		var last: Dictionary = comps[comps.size() - 1]
		z = CompartmentCatalog.center_z(last) + (float(last.get("length_m", 3.0)) + 4.0) * 0.5 + 0.5
	z = clampf(z, -half * 0.9, half * 0.9)
	comps.append(CompartmentCatalog.make_entry(kind, z, comps.size()))
	_data["compartments"] = comps
	_apply()
	_rebuild_comp_rows()
	if bool(_layout.get("fits", true)):
		_status.text = "Добавлен отсек: %s" % CompartmentCatalog.title_of(kind)
	else:
		_status.text = "Добавлен, но не влезает: %s" % str(_layout.get("message", ""))


func _remove_compartment(index: int) -> void:
	var comps := _comps()
	if index < 0 or index >= comps.size():
		return
	var removed: Dictionary = comps[index]
	comps.remove_at(index)
	_data["compartments"] = comps
	_apply()
	_rebuild_comp_rows()
	_status.text = "Убран отсек: %s" % str(removed.get("name", ""))


## Кладёт отсеки вплотную друг к другу: порядок в списке = порядок от носа к корме.
## Длины сохраняются, меняются только центры (они же участвуют в дифференте).
## Отсек боевой рубки стоит над центральным постом, а не в общем ряду.
func _pack_compartments() -> void:
	var comps := _comps()
	if comps.is_empty():
		return
	var total := 0.0
	for comp: Variant in comps:
		if str((comp as Dictionary).get("kind", "")) == "conning_tower":
			continue
		total += maxf(1.0, float((comp as Dictionary).get("length_m", 3.0)))
	var z := -total * 0.5
	for comp: Variant in comps:
		var entry: Dictionary = comp
		if str(entry.get("kind", "")) == "conning_tower":
			continue
		var length := maxf(1.0, float(entry.get("length_m", 3.0)))
		var center: Array = entry.get("center", [0.0, -0.5, 0.0])
		while center.size() < 3:
			center.append(0.0)
		center[2] = z + length * 0.5
		entry["center"] = center
		z += length
	_apply()
	_rebuild_comp_rows()
	var message := str(_layout.get("message", ""))
	_status.text = "Отсеки состыкованы: %.1f м (корпус %.1f м)" % [total, _half_len() * 2.0]
	if not message.is_empty():
		_status.text += " — " + message


## Убрать отсеки, которым не хватило корпуса: то же, что человек удалил бы вручную.
func _remove_blocked() -> void:
	var comps := _comps()
	var blocked: Array[int] = []
	for entry: Dictionary in _layout.get("entries", []):
		if not bool(entry.get("fits", true)):
			blocked.append(int(entry["index"]))
	if blocked.is_empty():
		_status.text = "Все отсеки влезают — удалять нечего"
		return
	blocked.sort()
	blocked.reverse()
	for index: int in blocked:
		if index >= 0 and index < comps.size():
			comps.remove_at(index)
	_data["compartments"] = comps
	_apply()
	_rebuild_comp_rows()
	_status.text = "Убрано отсеков: %d" % blocked.size()


# --- Модель, файлы, камера ---

func _scan_boats() -> void:
	_list.clear()
	var files: Array = DirAccess.get_files_at(SPEC_DIR)
	files.sort()
	var want := _boat_arg
	# По умолчанию открываем реальную лодку эпохи (Type VIIC), а не прототип.
	if want.is_empty() and files.has("u96_1941.json"):
		want = "u96_1941.json"
	elif want.is_empty() and files.has("ss_kraken_1.json"):
		want = "ss_kraken_1.json"
	var opened := false
	for file: String in files:
		if not file.ends_with(".json"):
			continue
		_list.add_item(file)
		var index := _list.item_count - 1
		if not opened and (want.is_empty() or file == want):
			_list.select(index)
			_open_path("%s/%s" % [SPEC_DIR, file])
			opened = true
	if not opened and _list.item_count > 0:
		_list.select(0)
		_open_path("%s/%s" % [SPEC_DIR, _list.get_item_text(0)])


func _on_list_selected(index: int) -> void:
	_open_path("%s/%s" % [SPEC_DIR, _list.get_item_text(index)])


func _open_selected() -> void:
	var selection := _list.get_selected_items()
	if selection.is_empty():
		return
	_open_path("%s/%s" % [SPEC_DIR, _list.get_item_text(selection[0])])


func _open_path(path: String) -> void:
	var text := FileAccess.get_file_as_string(path)
	if text.is_empty():
		_status.text = "Не читается: %s" % path
		return
	var parsed: Variant = JSON.parse_string(text)
	if not parsed is Dictionary:
		_status.text = "Битый JSON: %s" % path
		return
	_data = parsed
	_path = path
	_ensure_geometry()
	_rebuild_inspector()
	_apply()
	# Строки отсеков пересоздаём после раскладки: иначе пометки «не влезает»
	# не появятся до первого изменения, ведь инспектор строился до _apply.
	_rebuild_comp_rows()
	_status.text = "Открыта %s — шпангоутов %d" % [path.get_file(), _station_count()]


func _station_count() -> int:
	return ((_data.get("geometry", {}) as Dictionary).get("stations", []) as Array).size()


func _save() -> void:
	if _path.is_empty():
		return
	var file := FileAccess.open(_path, FileAccess.WRITE)
	if file == null:
		_status.text = "Не записывается: %s" % _path
		return
	file.store_string(JSON.stringify(_data, "  ", false))
	file.close()
	_status.text = "Сохранено: %s" % _path.get_file()


## Если в JSON нет чертежа — подставляем обводы по умолчанию, чтобы было что править.
func _ensure_geometry() -> void:
	var geo: Dictionary = _data.get("geometry", {})
	if geo.is_empty():
		geo = {"stations": HullBuilder.DEFAULT_STATIONS.duplicate(true)}
	if not geo.has("stations") or (geo["stations"] as Array).is_empty():
		geo["stations"] = HullBuilder.DEFAULT_STATIONS.duplicate(true)
	if not geo.has("deck"):
		geo["deck"] = HullBuilder.DEFAULT_DECK.duplicate(true)
	if not geo.has("tower"):
		geo["tower"] = HullBuilder.DEFAULT_TOWER.duplicate(true)
	if not geo.has("fittings"):
		geo["fittings"] = HullBuilder.DEFAULT_FITTINGS.duplicate(true)
	_data["geometry"] = geo


func _apply() -> void:
	if _data.is_empty():
		return
	_spec = SubmarineSpec.from_dict(_data)
	_layout = HullBuilder.interior_report(_spec)
	_sync_centers()
	_rebuild_model()
	_refresh_metrics()


## Центры отсеков в JSON — для физики затопления; интерьер раскладывается
## подряд, поэтому центры всегда подгоняем под раскладку: иначе дифферент
## и момент затопления считались бы по «старым» местам.
func _sync_centers() -> void:
	var comps := _comps()
	for entry: Dictionary in _layout.get("entries", []):
		var index := int(entry.get("index", -1))
		if index < 0 or index >= comps.size() or bool(entry.get("in_tower", false)):
			continue
		var comp: Dictionary = comps[index]
		var center: Array = comp.get("center", [0.0, -0.5, 0.0])
		while center.size() < 3:
			center.append(0.0)
		center[0] = 0.0
		center[2] = float(entry.get("z", 0.0))
		if bool(entry.get("fits", false)):
			center[1] = float(entry.get("floor_y", 0.0)) + float(entry.get("height", 0.0)) * 0.5
		comp["center"] = center


func _rebuild_model() -> void:
	if _spec == null:
		return
	_materials = HullBuilder.make_materials()
	if _boat_root != null:
		remove_child(_boat_root)
		_boat_root.free()
	_boat_root = Node3D.new()
	_boat_root.name = "Boat"
	add_child(_boat_root)
	_parts = HullBuilder.build(_boat_root, _spec, _materials, {"cutaway": _cutaway})
	_parts["edges"] = HullBuilder.build_edges(_boat_root, _spec)
	if _cutaway:
		# В разрезе снятый борт затеняет отсеки — подвешиваем лампу внутрь корпуса.
		var lamp := OmniLight3D.new()
		lamp.name = "InteriorLight"
		lamp.position = Vector3(0.0, 0.2, 0.0)
		lamp.omni_range = maxf(10.0, _spec.length_m * 0.6)
		lamp.light_energy = 1.4
		lamp.light_color = Color(1.0, 0.93, 0.80)
		_boat_root.add_child(lamp)
	# Лодка сидит по ватерлинии: осадка уходит под воду, палуба — над водой.
	var waterline_y := _spec.height_m * 0.5 - _spec.draft_m
	_boat_root.position.y = waterline_y
	_update_focus()
	if _grid != null:
		_grid.position.y = -_spec.draft_m
	_apply_visibility()
	_apply_edges()
	_build_handles()
	_update_camera()


## Жёлтые точки на модели: тянем и меняем длину/ширину/высоту без панели.
## Радиус маркера — от габаритов лодки, иначе на 130-метровой его не найти.
func _build_handles() -> void:
	_handles.clear()
	# Старые маркеры живут в отдельном узле: без этого каждая пересборка
	# копила бы дубликаты сфер в сцене.
	if _handles_root != null and is_instance_valid(_handles_root):
		if _handles_root.get_parent() != null:
			_handles_root.get_parent().remove_child(_handles_root)
		_handles_root.queue_free()
	_handles_root = null
	if _spec == null or _boat_root == null or not _show_handles:
		return
	_handles_root = Node3D.new()
	_handles_root.name = "Handles"
	_boat_root.add_child(_handles_root)
	var radius := clampf(maxf(_spec.length_m, maxf(_spec.beam_m, _spec.height_m)) * 0.012, 0.22, 1.3)
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.albedo_color = Color(1.0, 0.82, 0.25)
	material.no_depth_test = true
	var half_l := _spec.length_m * 0.5
	var half_b := _spec.beam_m * 0.5
	var half_h := _spec.height_m * 0.5
	var items := {
		"length_minus": Vector3(0.0, 0.0, -half_l),
		"length_plus": Vector3(0.0, 0.0, half_l),
		"height_plus": Vector3(0.0, half_h, 0.0),
		"height_minus": Vector3(0.0, -half_h, 0.0),
		"beam_plus": Vector3(half_b, 0.0, 0.0),
	}
	for key: String in items:
		var marker := MeshInstance3D.new()
		marker.name = key
		var mesh := SphereMesh.new()
		mesh.radius = radius
		mesh.height = radius * 2.0
		mesh.radial_segments = 12
		mesh.rings = 6
		marker.mesh = mesh
		marker.material_override = material
		marker.position = items[key]
		_handles_root.add_child(marker)
		_handles[key] = marker


## «Разрез»: левый борт и половина палубы сняты, интерьер включён.
## Пересобираем модель, потому что меняется не видимость, а сама геометрия.
func _set_cutaway(pressed: bool) -> void:
	if _cutaway == pressed:
		_sync_view_buttons()
		return
	_cutaway = pressed
	if pressed:
		var check: CheckBox = _toggles.get("interior", null)
		if check != null and not check.button_pressed:
			check.button_pressed = true
		if absf(_yaw) < 20.0:
			_yaw = -90.0
	_sync_view_buttons()
	_rebuild_model()
	_status.text = "Разрез: %s" % ("левый борт снят" if pressed else "корпус целиком")


## Кнопки «корпус | разрез» держим в согласии с _cutaway (в т.ч. после --cutaway).
func _sync_view_buttons() -> void:
	if _view_buttons.size() < 2:
		return
	_view_buttons[0].set_pressed_no_signal(not _cutaway)
	_view_buttons[1].set_pressed_no_signal(_cutaway)


## Горячие клавиши: буквы не должны воровать ввод у полей со значениями.
func _toggle_layer(key: String) -> void:
	var check: CheckBox = _toggles.get(key, null)
	if check == null:
		return
	check.button_pressed = not check.button_pressed
	_status.text = "%s: %s" % [check.text, "видно" if check.button_pressed else "скрыто"]


## Вписать лодку в кадр после вращения/разреза.
## Точка взгляда: на воде — по надводной части, без воды — по центру корпуса.
func _update_focus() -> void:
	if _spec == null:
		return
	var waterline_y := _spec.height_m * 0.5 - _spec.draft_m
	var show_sea := _sea != null and _sea.visible
	_focus = Vector3(0.0, waterline_y + (1.6 if show_sea else 0.0), 0.0)
	_update_camera()


func _fit_camera() -> void:
	if _spec == null:
		return
	_update_focus()
	_dist = clampf(_spec.length_m * 1.35, 12.0, 1600.0)
	_update_camera()
	_status.text = "Камера вписана: %.0f м" % _dist


## Кнопка «Снимок»: PNG рядом с пользовательскими данными Godot.
func _save_screenshot() -> void:
	var stamp := Time.get_datetime_string_from_system().replace(":", "-")
	var dir := "user://screenshots"
	DirAccess.make_dir_recursive_absolute(dir)
	var path := "%s/boat_%s.png" % [dir, stamp]
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	var error := image.save_png(path)
	if error != OK:
		push_error("BoatEditor: не удалось сохранить снимок (%d)" % error)
		_status.text = "Снимок не записался (%d)" % error
	else:
		_status.text = "Снимок: %s" % ProjectSettings.globalize_path(path)


func _apply_visibility() -> void:
	for key in ["hull", "deck", "tower", "details", "interior"]:
		var node: Node3D = _parts.get(key, null)
		var check: CheckBox = _toggles.get(key, null)
		if node != null and check != null:
			node.visible = check.button_pressed


func _apply_edges() -> void:
	var check: CheckBox = _toggles.get("wire", null)
	var edges: Node3D = _parts.get("edges", null)
	if edges != null and check != null:
		edges.visible = check.button_pressed


func _refresh_metrics() -> void:
	if _spec == null or _metrics == null:
		return
	var m := HullBuilder.metrics(_spec)
	var tower_h := float(HullBuilder.tower_of(_spec).get("height_m", 0.0))
	var fits := bool(_layout.get("fits", true))
	var lines := [
		"%s" % _spec.display_name,
		"длина %.1f м, ширина %.1f м" % [_spec.length_m, _spec.beam_m],
		"корпус %.1f м + рубка %.1f м" % [_spec.height_m, tower_h],
		"габарит по высоте %.1f м" % (_spec.height_m + tower_h),
		"ярусов %d, высота яруса %.1f м" % [int(_layout.get("levels", 1)),
			float(_layout.get("storey_h", 0.0))],
		"водоизмещение %.0f т" % float(m["displacement_t"]),
		"запас плавучести %.0f т" % float(m["reserve_t"]),
		"нужен балласт %.0f м³" % float(m["neutral_m3"]),
		"цистерны %.0f м³ — %s" % [float(m["tanks_m3"]), "запас есть" if bool(m["tanks_ok"]) else "МАЛО"],
		"отсеки: %d, %.0f м³, экипаж %d" % [int(m["comps"]), float(m["comp_volume_m3"]), int(m["crew"])],
		"длина отсеков %.1f из %.1f м — %s" % [float(_layout.get("used_m", m["comp_length_m"])),
			float(_layout.get("capacity_m", _spec.length_m * 0.88)),
			"влезают" if fits else "НЕ ВЛЕЗАЮТ"],
		"шпангоутов %d, ~%d тр." % [_station_count(), int(m["triangles"])],
	]
	if not fits:
		var problems: Array = _layout.get("lines", [])
		for i in mini(2, problems.size()):
			lines.append(str(problems[i]))
	_metrics.text = "\n".join(lines)
	_metrics.add_theme_color_override("font_color",
		Color(0.76, 0.94, 0.80) if fits and bool(m["tanks_ok"]) else Color(1.0, 0.62, 0.48))


func _update_camera() -> void:
	if _camera == null:
		return
	var yaw := deg_to_rad(_yaw)
	var pitch := deg_to_rad(_pitch)
	var offset := Vector3(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch)) * _dist
	_camera.global_position = _focus + offset
	_camera.look_at(_focus, Vector3.UP)
	# Панели слева и справа съедают кадр: сдвигаем оптическую ось, чтобы лодка
	# стояла в середине свободного окна, а не под инспектором.
	_camera.h_offset = clampf(_dist * 0.06, 0.5, 16.0)


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		_on_hotkey(event as InputEventKey)
		return
	if event is InputEventMouseButton:
		var button := event as InputEventMouseButton
		if button.button_index == MOUSE_BUTTON_LEFT:
			if button.pressed and _try_grab_handle(button.position):
				return
			if not button.pressed and not _handle_drag.is_empty():
				_handle_drag = ""
				_status.text = "Размеры: %.1f x %.1f x %.1f м" % [
					_spec.length_m, _spec.beam_m, _spec.height_m]
				return
			_dragging = button.pressed
		elif button.button_index == MOUSE_BUTTON_WHEEL_UP and button.pressed:
			_dist = clampf(_dist * 0.88, 4.0, 1500.0)
			_update_camera()
		elif button.button_index == MOUSE_BUTTON_WHEEL_DOWN and button.pressed:
			_dist = clampf(_dist * 1.14, 4.0, 1500.0)
			_update_camera()
	elif event is InputEventMouseMotion and not _handle_drag.is_empty():
		_drag_handle((event as InputEventMouseMotion).position)
	elif event is InputEventMouseMotion and _dragging:
		var motion := event as InputEventMouseMotion
		if motion.button_mask & MOUSE_BUTTON_MASK_MIDDLE:
			var right := _camera.global_transform.basis.x
			var up := _camera.global_transform.basis.y
			_focus -= (right * motion.relative.x - up * motion.relative.y) * _dist * 0.0016
		else:
			_yaw -= motion.relative.x * 0.4
			_pitch = clampf(_pitch + motion.relative.y * 0.3, 2.0, 86.0)
		_update_camera()


## Попадание по точке правки: ближайшая в радиусе 22 px. Возвращает true,
## если клик «съеден» хэндлом и камеру вращать не надо.
func _try_grab_handle(pos: Vector2) -> bool:
	if not _show_handles or _handles.is_empty() or _camera == null:
		return false
	var best := ""
	var best_dist := 22.0
	for key: String in _handles:
		var marker: MeshInstance3D = _handles[key]
		if marker == null or not is_instance_valid(marker):
			continue
		var screen := _camera.unproject_position(marker.global_position)
		var d := screen.distance_to(pos)
		if d < best_dist:
			best_dist = d
			best = key
	if best.is_empty():
		return false
	_handle_drag = best
	_handle_origin = pos
	_handle_value = _handle_value_of(best)
	match best:
		"length_minus":
			_handle_axis = Vector3(0.0, 0.0, -1.0)
		"length_plus":
			_handle_axis = Vector3(0.0, 0.0, 1.0)
		"height_plus":
			_handle_axis = Vector3.UP
		"height_minus":
			_handle_axis = Vector3.DOWN
		"beam_plus":
			_handle_axis = Vector3.RIGHT
	return true


func _handle_value_of(key: String) -> float:
	var hull: Dictionary = _data.get("hull", {})
	match key:
		"length_minus", "length_plus":
			return float(hull.get("length_m", 50.0))
		"height_plus", "height_minus":
			return float(hull.get("height_m", 6.0))
		"beam_plus":
			return float(hull.get("beam_m", 6.0))
	return 0.0


## Тянем точку в экранной проекции её оси: сдвиг на метр по оси = метр размера.
func _drag_handle(pos: Vector2) -> void:
	var marker: MeshInstance3D = _handles.get(_handle_drag, null)
	if marker == null or not is_instance_valid(marker) or _camera == null:
		return
	var a := _camera.unproject_position(marker.global_position)
	var b := _camera.unproject_position(marker.global_position + _handle_axis)
	var axis_px := b - a
	var px_per_m := axis_px.length()
	if px_per_m < 0.02:
		return
	var dm := (pos - _handle_origin).dot(axis_px / px_per_m)
	var key := ""
	match _handle_drag:
		"length_minus", "length_plus":
			key = "length_m"
		"height_plus", "height_minus":
			key = "height_m"
		"beam_plus":
			key = "beam_m"
	if key.is_empty():
		return
	var spin: SpinBox = _size_spins.get(key, null)
	var value := _handle_value + 2.0 * dm
	if spin != null:
		value = clampf(value, spin.min_value, spin.max_value)
	(_data["hull"] as Dictionary)[key] = value
	if spin != null:
		spin.set_value_no_signal(value)
	_apply()
	var caption: String = {"length_m": "длина", "beam_m": "ширина", "height_m": "высота"}.get(key, key)
	_status.text = "%s: %.1f м — тяните точку" % [caption, value]


## Горячие клавиши без модификаторов: в поле ввода буква — это текст, не команда.
func _on_hotkey(key: InputEventKey) -> void:
	if key.ctrl_pressed or key.alt_pressed or key.meta_pressed:
		return
	if get_viewport().gui_get_focus_owner() is LineEdit:
		return
	match key.keycode:
		KEY_X:
			_set_cutaway(not _cutaway)
		KEY_I:
			_toggle_layer("interior")
		KEY_F:
			_fit_camera()
		_:
			return
	get_viewport().set_input_as_handled()


func _process(_delta: float) -> void:
	if _screenshot_path.is_empty() or _capturing:
		return
	_frames += 1
	# Снимок инспектора снизу: панель успевает посчитать высоту к третьему кадру.
	if _want_scroll_bottom and _scroll != null and _frames >= 3:
		_scroll.scroll_vertical = int(_scroll.get_v_scroll_bar().max_value)
		if _frames >= 8:
			_want_scroll_bottom = false
	if _frames >= _shot_frame:
		_capture()


func _capture() -> void:
	_capturing = true
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	var error := image.save_png(_screenshot_path)
	if error != OK:
		push_error("BoatEditor: не удалось сохранить снимок (%d)" % error)
	else:
		print("Снимок редактора: %s (%dx%d)" % [_screenshot_path, image.get_width(), image.get_height()])
	get_tree().quit(0 if error == OK else 1)
