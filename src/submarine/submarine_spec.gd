class_name SubmarineSpec
extends RefCounted
## ТТХ лодки, загружаемые из JSON (data/subs/*.json).
## Спека — единственный источник истины о цифрах: код не хардкодит конкретную лодку.
## Все величины в СИ: м, кг, Н, м3, рад.

var id: StringName = &""
var display_name := ""
var role := ""

# --- Корпус ---
var length_m := 50.0
var beam_m := 6.0
var height_m := 6.0
## Осадка, м: по ней красится ватерлиния — антифоулинг, чёрный поясок.
## Если в JSON её нет, берём 0.78 высоты корпуса.
var draft_m := 4.7
var volume_m3 := 600.0
var dry_mass_kg := 550000.0
var crush_depth_m := 150.0
var slice_count := 24

# --- Гидродинамика ---
var drag_forward := 2400.0
var drag_lateral := 60000.0
var drag_vertical := 45000.0
# Демпфирование вращения: Н·м на 1 рад/с при скорости 1 м/с (растёт со скоростью хода).
var damping_pitch := 4.0e6
var damping_yaw := 6.0e6
var damping_roll := 3.0e6
var metacentric_height_m := 1.2

# --- Движитель ---
var max_thrust_n := 100000.0
var spool_time_s := 4.0
var max_reverse_fraction := 0.45
var propulsion_center := Vector3(0.0, 0.0, 24.0)

# --- Кормовые горизонтальные рули (глубина) ---
var planes_area_m2 := 6.0
var planes_max_angle_rad := 0.43
var planes_authority := 1.0
var planes_center := Vector3(0.0, 0.0, 22.0)

# --- Вертикальный руль (курс) ---
var rudder_area_m2 := 5.0
var rudder_max_angle_rad := 0.5
var rudder_authority := 1.0
var rudder_center := Vector3(0.0, 0.0, 22.0)

# --- Балласт и сжатый воздух ---
var ballast_vent_m3s := 12.0
var ballast_blow_m3s := 9.0
var trim_pump_m3s := 0.2
var air_capacity := 100.0
var air_per_m3 := 0.45
var ballast_tanks: Array[Dictionary] = []

# --- Отсеки (для модели затопления) ---
var compartments: Array[Dictionary] = []

# --- Чертёж: обводы корпуса, палуба, рубка, детали, интерьер (см. docs/BOATS.md) ---
var geometry: Dictionary = {}

# --- Автопилот (каскад глубина -> скорость -> дифферент -> рули) ---
var depth_rate_gain := 0.06
var max_climb_rate_mps := 1.0
var pitch_gain_deg := 15.0
var max_pitch_deg := 12.0
var pitch_kp := 0.16
var pitch_kd := 0.05
var heading_kp := 1.6
var heading_kd := 2.0

const _DEFAULT_SUB_PATH := "res://data/subs/ss_kraken_1.json"


static func from_file(path := _DEFAULT_SUB_PATH) -> SubmarineSpec:
	var text := FileAccess.get_file_as_string(path)
	if text.is_empty():
		push_error("SubmarineSpec: не удалось прочитать '%s' (код %d)" % [path, FileAccess.get_open_error()])
		return null
	var parsed: Variant = JSON.parse_string(text)
	if not parsed is Dictionary:
		push_error("SubmarineSpec: некорректный JSON в '%s'" % path)
		return null
	return from_dict(parsed)


static func from_dict(data: Dictionary) -> SubmarineSpec:
	var spec := SubmarineSpec.new()
	spec.id = StringName(str(data.get("id", "unknown")))
	spec.display_name = str(data.get("display_name", "Подводная лодка"))
	spec.role = str(data.get("role", ""))

	var hull := _sub(data, "hull")
	spec.length_m = _num(hull, "length_m", spec.length_m)
	spec.beam_m = _num(hull, "beam_m", spec.beam_m)
	spec.height_m = _num(hull, "height_m", spec.height_m)
	var draft := _num(hull, "draft_m", 0.0)
	spec.draft_m = draft if draft > 0.0 else spec.height_m * 0.78
	spec.volume_m3 = _num(hull, "volume_m3", spec.volume_m3)
	spec.dry_mass_kg = _num(hull, "dry_mass_kg", spec.dry_mass_kg)
	spec.crush_depth_m = _num(hull, "crush_depth_m", spec.crush_depth_m)
	spec.slice_count = maxi(6, int(_num(hull, "slices", spec.slice_count)))
	spec.geometry = _sub(data, "geometry")

	var hydro := _sub(data, "hydrodynamics")
	spec.drag_forward = _num(hydro, "drag_forward", spec.drag_forward)
	spec.drag_lateral = _num(hydro, "drag_lateral", spec.drag_lateral)
	spec.drag_vertical = _num(hydro, "drag_vertical", spec.drag_vertical)
	spec.damping_pitch = _num(hydro, "damping_pitch", spec.damping_pitch)
	spec.damping_yaw = _num(hydro, "damping_yaw", spec.damping_yaw)
	spec.damping_roll = _num(hydro, "damping_roll", spec.damping_roll)
	spec.metacentric_height_m = _num(hydro, "metacentric_height_m", spec.metacentric_height_m)

	var prop := _sub(data, "propulsion")
	spec.max_thrust_n = _num(prop, "max_thrust_n", spec.max_thrust_n)
	spec.spool_time_s = maxf(0.1, _num(prop, "spool_time_s", spec.spool_time_s))
	spec.max_reverse_fraction = _num(prop, "max_reverse_fraction", spec.max_reverse_fraction)
	spec.propulsion_center = _vec3(prop, "center", spec.propulsion_center)

	var planes := _sub(data, "planes")
	spec.planes_area_m2 = _num(planes, "area_m2", spec.planes_area_m2)
	spec.planes_max_angle_rad = deg_to_rad(_num(planes, "max_angle_deg", rad_to_deg(spec.planes_max_angle_rad)))
	spec.planes_authority = _num(planes, "authority", spec.planes_authority)
	spec.planes_center = _vec3(planes, "center", spec.planes_center)

	var rudder := _sub(data, "rudder")
	spec.rudder_area_m2 = _num(rudder, "area_m2", spec.rudder_area_m2)
	spec.rudder_max_angle_rad = deg_to_rad(_num(rudder, "max_angle_deg", rad_to_deg(spec.rudder_max_angle_rad)))
	spec.rudder_authority = _num(rudder, "authority", spec.rudder_authority)
	spec.rudder_center = _vec3(rudder, "center", spec.rudder_center)

	var ballast := _sub(data, "ballast")
	spec.ballast_vent_m3s = _num(ballast, "vent_m3s", spec.ballast_vent_m3s)
	spec.ballast_blow_m3s = _num(ballast, "blow_m3s", spec.ballast_blow_m3s)
	spec.trim_pump_m3s = _num(ballast, "trim_pump_m3s", spec.trim_pump_m3s)
	spec.air_capacity = _num(ballast, "air_capacity", spec.air_capacity)
	spec.air_per_m3 = _num(ballast, "air_per_m3", spec.air_per_m3)
	spec.ballast_tanks.clear()
	for raw: Variant in ballast.get("tanks", []):
		if raw is Dictionary:
			spec.ballast_tanks.append({
				"id": str(raw.get("id", "tank")),
				"volume_m3": _num(raw, "volume_m3", 10.0),
				"center": _vec3(raw, "center", Vector3.ZERO),
			})

	spec.compartments.clear()
	for raw: Variant in data.get("compartments", []):
		if raw is Dictionary:
			var kind := str(raw.get("kind", raw.get("id", "comp")))
			spec.compartments.append({
				"id": str(raw.get("id", kind)),
				"kind": kind,
				"name": str(raw.get("name", kind)),
				"volume_m3": _num(raw, "volume_m3", 20.0),
				"center": _vec3(raw, "center", Vector3.ZERO),
				"length_m": _num(raw, "length_m", 0.0),
				"level": int(_num(raw, "level", 0.0)),
			})

	var auto := _sub(data, "autopilot")
	spec.depth_rate_gain = _num(auto, "depth_rate_gain", spec.depth_rate_gain)
	spec.max_climb_rate_mps = _num(auto, "max_climb_rate_mps", spec.max_climb_rate_mps)
	spec.pitch_gain_deg = _num(auto, "pitch_gain_deg", spec.pitch_gain_deg)
	spec.max_pitch_deg = _num(auto, "max_pitch_deg", spec.max_pitch_deg)
	spec.pitch_kp = _num(auto, "pitch_kp", spec.pitch_kp)
	spec.pitch_kd = _num(auto, "pitch_kd", spec.pitch_kd)
	spec.heading_kp = _num(auto, "heading_kp", spec.heading_kp)
	spec.heading_kd = _num(auto, "heading_kd", spec.heading_kd)
	return spec


## Расчётная масса воды, которую надо принять, чтобы уйти с поверхности (нейтральная плавучесть).
func neutral_ballast_m3(water_density: float) -> float:
	return maxf(0.0, (water_density * volume_m3 - dry_mass_kg) / water_density)


## Суммарный объём балластных цистерн, м3.
func total_tank_volume_m3() -> float:
	var total := 0.0
	for tank: Dictionary in ballast_tanks:
		total += float(tank["volume_m3"])
	return total


static func _sub(data: Dictionary, key: String) -> Dictionary:
	var value: Variant = data.get(key, {})
	return value if value is Dictionary else {}


static func _num(data: Dictionary, key: String, fallback: float) -> float:
	var value: Variant = data.get(key, null)
	return float(value) if value is float or value is int else fallback


static func _vec3(data: Dictionary, key: String, fallback: Vector3) -> Vector3:
	var value: Variant = data.get(key, null)
	if value is Array and (value as Array).size() >= 3:
		var arr: Array = value
		return Vector3(float(arr[0]), float(arr[1]), float(arr[2]))
	return fallback
