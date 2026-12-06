extends Node3D
## Точка входа прототипа: собирает мир, лодку, камеру, HUD и раздаёт команды.
##
## Служебные режимы:
##   godot --headless --fixed-fps 60 -- --autotest          проверка физики без GPU
##   godot -- --screenshot=/tmp/shot.png --shot-frame=150    снимок кадра 320x180 (после N кадров)
##   godot -- --demo=dive --cam=1 --screenshot=/tmp/s.png   показательный сценарий без рук

const SUB_SPEC_PATH := "res://data/subs/ss_kraken_1.json"

var world: SeaWorld
var sub: Submarine
var boat_camera: BoatCamera
var hud: SubHud
var orders := BoatOrders.new()

var _autotest := false
var _test_time := 0.0
var _stage := 0
var _last_log_second := -1

var _screenshot_path := ""
var _shot_frame := 150
var _frames := 0
var _demo := ""
var _cam_mode := 0


func _ready() -> void:
	_register_actions()
	var args := OS.get_cmdline_args()
	var user_args := OS.get_cmdline_user_args()
	_autotest = "--autotest" in args or "--autotest" in user_args
	for arg: String in args + user_args:
		if arg.begins_with("--screenshot="):
			_screenshot_path = arg.trim_prefix("--screenshot=")
		elif arg.begins_with("--shot-frame="):
			_shot_frame = maxi(2, int(arg.trim_prefix("--shot-frame=")))
		elif arg.begins_with("--demo="):
			_demo = arg.trim_prefix("--demo=")
		elif arg.begins_with("--cam="):
			_cam_mode = clampi(int(arg.trim_prefix("--cam=")), 0, 2)

	world = SeaWorld.new()
	world.name = "SeaWorld"
	add_child(world)

	var spec := SubmarineSpec.from_file(SUB_SPEC_PATH)
	if spec == null:
		push_error("Main: не удалось загрузить ТТХ лодки — проверь %s" % SUB_SPEC_PATH)
		return

	sub = Submarine.new()
	sub.name = "Submarine"
	sub.spec = spec
	sub.water = world.water
	sub.position = Vector3(0.0, -2.0, 0.0)
	add_child(sub)

	boat_camera = BoatCamera.new()
	boat_camera.name = "BoatCamera"
	add_child(boat_camera)
	boat_camera.set_target(sub)
	boat_camera.mode = _cam_mode
	boat_camera.current = true

	hud = SubHud.new()
	hud.name = "SubHud"
	add_child(hud)
	hud.bind(sub, orders)

	if _autotest:
		_start_autotest()
	elif not _demo.is_empty():
		_start_demo()


## Показательные сценарии для снимков и ручной проверки: лодка сама уходит под воду.
func _start_demo() -> void:
	match _demo:
		"dive":
			sub.flood_main_ballast()
			sub.autopilot.depth_enabled = true
			sub.autopilot.target_depth_m = 40.0
			sub.set_throttle(0.6)
		"breach":
			sub.flood_main_ballast()
			sub.autopilot.depth_enabled = true
			sub.autopilot.target_depth_m = 60.0
			sub.set_throttle(0.5)
			sub.damage("bow", 0.35)
			sub.set_pump(true)
		_:
			push_warning("Main: неизвестный демо-режим '%s'" % _demo)


func _physics_process(delta: float) -> void:
	if sub == null:
		return
	if _autotest:
		_update_autotest(delta)
	else:
		_handle_input(delta)
		if not _demo.is_empty():
			_log_demo(delta)
	if world != null:
		world.update_for_depth(sub.depth_m())
	if not _screenshot_path.is_empty():
		_frames += 1
		if _frames == _shot_frame:
			_capture_screenshot(_screenshot_path)


## Печать состояния раз в секунду в демо-режиме: видно, куда уходит балласт и воздух.
func _log_demo(delta: float) -> void:
	_test_time += delta
	var second := int(_test_time)
	if second == _last_log_second:
		return
	_last_log_second = second
	print("t=%3d | %5.1f м | дифф %5.1f° | %4.1f уз | балласт %3d%% | воздух %3d%% | трюм %4.1f м³ | запас %+7.1f т" % [
		second, sub.depth_m(), sub.pitch_deg(), sub.speed_knots(),
		int(round(sub.ballast.fill_fraction() * 100.0)),
		int(round(sub.ballast.air_fraction() * 100.0)),
		sub.flood.water_volume_m3(), sub.reserve_buoyancy_kg() / 1000.0])
	print("      лодка %s | камера %s | режим %d | туман %.4f" % [
		sub.global_position, boat_camera.global_position, boat_camera.mode,
		world.environment.fog_density])
	print("      приказ: %s" % orders.status_line())


func _capture_screenshot(path: String) -> void:
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	var error := image.save_png(path)
	if error != OK:
		push_error("Main: не удалось сохранить снимок в '%s' (код %d)" % [path, error])
	else:
		print("Снимок сохранён: %s (%dx%d)" % [path, image.get_width(), image.get_height()])
	get_tree().quit(0 if error == OK else 1)


# --- Ввод: приказы в духе SH3 (телеграф, руль ступенями, глубины) ---

func _handle_input(_delta: float) -> void:
	if Input.is_action_just_pressed("quit_game"):
		get_tree().quit()
	if Input.is_action_just_pressed("toggle_help"):
		hud.toggle_help()
	if Input.is_action_just_pressed("camera_toggle"):
		boat_camera.toggle_mode()

	# Телеграф: шесть положений, как на машинном телеграфе.
	for i in BoatOrders.TELEGRAPH.size():
		if Input.is_action_just_pressed(StringName("telegraph_%d" % (i + 1))):
			orders.set_telegraph(sub, i)

	# Руль: шаг 15°, «на борт» — 35°, X — прямо.
	if Input.is_action_just_pressed("rudder_left"):
		orders.rudder_step(sub, -1.0)
	if Input.is_action_just_pressed("rudder_right"):
		orders.rudder_step(sub, 1.0)
	if Input.is_action_just_pressed("rudder_midships"):
		orders.rudder_amidships(sub)

	# Ручные рули глубины: Q — на всплытие, E — на погружение.
	var plane_axis := Input.get_axis("planes_dive", "planes_surface")
	if absf(plane_axis) > 0.01:
		orders.set_planes(sub, plane_axis)
	elif absf(orders.planes) > 0.01 and orders.depth_order < 0.0:
		orders.set_planes(sub, 0.0)

	# Глубины-пресеты и крайние случаи.
	if Input.is_action_just_pressed("periscope_depth"):
		orders.order_depth(sub, 12.0, "Перископная")
	if Input.is_action_just_pressed("work_depth"):
		orders.order_depth(sub, 40.0, "Рабочая")
	if Input.is_action_just_pressed("deep_depth"):
		orders.order_depth(sub, 80.0, "Глубина 80")
	if Input.is_action_just_pressed("crash_dive"):
		orders.crash_dive(sub)
	if Input.is_action_just_pressed("blow_ballast"):
		orders.surface(sub)
	if Input.is_action_just_pressed("flood_ballast"):
		sub.flood_main_ballast()
	if Input.is_action_just_pressed("toggle_pump"):
		sub.set_pump(not sub.pump_active)
	if Input.is_action_just_pressed("test_breach"):
		sub.damage("bow", 0.35)

	orders.tick(sub)


func _register_actions() -> void:
	for i in BoatOrders.TELEGRAPH.size():
		_bind(StringName("telegraph_%d" % (i + 1)), [KEY_1 + i])
	_bind(&"rudder_left", [KEY_A])
	_bind(&"rudder_right", [KEY_D])
	_bind(&"rudder_midships", [KEY_X])
	_bind(&"planes_surface", [KEY_Q])
	_bind(&"planes_dive", [KEY_E])
	_bind(&"periscope_depth", [KEY_P])
	_bind(&"work_depth", [KEY_O])
	_bind(&"deep_depth", [KEY_L])
	_bind(&"crash_dive", [KEY_SPACE])
	_bind(&"flood_ballast", [KEY_F])
	_bind(&"blow_ballast", [KEY_G])
	_bind(&"toggle_pump", [KEY_T])
	_bind(&"test_breach", [KEY_B])
	_bind(&"camera_toggle", [KEY_V])
	_bind(&"toggle_help", [KEY_F1])
	_bind(&"quit_game", [KEY_ESCAPE])


static func _bind(action: StringName, keys: Array) -> void:
	if InputMap.has_action(action):
		InputMap.erase_action(action)
	InputMap.add_action(action)
	for key in keys:
		var event := InputEventKey.new()
		event.physical_keycode = int(key)
		InputMap.action_add_event(action, event)


# --- Самопроверка физики (headless): godot --headless --fixed-fps 60 -- --autotest ---

var _max_depth := 0.0
var _max_roll := 0.0
var _max_pitch := 0.0
var _surface_depth := 0.0
var _hold_depth := 0.0
var _final_depth := 0.0
var _buoyancy_sum := 0.0
var _buoyancy_samples := 0


func _start_autotest() -> void:
	print("=== AUTOTEST: физика лодки ===")
	print("Спека: %s (%s)" % [sub.spec.display_name, sub.spec.id])
	print("Водоизмещение %.1f т | сухая масса %.1f т | объём корпуса %.1f м³" % [
		sub.displacement_kg() / 1000.0, sub.spec.dry_mass_kg / 1000.0, sub.spec.volume_m3])
	print("Запас плавучести %.1f т | нейтральный балласт %.1f м³ | объём цистерн %.1f м³" % [
		(sub.displacement_kg() - sub.spec.dry_mass_kg) / 1000.0,
		sub.spec.neutral_ballast_m3(sub.water.density_kg_m3),
		sub.spec.total_tank_volume_m3()])
	print("Глубина разрушения %.0f м | срезов корпуса %d" % [sub.spec.crush_depth_m, sub.spec.slice_count])
	print("t,с | глубина | дифферент | ход,уз | балласт,% | воздух,% | трюм,м³ | верт.скор | запас,т")


func _update_autotest(delta: float) -> void:
	_test_time += delta
	var t := _test_time
	_max_depth = maxf(_max_depth, sub.depth_m())
	_max_roll = maxf(_max_roll, absf(sub.roll_deg()))
	_max_pitch = maxf(_max_pitch, absf(sub.pitch_deg()))
	# На успокоившейся лодке остаточная плавучесть должна быть около нуля.
	if t >= 120.0:
		_buoyancy_sum += sub.reserve_buoyancy_kg()
		_buoyancy_samples += 1

	if _stage == 0 and t >= 3.0:
		_stage = 1
		_surface_depth = sub.depth_m()
		print("-- t=3.0: главный балласт заполняется, автоглубина 30 м, тяга 55%")
		sub.flood_main_ballast()
		sub.autopilot.target_depth_m = 30.0
		sub.autopilot.depth_enabled = true
		sub.set_throttle(0.55)
	elif _stage == 1 and t >= 45.0:
		_stage = 2
		_hold_depth = sub.depth_m()
		print("-- t=45.0: пробоина в носовом отсеке (0.35 м³/с), помпа включена")
		sub.damage("bow", 0.35)
		sub.set_pump(true)
	elif _stage == 2 and t >= 60.0:
		_stage = 3
		print("-- t=60.0: аварийная продувка, автопилот выключен")
		sub.emergency_blow()
		sub.autopilot.depth_enabled = false
		sub.set_planes(0.0)
	elif _stage == 3 and t >= 110.0:
		_stage = 4
		_final_depth = sub.depth_m()
	elif _stage == 4 and t >= 140.0:
		_stage = 5
		_finish_autotest()
		return

	var second := int(t)
	if second != _last_log_second:
		_last_log_second = second
		if second % 5 == 0:
			print("t=%3d | %6.1f | %6.1f | %5.1f | %3d | %3d | %5.1f | %6.2f | %5.1f" % [
				second, sub.depth_m(), sub.pitch_deg(), sub.speed_knots(),
				int(round(sub.ballast.fill_fraction() * 100.0)),
				int(round(sub.ballast.air_fraction() * 100.0)),
				sub.flood.water_volume_m3(), sub.vertical_speed_mps(),
				sub.reserve_buoyancy_kg() / 1000.0])


func _finish_autotest() -> void:
	var position_ok := not (is_nan(sub.global_position.x) or is_nan(sub.global_position.y) or is_nan(sub.global_position.z))
	var initial_ok := absf(_surface_depth) <= 3.0
	var dived_ok := _max_depth >= 20.0
	var hold_ok := _hold_depth >= 20.0 and _hold_depth <= 45.0
	var rolled_ok := _max_roll <= 25.0
	var pitched_ok := _max_pitch <= 30.0
	var surfaced_ok := _final_depth <= 3.0
	var stable_ok := absf(sub.depth_m() - _final_depth) <= 2.5
	var mean_buoyancy := _buoyancy_sum / maxf(1.0, float(_buoyancy_samples))
	var buoyancy_ok := absf(mean_buoyancy) <= 5000.0
	print("=== ИТОГ ===")
	print("старт на поверхности %.1f м (|d| <= 3): %s" % [_surface_depth, _ok(initial_ok)])
	print("макс. глубина %.1f м (>= 20): %s" % [_max_depth, _ok(dived_ok)])
	print("удержание 30 м на t=45: %.1f м (20..45): %s" % [_hold_depth, _ok(hold_ok)])
	print("макс. крен %.1f° (<= 25): %s" % [_max_roll, _ok(rolled_ok)])
	print("макс. дифферент %.1f° (<= 30): %s" % [_max_pitch, _ok(pitched_ok)])
	print("всплытие на t=110: осадка %.1f м (<= 3): %s" % [_final_depth, _ok(surfaced_ok)])
	print("устойчивость на поверхности (t=110..140): %.1f м (|d| <= 2.5): %s" % [sub.depth_m(), _ok(stable_ok)])
	print("нейтральная плавучесть (среднее t=120..140): %.1f т (|d| <= 5): %s" % [
		mean_buoyancy / 1000.0, _ok(buoyancy_ok)])
	print("координаты без NaN: %s" % _ok(position_ok))
	print("остаток воздуха %d%%, воды в трюме %.1f м³" % [
		int(round(sub.ballast.air_fraction() * 100.0)), sub.flood.water_volume_m3()])
	var all_ok := position_ok and initial_ok and dived_ok and hold_ok and rolled_ok \
		and pitched_ok and surfaced_ok and stable_ok and buoyancy_ok
	print("РЕЗУЛЬТАТ: %s" % ("PASS" if all_ok else "FAIL"))
	get_tree().quit(0 if all_ok else 1)


static func _ok(value: bool) -> String:
	return "OK" if value else "FAIL"
