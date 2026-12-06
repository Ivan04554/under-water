class_name HullBuilder
extends RefCounted
## Сборка внешнего вида лодки по «чертежу» из спеки (ключ geometry в JSON).
##
## Корпус — не примитив, а лофт по шпангоутам (stations): так получается силуэт
## в духе Silent Hunter 3 (тонкий нос, палуба-надстройка, цилиндрическая середина,
## сужающаяся корма). Чертеж лежит рядом с ТТХ, поэтому лодка целиком — данные.
##
## Оси модели: +X правый борт, +Y вверх, -Z нос. 1 unit = 1 м.
## Станции нормированы: t — вдоль корпуса 0(нос)..1(корма), w/h — доли
## полуширины/полувысоты, y — сдвиг сечения в долях полувысоты.

const RING_SEGMENTS := 14
## Показатель суперэллипса сечения: 2 — эллипс («сигара» XX века), 4…6 —
## почти прямоугольник со скруглёнными скулами, как у лодок 1890-х — 1910-х.
## Лодки той эпохи несли плоскую палубу, вертикальные борта и плоское днище.
const DEFAULT_RING_POWER := 2.0

## Обводы по умолчанию: средняя лодка вроде VIIB (нос острее кормы, палуба с седловатостью).
const DEFAULT_STATIONS: Array[Dictionary] = [
	{"t": 0.000, "w": 0.08, "h": 0.10, "y": 0.10},
	{"t": 0.030, "w": 0.32, "h": 0.36, "y": 0.05},
	{"t": 0.080, "w": 0.60, "h": 0.64, "y": 0.01},
	{"t": 0.150, "w": 0.83, "h": 0.87, "y": 0.00},
	{"t": 0.250, "w": 0.96, "h": 0.98, "y": 0.00},
	{"t": 0.400, "w": 1.00, "h": 1.00, "y": 0.00},
	{"t": 0.600, "w": 1.00, "h": 1.00, "y": 0.00},
	{"t": 0.750, "w": 0.97, "h": 0.98, "y": 0.00},
	{"t": 0.850, "w": 0.82, "h": 0.86, "y": 0.02},
	{"t": 0.920, "w": 0.55, "h": 0.60, "y": 0.06},
	{"t": 0.970, "w": 0.28, "h": 0.34, "y": 0.11},
	{"t": 1.000, "w": 0.12, "h": 0.16, "y": 0.15},
]

const DEFAULT_DECK := {"t0": 0.13, "t1": 0.92, "width": 0.90, "height": 0.62, "lift": 0.03}
const DEFAULT_TOWER := {"t": 0.42, "length_m": 8.6, "width_m": 2.9, "height_m": 3.4}
const DEFAULT_FITTINGS := {
	"saddle_tanks": true,
	"deck_gun_t": 0.28,
	"aa_gun_t": 0.52,
	"periscopes": 2,
	"net_cutter": true,
	"railings": true,
	"wire": true,
}


## Собирает модель и возвращает части, которые оживают от команд (винт, рули).
## materials можно передать свой (редактор переключает на них режим каркаса).
## options.cutaway = true — разрез: левый борт и палуба сняты, интерьер виден сразу.
static func build(parent: Node3D, spec: SubmarineSpec, materials := {}, options := {}) -> Dictionary:
	var mat: Dictionary = materials if not materials.is_empty() else make_materials()
	var cut := bool(options.get("cutaway", false))
	var st := Stations.new(spec)
	var half_len := spec.length_m * 0.5
	var half_beam := spec.beam_m * 0.5
	var half_h := spec.height_m * 0.5
	var power := ring_power_of(spec)

	var hull_root := _node(parent, "Hull")
	_build_hull(hull_root, st, half_len, half_beam, half_h, mat, cut, power)

	var deck_cfg := deck_of(spec)
	var deck_root := _node(parent, "Deck")
	var deck_top := _build_deck(deck_root, st, deck_cfg, half_len, half_beam, half_h, mat, cut)

	var tower_cfg := tower_of(spec)
	var tower_root := _node(parent, "Tower")
	var tower_top := _build_tower(tower_root, tower_cfg, half_len, deck_top, mat)

	var details := _node(parent, "Details")
	_build_fittings(details, st, fittings_of(spec), tower_cfg, half_len, half_beam, half_h, deck_top, mat, cut)

	var interior := _node(parent, "Interior")
	_build_interior(interior, spec, half_len, half_beam, half_h, deck_top, tower_cfg, mat, cut)
	interior.visible = cut

	var moving := _build_running_gear(parent, spec, half_len, half_beam, half_h, mat)
	return {
		"hull": hull_root,
		"deck": deck_root,
		"tower": tower_root,
		"details": details,
		"interior": interior,
		"propeller": moving.get("propeller"),
		"planes": moving.get("planes"),
		"rudder": moving.get("rudder"),
		"tower_top": tower_top,
	}


## Палитра: выцветшая корабельная краска, палуба, латунь, интерьер.
static func make_materials() -> Dictionary:
	return {
		"hull": _mat(Color(0.42, 0.45, 0.47), 0.82, 0.18, true),
		"hull_dark": _mat(Color(0.24, 0.26, 0.28), 0.86, 0.12),
		"deck": _mat(Color(0.50, 0.49, 0.44), 0.92, 0.05),
		"deck_dark": _mat(Color(0.32, 0.32, 0.29), 0.94, 0.04),
		"rust": _mat(Color(0.46, 0.28, 0.17), 0.95, 0.03),
		"brass": _mat(Color(0.62, 0.48, 0.19), 0.45, 0.65),
		"interior": _mat(Color(0.36, 0.40, 0.34), 0.90, 0.02),
		"interior_dark": _mat(Color(0.22, 0.21, 0.18), 0.92, 0.02),
	}


static func _mat(color: Color, roughness: float, metallic: float, two_sided := false) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = color
	material.roughness = roughness
	material.metallic = metallic
	if two_sided:
		# Лофт собран вручную: не зависим от порядка обхода треугольников.
		material.cull_mode = BaseMaterial3D.CULL_DISABLED
	return material


static func _node(parent: Node3D, name: String) -> Node3D:
	var node := Node3D.new()
	node.name = name
	parent.add_child(node)
	return node


# --- Чертеж ---

static func stations_of(spec: SubmarineSpec) -> Array:
	var geo: Variant = spec.geometry.get("stations", null)
	if geo is Array and (geo as Array).size() >= 2:
		var out: Array = []
		for raw: Variant in geo:
			if raw is Dictionary:
				out.append({
					"t": clampf(float(raw.get("t", 0.0)), 0.0, 1.0),
					"w": maxf(0.02, float(raw.get("w", 1.0))),
					"h": maxf(0.02, float(raw.get("h", 1.0))),
					"y": clampf(float(raw.get("y", 0.0)), -0.5, 0.5),
				})
		out.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return float(a["t"]) < float(b["t"]))
		return out
	return DEFAULT_STATIONS.duplicate(true)


static func deck_of(spec: SubmarineSpec) -> Dictionary:
	return _merged(DEFAULT_DECK, spec.geometry.get("deck", {}))


static func tower_of(spec: SubmarineSpec) -> Dictionary:
	return _merged(DEFAULT_TOWER, spec.geometry.get("tower", {}))


static func fittings_of(spec: SubmarineSpec) -> Dictionary:
	return _merged(DEFAULT_FITTINGS, spec.geometry.get("fittings", {}))


## Форма шпангоута: 2 — эллипс (сигара), 4…6 — обводы лодок 1890-х — 1910-х
## с плоской палубой, вертикальными бортами и плоским днищем.
static func ring_power_of(spec: SubmarineSpec) -> float:
	return clampf(float(spec.geometry.get("ring_power", DEFAULT_RING_POWER)), 2.0, 8.0)


static func _merged(base: Dictionary, over: Variant) -> Dictionary:
	var out := base.duplicate(true)
	if over is Dictionary:
		for key: Variant in over:
			out[key] = over[key]
	return out


## Выборка сечения по t с линейной интерполяцией между станциями.
class Stations:
	var list: Array = []

	func _init(spec: SubmarineSpec) -> void:
		list = HullBuilder.stations_of(spec)

	## Возвращает (w, h, y) в долях полуширины/полувысоты.
	func at(t: float) -> Vector3:
		return HullBuilder.section_at(list, t)

	func top_y(t: float, half_h: float) -> float:
		var s := at(t)
		return (s.y + s.z) * half_h

	func weight(t: float) -> float:
		var s := at(t)
		return s.x * s.y


static func section_at(stations: Array, t: float) -> Vector3:
	var tt := clampf(t, 0.0, 1.0)
	var prev: Dictionary = stations[0]
	if tt <= float(prev["t"]):
		return Vector3(float(prev["w"]), float(prev["h"]), float(prev["y"]))
	for i in range(1, stations.size()):
		var cur: Dictionary = stations[i]
		var t1 := float(cur["t"])
		if tt <= t1:
			var t0 := float(prev["t"])
			var u := (tt - t0) / maxf(1e-5, t1 - t0)
			return Vector3(
				lerpf(float(prev["w"]), float(cur["w"]), u),
				lerpf(float(prev["h"]), float(cur["h"]), u),
				lerpf(float(prev["y"]), float(cur["y"]), u))
		prev = cur
	return Vector3(float(prev["w"]), float(prev["h"]), float(prev["y"]))


## Вес сечения для физики: относительная площадь шпангоута (объём среза).
static func section_weight(spec: SubmarineSpec, t: float) -> float:
	var s := section_at(stations_of(spec), t)
	return maxf(0.02, s.x * s.y)


# --- Корпус: лофт по шпангоутам ---

static func _build_hull(root: Node3D, st: Stations, half_len: float, half_beam: float, half_h: float,
		mat: Dictionary, cut := false, power := DEFAULT_RING_POWER) -> void:
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var rings: Array[PackedVector3Array] = []
	for s: Dictionary in st.list:
		rings.append(_hull_ring(s, half_len, half_beam, half_h, cut, power))
	for i in rings.size() - 1:
		var a := rings[i]
		var b := rings[i + 1]
		var axis := _ring_axis(a, b)
		var count := a.size()
		# В разрезе дуга не замкнута: последняя точка не соединяется с первой.
		var segs := count if not cut else count - 1
		for j in segs:
			var k := (j + 1) % count
			_tri(tool, a[j], a[k], b[k], axis)
			_tri(tool, a[j], b[k], b[j], axis)
	_cap_ring(tool, rings[0], -1.0)
	_cap_ring(tool, rings[rings.size() - 1], 1.0)
	tool.index()
	var mesh := tool.commit()
	var instance := MeshInstance3D.new()
	instance.name = "Shell"
	instance.mesh = mesh
	instance.material_override = mat["hull"]
	root.add_child(instance)


static func _hull_ring(s: Dictionary, half_len: float, half_beam: float, half_h: float,
		cut := false, power := DEFAULT_RING_POWER) -> PackedVector3Array:
	var t := float(s["t"])
	var w := float(s["w"])
	var h := float(s["h"])
	var y := float(s["y"])
	var z := (t - 0.5) * 2.0 * half_len
	# Суперэллипс: при power=2 это обычный эллипс, при 4…6 — плоские палуба,
	# днище и борта со скруглёнными скулами (обводы лодок до Первой мировой).
	var exponent := 2.0 / clampf(power, 2.0, 8.0)
	var points := PackedVector3Array()
	var _point := func(angle: float) -> Vector3:
		var c := cos(angle)
		var sn := sin(angle)
		return Vector3(
			signf(c) * pow(absf(c), exponent) * half_beam * w,
			(y + signf(sn) * pow(absf(sn), exponent) * h) * half_h,
			z)
	if cut:
		# Дуга от днища (-90°) через правый борт (0°) к верху (+90°): левый борт снят.
		var arc := RING_SEGMENTS / 2 + 1
		for j in arc:
			var angle := -PI * 0.5 + PI * float(j) / float(arc - 1)
			points.append(_point.call(angle))
		return points
	for j in RING_SEGMENTS:
		points.append(_point.call(TAU * float(j) / float(RING_SEGMENTS)))
	return points


static func _ring_axis(a: PackedVector3Array, b: PackedVector3Array) -> Vector3:
	var center := Vector3.ZERO
	for p: Vector3 in a:
		center += p
	for p: Vector3 in b:
		center += p
	return center / float(a.size() + b.size())


static func _cap_ring(tool: SurfaceTool, ring: PackedVector3Array, outward: float) -> void:
	var center := Vector3.ZERO
	for p: Vector3 in ring:
		center += p
	center /= float(ring.size())
	var axis := center - Vector3(0.0, 0.0, outward * 1e-3)
	for j in ring.size():
		_tri(tool, center, ring[j], ring[(j + 1) % ring.size()], axis)


## Треугольник с плоской нормалью, направленной наружу от оси.
## Обход не важен: материал корпуса двусторонний, нормаль считается явно.
static func _tri(tool: SurfaceTool, p0: Vector3, p1: Vector3, p2: Vector3, axis: Vector3) -> void:
	var normal := (p1 - p0).cross(p2 - p0)
	if normal.length_squared() < 1e-10:
		return
	normal = normal.normalized()
	var centroid := (p0 + p1 + p2) / 3.0
	if normal.dot(centroid - axis) < 0.0:
		normal = -normal
	for p: Vector3 in [p0, p1, p2]:
		tool.set_normal(normal)
		tool.add_vertex(p)

# --- Палуба-надстройка (casing) ---

static func _build_deck(root: Node3D, st: Stations, cfg: Dictionary, half_len: float,
		half_beam: float, half_h: float, mat: Dictionary, cut := false) -> float:
	var t0 := float(cfg["t0"])
	var t1 := float(cfg["t1"])
	var height := float(cfg["height"])
	var lift := float(cfg["lift"])
	var width := float(cfg["width"])
	var segs := 10
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var rings: Array[PackedVector3Array] = []
	for i in segs + 1:
		var u := float(i) / float(segs)
		rings.append(_deck_ring(st, lerpf(t0, t1, u), u, width, height, lift, half_len, half_beam, half_h, cut))
	for i in segs:
		var a := rings[i]
		var b := rings[i + 1]
		var axis := _ring_axis(a, b)
		for j in 4:
			var k := (j + 1) % 4
			_tri(tool, a[j], a[k], b[k], axis)
			_tri(tool, a[j], b[k], b[j], axis)
	_close_quad(tool, rings[0], -1.0)
	_close_quad(tool, rings[rings.size() - 1], 1.0)
	tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "Casing"
	instance.mesh = tool.commit()
	instance.material_override = mat["deck"]
	root.add_child(instance)

	var mid_t := (t0 + t1) * 0.5
	var top := st.top_y(mid_t, half_h) + lift
	# Настил по верху палубы: тёмная дорожка, по ней ходят вахтенные.
	# В разрезе остаётся только правый борт, иначе доска висит над пустотой.
	var walk_w := half_beam * width * 0.42
	var walk_x := 0.0
	if cut:
		walk_w *= 0.5
		walk_x = walk_w * 0.5
	_box(root, Vector3(walk_w, 0.05, (t1 - t0) * 2.0 * half_len * 0.86),
		Vector3(walk_x, top + 0.01, (mid_t - 0.5) * 2.0 * half_len), mat["deck_dark"])
	return top


static func _deck_ring(st: Stations, t: float, u: float, width: float, height: float,
		lift: float, half_len: float, half_beam: float, half_h: float,
		cut := false) -> PackedVector3Array:
	var taper := 1.0 - 0.42 * pow(absf(2.0 * u - 1.0), 2.0)
	var section := st.at(t)
	var half_w := half_beam * width * taper
	var y_top := (section.z + section.y) * half_h + lift
	# Низ надстройки уходит в корпус: на кромке палубы повторяем обвод шпангоута,
	# иначе на концах надстройка висит в воздухе над сужающимся корпусом.
	var y_shell := y_top - height
	if section.x > 0.02 and half_w > 0.01:
		var ratio := clampf(half_w / (half_beam * section.x), 0.0, 1.0)
		var y_edge := (section.z + section.y * sqrt(maxf(0.0, 1.0 - ratio * ratio))) * half_h
		y_shell = minf(y_shell, y_edge - 0.02)
	var z := (t - 0.5) * 2.0 * half_len
	if cut:
		# Половина палубы: от диаметрали к правому борту (сечение надстройки видно).
		return PackedVector3Array([
			Vector3(0.0, y_shell, z),
			Vector3(half_w, y_shell, z),
			Vector3(half_w, y_top, z),
			Vector3(0.0, y_top, z),
		])
	return PackedVector3Array([
		Vector3(-half_w, y_shell, z),
		Vector3(half_w, y_shell, z),
		Vector3(half_w, y_top, z),
		Vector3(-half_w, y_top, z),
	])


static func _close_quad(tool: SurfaceTool, ring: PackedVector3Array, outward: float) -> void:
	var center := Vector3.ZERO
	for p: Vector3 in ring:
		center += p
	center /= float(ring.size())
	var axis := center - Vector3(0.0, 0.0, outward * 1e-3)
	for j in ring.size():
		_tri(tool, center, ring[j], ring[(j + 1) % ring.size()], axis)



# --- Рубка (conning tower) с ходовым мостиком ---

static func _build_tower(root: Node3D, cfg: Dictionary, half_len: float, deck_top: float,
		mat: Dictionary) -> float:
	var t := float(cfg["t"])
	var z := (t - 0.5) * 2.0 * half_len
	var length := maxf(2.0, float(cfg["length_m"]))
	var width := maxf(1.2, float(cfg["width_m"]))
	var height := maxf(1.0, float(cfg["height_m"]))
	var base_y := deck_top - 0.3

	# Корпус рубки сужается кверху, поэтому два блока.
	_box(root, Vector3(width, height * 0.62, length), Vector3(0.0, base_y + height * 0.31, z), mat["hull"])
	_box(root, Vector3(width * 0.86, height * 0.42, length * 0.88),
		Vector3(0.0, base_y + height * 0.74, z - length * 0.04), mat["hull"])

	# Ходовой мостик: площадка с ограждением — главный силуэт SH3.
	var platform_y := base_y + height
	var plat_half_w := width * 0.62
	var plat_half_l := length * 0.42
	_box(root, Vector3(plat_half_w * 2.0 + 0.4, 0.26, plat_half_l * 2.0),
		Vector3(0.0, platform_y + 0.13, z - length * 0.06), mat["deck_dark"])
	_railing(root, plat_half_w, plat_half_l, platform_y + 0.26, z - length * 0.06, mat["brass"])
	# Задняя площадка (wintergarten) под зенитку.
	_box(root, Vector3(width * 0.9, 0.2, length * 0.34),
		Vector3(0.0, platform_y - height * 0.22, z + length * 0.52), mat["deck_dark"])

	# Перископы и антенна.
	for i in 2:
		var px := -0.35 + 0.7 * float(i)
		_cyl(root, 0.10, 2.2, Vector3(px, platform_y + 1.1, z - length * 0.20), mat["brass"])
	_rod(root, Vector3(0.0, platform_y + 0.2, z + length * 0.30),
		Vector3(0.0, platform_y + 3.0, z + length * 0.24), 0.035, mat["brass"])

	# Волнолом перед мостиком.
	_box(root, Vector3(width * 0.9, 0.5, 0.12), Vector3(0.0, platform_y + 0.25, z - length * 0.52), mat["hull_dark"])
	return platform_y


static func _railing(root: Node3D, half_w: float, half_l: float, y: float, z_center: float,
		mat: Material) -> void:
	var h := 0.95
	var corners := [
		Vector3(-half_w, y, z_center - half_l), Vector3(half_w, y, z_center - half_l),
		Vector3(half_w, y, z_center + half_l), Vector3(-half_w, y, z_center + half_l),
	]
	for i in 4:
		var a: Vector3 = corners[i]
		var b: Vector3 = corners[(i + 1) % 4]
		_rod(root, a, a + Vector3.UP * h, 0.04, mat)
		_rod(root, a + Vector3.UP * h, b + Vector3.UP * h, 0.035, mat)
		_rod(root, a + Vector3.UP * (h * 0.5), b + Vector3.UP * (h * 0.5), 0.03, mat)


# --- Примитивы ---

static func _box(parent: Node3D, size: Vector3, position: Vector3, material: Material,
		rotation_deg := Vector3.ZERO) -> MeshInstance3D:
	var mesh := BoxMesh.new()
	mesh.size = size
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.position = position
	instance.rotation_degrees = rotation_deg
	instance.material_override = material
	parent.add_child(instance)
	return instance


static func _cyl(parent: Node3D, radius: float, height: float, position: Vector3, material: Material,
		rotation_deg := Vector3.ZERO, segments := 10) -> MeshInstance3D:
	var mesh := CylinderMesh.new()
	mesh.top_radius = radius
	mesh.bottom_radius = radius
	mesh.height = height
	mesh.radial_segments = segments
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.position = position
	instance.rotation_degrees = rotation_deg
	instance.material_override = material
	parent.add_child(instance)
	return instance


## Труба (леер, антенна, ствол) между двумя точками.
static func _rod(parent: Node3D, from: Vector3, to: Vector3, radius: float,
		material: Material) -> MeshInstance3D:
	var delta := to - from
	var length := delta.length()
	if length < 1e-4:
		return null
	var mesh := CylinderMesh.new()
	mesh.top_radius = radius
	mesh.bottom_radius = radius
	mesh.height = length
	mesh.radial_segments = 6
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.position = (from + to) * 0.5
	var up := delta / length
	var ref := Vector3.RIGHT if absf(up.dot(Vector3.RIGHT)) < 0.95 else Vector3.FORWARD
	var x_axis := up.cross(ref).normalized()
	var z_axis := x_axis.cross(up).normalized()
	instance.basis = Basis(x_axis, up, z_axis)
	instance.material_override = material
	parent.add_child(instance)
	return instance


# --- Палубные детали: цистерны, орудия, сетерез, антенна ---

static func _build_fittings(root: Node3D, st: Stations, fit: Dictionary, tower: Dictionary,
		half_len: float, half_beam: float, half_h: float, deck_top: float, mat: Dictionary,
		cut := false) -> void:
	if bool(fit.get("saddle_tanks", true)):
		for side in [-1.0, 1.0]:
			# В разрезе снят левый борт — левую цистерну не ставим, иначе она
			# закрывает вид на отсеки.
			if cut and side < 0.0:
				continue
			_cyl(root, half_beam * 0.22, half_len * 0.88,
				Vector3(float(side) * half_beam * 0.95, -half_h * 0.15, 0.0),
				mat["hull"], Vector3(90.0, 0.0, 0.0), 8)

	# Палубное орудие (88 мм): тумба, щит, ствол. У лодок до 1910-х его нет.
	if bool(fit.get("deck_gun", true)):
		var gun_t := clampf(float(fit.get("deck_gun_t", 0.28)), 0.02, 0.95)
		var gz := (gun_t - 0.5) * 2.0 * half_len
		var gy := st.top_y(gun_t, half_h) + 0.03
		_box(root, Vector3(1.2, 0.22, 1.3), Vector3(0.0, gy + 0.11, gz), mat["deck_dark"])
		_cyl(root, 0.42, 0.6, Vector3(0.0, gy + 0.5, gz), mat["hull_dark"])
		_box(root, Vector3(1.7, 1.0, 0.16), Vector3(0.0, gy + 1.1, gz - 0.15), mat["hull"])
		_rod(root, Vector3(0.0, gy + 1.15, gz - 0.2), Vector3(0.0, gy + 1.75, gz - 2.7),
			0.09, mat["hull_dark"])

	# Размеры рубки нужны и зенитке, и антенному проводу.
	var tw_len := float(tower.get("length_m", 8.6))
	var tw_h := float(tower.get("height_m", 3.4))
	var tw_z := (float(tower.get("t", 0.42)) - 0.5) * 2.0 * half_len
	# Зенитка на кормовой площадке рубки (появилась к Первой мировой).
	if bool(fit.get("aa_gun", true)):
		var az := tw_z + tw_len * 0.52
		var ay := deck_top + tw_h - tw_h * 0.22 + 0.1
		_cyl(root, 0.26, 0.3, Vector3(0.0, ay + 0.15, az), mat["hull_dark"])
		_rod(root, Vector3(0.0, ay + 0.3, az), Vector3(0.0, ay + 0.95, az - 0.9),
			0.055, mat["hull_dark"])

	# Сетерез на носу.
	if bool(fit.get("net_cutter", true)):
		var bz := -half_len + 2.6
		var by := st.top_y(0.10, half_h)
		for side in [-1.0, 1.0]:
			_rod(root, Vector3(float(side) * 0.55, by - 0.6, bz + 2.6),
				Vector3(0.0, by + 2.2, bz - 0.4), 0.05, mat["hull_dark"])

	# Антенный провод: от рубки к носу и корме.
	if bool(fit.get("wire", true)):
		_rod(root, Vector3(0.0, deck_top + tw_h + 0.4, tw_z - tw_len * 0.3),
			Vector3(0.0, st.top_y(0.10, half_h) + 0.1, -half_len + 2.0), 0.02, mat["brass"])
		_rod(root, Vector3(0.0, deck_top + tw_h + 0.4, tw_z + tw_len * 0.3),
			Vector3(0.0, st.top_y(0.94, half_h) + 0.1, half_len - 2.0), 0.02, mat["brass"])
	if bool(fit.get("era_details", true)):
		_era_details(root, st, half_len, half_beam, half_h, mat, cut)


## Подробности лодок 1890-х — 1910-х: штевни, люки, грибки вентиляции,
## кнехты, якорь в клюзе, леера вдоль палубы, флагшток. Это то, чего не
## хватало «гладкой сигаре»: масштаб деталей — от габаритов самой лодки.
static func _era_details(root: Node3D, st: Stations, half_len: float, half_beam: float,
		half_h: float, mat: Dictionary, cut: bool) -> void:
	# Штевни по концам: брус от днища до верхней палубы.
	for t in [0.015, 0.985]:
		var s := st.at(t)
		var z: float = (float(t) - 0.5) * 2.0 * half_len
		var top := (s.z + s.y) * half_h
		var bottom := (s.z - s.y) * half_h
		_box(root, Vector3(0.14, maxf(0.4, top - bottom), 0.45),
			Vector3(0.0, (top + bottom) * 0.5, z), mat["hull_dark"])
	# Палубные люки (горловины с комингсом) — по ним спускались внутрь.
	for t in [0.20, 0.50, 0.74]:
		var top := st.top_y(t, half_h)
		var z: float = (float(t) - 0.5) * 2.0 * half_len
		_cyl(root, clampf(half_beam * 0.1, 0.16, 0.5), 0.14,
			Vector3(0.0, top + 0.07, z), mat["deck_dark"], Vector3.ZERO, 10)
		_cyl(root, clampf(half_beam * 0.035, 0.05, 0.16), 0.1,
			Vector3(0.0, top + 0.16, z), mat["brass"], Vector3.ZERO, 8)
	# Вентиляционные грибки и кнехты по бортам.
	for side in [-1.0, 1.0]:
		if cut and side < 0.0:
			continue
		for t in [0.34, 0.62]:
			var s := st.at(t)
			var z: float = (float(t) - 0.5) * 2.0 * half_len
			var x := float(side) * half_beam * s.x * 0.55
			var y := (s.z + s.y) * half_h
			_cyl(root, 0.12, 0.22, Vector3(x, y + 0.11, z), mat["hull_dark"], Vector3.ZERO, 8)
			_cyl(root, 0.2, 0.08, Vector3(x, y + 0.26, z), mat["hull_dark"], Vector3.ZERO, 8)
		for t in [0.16, 0.86]:
			var s := st.at(t)
			var z: float = (float(t) - 0.5) * 2.0 * half_len
			var x := float(side) * half_beam * s.x * 0.6
			var y := (s.z + s.y) * half_h + 0.18
			for i in 2:
				_cyl(root, 0.09, 0.36, Vector3(x, y, z + float(i) * 0.5 - 0.25),
					mat["deck_dark"], Vector3.ZERO, 8)
	# Якорь в носовом клюзе.
	var anchor := st.at(0.06)
	_box(root, Vector3(0.08, 0.7, 0.08),
		Vector3(half_beam * anchor.x * 0.82, anchor.z * half_h, -half_len * 0.88), mat["hull_dark"])
	_box(root, Vector3(0.1, 0.1, 0.5),
		Vector3(half_beam * anchor.x * 0.82, anchor.z * half_h - 0.3, -half_len * 0.88), mat["hull_dark"])
	# Леера на носовом и кормовом участках палубы (надстройка в середине).
	for side in [-1.0, 1.0]:
		if cut and side < 0.0:
			continue
		_rail_run(root, st, half_len, half_beam, half_h, 0.14, 0.26, side, mat["brass"])
		_rail_run(root, st, half_len, half_beam, half_h, 0.72, 0.88, side, mat["brass"])
	# Флагшток на корме.
	var stern := st.at(0.97)
	_rod(root, Vector3(0.0, stern.z * half_h, half_len * 0.94),
		Vector3(0.0, stern.z * half_h + 1.6, half_len * 0.94), 0.03, mat["brass"])


## Отрезок леера вдоль борта: стойки и две нитки по обводу.
static func _rail_run(root: Node3D, st: Stations, half_len: float, half_beam: float,
		half_h: float, t0: float, t1: float, side: float, material: Material) -> void:
	var steps := 5
	var prev_top := Vector3.ZERO
	for i in steps + 1:
		var t := lerpf(t0, t1, float(i) / float(steps))
		var s := st.at(t)
		var z: float = (float(t) - 0.5) * 2.0 * half_len
		var x := side * half_beam * s.x * 0.7
		var y := (s.z + s.y) * half_h
		var top := Vector3(x, y + 0.85, z)
		_rod(root, Vector3(x, y, z), top, 0.03, material)
		if i > 0:
			_rod(root, prev_top, top, 0.025, material)
		prev_top = top


# --- Интерьер: отсеки по данным спеки (объёмы и центры берём из физики) ---

## Сколько ярусов (палуб) влезает по высоте корпуса. Одна палуба — от 1.7 м.
static func max_deck_levels(spec: SubmarineSpec) -> int:
	var half_h := spec.height_m * 0.5
	var mid := Stations.new(spec).at(0.5)
	var inner_h := maxf(0.8, (mid.z + mid.y) * half_h - (mid.z - mid.y) * half_h - 0.3)
	return clampi(int(floor(inner_h / 1.7)), 1, 8)


## Ярусов в проекте: по самому верхнему отсеку, но не больше, чем даёт высота.
static func deck_levels(spec: SubmarineSpec) -> int:
	var wanted := 1
	for comp: Dictionary in spec.compartments:
		if str(comp.get("kind", "")) == "conning_tower":
			continue
		wanted = maxi(wanted, int(comp.get("level", 0)) + 1)
	return clampi(wanted, 1, max_deck_levels(spec))


## Ширина обвода на высоте y_frac (доля полувысоты, -1..1) для суперэллипса.
static func width_factor_at(y_frac: float, power: float) -> float:
	var p := clampf(power, 2.0, 8.0)
	var k := 1.0 - pow(absf(clampf(y_frac, -0.995, 0.995)), p)
	return pow(maxf(k, 0.0), 1.0 / p)


## Раскладка отсеков: подряд от носа по порядку списка, с проверкой обвода
## по всей длине комнаты. Ничего не ужимает молча: не влезающие отсеки
## помечаются, а решение (удалить / удлинить корпус) принимает человек.
static func interior_layout(spec: SubmarineSpec) -> Dictionary:
	var comps := spec.compartments
	var result := {
		"entries": [], "problems": [], "fits": true,
		"capacity_m": spec.length_m * 0.88, "used_m": 0.0, "overflow_m": 0.0,
		"levels": 1, "storey_h": 0.0, "max_levels": max_deck_levels(spec),
	}
	if comps.is_empty():
		return result
	var st := Stations.new(spec)
	var half_len := spec.length_m * 0.5
	var half_beam := spec.beam_m * 0.5
	var half_h := spec.height_m * 0.5
	var power := ring_power_of(spec)
	var mid := st.at(0.5)
	var inner_top := (mid.z + mid.y) * half_h
	var inner_bottom := (mid.z - mid.y) * half_h
	var levels := deck_levels(spec)
	var storey := clampf(maxf(0.8, inner_top - inner_bottom) / float(levels), 1.0, 2.6)
	var capacity := float(result["capacity_m"])
	result["levels"] = levels
	result["storey_h"] = storey
	var total_volume := 0.0
	for comp: Dictionary in comps:
		total_volume += float(comp.get("volume_m3", 0.0))
	var cursor := -capacity * 0.5
	for i in comps.size():
		var comp: Dictionary = comps[i]
		var kind := str(comp.get("kind", comp.get("id", "")))
		var length := float(comp.get("length_m", 0.0))
		if length <= 0.0:
			length = clampf(capacity * float(comp.get("volume_m3", 20.0)) / maxf(1.0, total_volume),
				1.5, capacity)
		length = clampf(length, 1.0, capacity)
		var entry := {
			"index": i, "kind": kind, "z": 0.0, "length": length, "level": 0,
			"fits": true, "in_tower": kind == "conning_tower",
			"half_w": 0.0, "floor_y": 0.0, "height": 0.0, "top_y": 0.0, "reason": "",
		}
		if bool(entry["in_tower"]):
			result["entries"].append(entry)
			continue
		var raw_level := int(comp.get("level", 0))
		var level := clampi(raw_level, 0, levels - 1)
		entry["level"] = level
		if raw_level > levels - 1:
			entry["fits"] = false
			entry["reason"] = "ярус %d не помещается: корпус держит %d" % [raw_level, levels]
			result["problems"].append(_problem(entry))
		var z0 := cursor
		var z1 := cursor + length
		cursor = z1
		entry["z"] = (z0 + z1) * 0.5
		result["used_m"] = float(result["used_m"]) + length
		if z1 > capacity * 0.5 + 1e-3:
			entry["fits"] = false
			entry["reason"] = "не влезает по длине: нужно %.1f м, свободно %.1f м" % [
				length, maxf(0.0, capacity * 0.5 - z0)]
			result["problems"].append(_problem(entry))
		# Обвод сужается к оконечностям: проверяем всю комнату, а не одну точку.
		var t0 := clampf(0.5 + z0 / (2.0 * half_len), 0.0, 1.0)
		var t1 := clampf(0.5 + z1 / (2.0 * half_len), 0.0, 1.0)
		var min_w := 1.0
		var worst_top := inner_top
		var worst_bottom := inner_bottom
		for k in 7:
			var sec := st.at(lerpf(t0, t1, float(k) / 6.0))
			min_w = minf(min_w, sec.x)
			worst_top = minf(worst_top, (sec.z + sec.y) * half_h)
			worst_bottom = maxf(worst_bottom, (sec.z - sec.y) * half_h)
		var fy := worst_bottom + 0.08 + float(level) * storey
		var top_limit := worst_top - 0.08
		var h := minf(storey - 0.06, top_limit - fy)
		entry["floor_y"] = fy
		entry["height"] = maxf(0.0, h)
		entry["top_y"] = fy + maxf(0.0, h)
		var sec_mid := st.at(clampf(0.5 + float(entry["z"]) / (2.0 * half_len), 0.0, 1.0))
		var y_frac := 0.0
		if sec_mid.y > 1e-4:
			y_frac = (fy + maxf(0.0, h) * 0.5) / half_h - sec_mid.z
			y_frac /= sec_mid.y
		var width_factor := width_factor_at(y_frac, power)
		var hw := minf(half_beam * sec_mid.x * width_factor - 0.12, half_beam * 0.78)
		entry["half_w"] = maxf(0.2, hw)
		if h < 0.7:
			entry["fits"] = false
			entry["reason"] = "не влезает по высоте: %.1f м, нужно 0.7 м" % maxf(0.0, h)
			result["problems"].append(_problem(entry))
		result["entries"].append(entry)
	var overflow := maxf(0.0, float(result["used_m"]) - capacity)
	result["overflow_m"] = overflow
	result["fits"] = overflow <= 1e-3 and (result["problems"] as Array).is_empty()
	return result


static func _problem(entry: Dictionary) -> Dictionary:
	return {
		"index": int(entry["index"]), "kind": str(entry["kind"]),
		"reason": str(entry["reason"]),
	}


## Отчёт для панели редактора: строки проблем человеческим языком.
static func interior_report(spec: SubmarineSpec) -> Dictionary:
	var layout := interior_layout(spec)
	var lines: Array[String] = []
	for problem: Dictionary in layout["problems"]:
		lines.append("%s: %s" % [CompartmentCatalog.title_of(str(problem["kind"])),
			str(problem["reason"])])
	layout["lines"] = lines
	if bool(layout["fits"]):
		layout["message"] = ""
	else:
		layout["message"] = "Отсеки не влезают: %.1f из %.1f м — удалите отсек или удлините корпус" % [
			float(layout["used_m"]), float(layout["capacity_m"])]
	return layout


static func _build_interior(root: Node3D, spec: SubmarineSpec, half_len: float,
		half_beam: float, half_h: float, deck_top: float, tower: Dictionary, mat: Dictionary,
		cut := false) -> void:
	var layout := interior_layout(spec)
	if (layout["entries"] as Array).is_empty():
		return
	var levels := int(layout["levels"])
	var storey := float(layout["storey_h"])
	var tower_hw := maxf(0.7, float(tower.get("width_m", 2.9)) * 0.5 - 0.25)
	var st := Stations.new(spec)
	var power := ring_power_of(spec)
	for level in range(1, levels):
		_deck_plate(root, st, level, storey, half_len, half_beam, half_h, power, mat, cut)
	for entry: Dictionary in layout["entries"]:
		if not bool(entry["fits"]):
			continue
		var comp: Dictionary = spec.compartments[int(entry["index"])]
		var zc := float(entry["z"])
		var hw := float(entry["half_w"])
		var fy := float(entry["floor_y"])
		var h := float(entry["height"])
		var length := float(entry["length"])
		if bool(entry["in_tower"]):
			# Боевая рубка стоит там, где нарисована сама рубка, а не по центру
			# из JSON: при изменении длины корпуса JSON-центр устаревает.
			zc = (float(tower.get("t", 0.42)) - 0.5) * 2.0 * half_len
			fy = deck_top + 0.05
			h = maxf(1.2, float(tower.get("height_m", 3.4)) - 0.35)
			hw = minf(tower_hw, half_beam * 0.85)
			length = maxf(1.5, float(tower.get("length_m", 3.0)) - 0.6)
		_room(root, zc, length, hw, fy, h, mat, cut)
		_props(root, comp, zc, length, hw, fy, h, mat)


## Палуба яруса: лист по обводу, чтобы в разрезе читались палубы.
static func _deck_plate(root: Node3D, st: Stations, level: int, storey: float,
		half_len: float, half_beam: float, half_h: float, power: float,
		mat: Dictionary, cut: bool) -> void:
	var mid := st.at(0.5)
	var bottom := (mid.z - mid.y) * half_h
	var y := bottom + 0.1 + float(level) * storey
	# Границы длины, где корпус ещё широкий: иначе лист торчит из обвода.
	var t0 := 0.5
	var t1 := 0.5
	for i in 51:
		var t := float(i) / 50.0
		if st.at(t).x < 0.55:
			continue
		t0 = minf(t0, t)
		t1 = maxf(t1, t)
	if t1 - t0 < 0.05:
		return
	var zc := (t0 + t1 - 1.0) * half_len
	var length := (t1 - t0) * 2.0 * half_len
	var sec := st.at((t0 + t1) * 0.5)
	var y_frac := (y / half_h - sec.z) / maxf(1e-4, sec.y)
	var hw := half_beam * sec.x * width_factor_at(y_frac, power) * 0.92
	var width := hw * (1.0 if cut else 2.0)
	var x := hw * 0.5 if cut else 0.0
	_box(root, Vector3(width, 0.05, length), Vector3(x, y, zc), mat["interior_dark"])


static func _room(root: Node3D, zc: float, room_len: float, inner_half_w: float,
		floor_y: float, room_h: float, mat: Dictionary, cut := false) -> void:
	_box(root, Vector3(inner_half_w * 2.0, 0.08, room_len),
		Vector3(0.0, floor_y, zc), mat["interior_dark"])
	_box(root, Vector3(inner_half_w * 2.0, 0.06, room_len),
		Vector3(0.0, floor_y + room_h, zc), mat["interior"])
	for side in [-1.0, 1.0]:
		# В разрезе левый борт отсека снят, иначе он закрывает механизмы.
		if cut and side < 0.0:
			continue
		_box(root, Vector3(0.08, room_h, room_len),
			Vector3(float(side) * inner_half_w, floor_y + room_h * 0.5, zc), mat["interior"])
	# Переборки с проходом посередине.
	var door_w := 0.9
	var panel_w := maxf(0.2, (inner_half_w * 2.0 - door_w) * 0.5)
	for side in [-1.0, 1.0]:
		var z_bulk := zc + float(side) * room_len * 0.5
		for sx in [-1.0, 1.0]:
			_box(root, Vector3(panel_w, room_h, 0.07),
				Vector3(float(sx) * (door_w * 0.5 + panel_w * 0.5), floor_y + room_h * 0.5, z_bulk),
				mat["interior_dark"])
		var lintel_h := maxf(0.12, room_h - 1.7)
		_box(root, Vector3(door_w, lintel_h, 0.07),
			Vector3(0.0, floor_y + 1.7 + lintel_h * 0.5, z_bulk), mat["interior_dark"])


static func _props(root: Node3D, comp: Dictionary, zc: float, room_len: float, hw: float,
		fy: float, room_h: float, mat: Dictionary) -> void:
	var kind := str(comp.get("kind", comp.get("id", "")))
	var floor := fy + 0.05
	var dark: Material = mat["interior_dark"]
	var light: Material = mat["interior"]
	var brass: Material = mat["brass"]
	var front := zc - room_len * 0.5
	var back := zc + room_len * 0.5
	# Мебель не должна протыкать палубы и переборки: «человеческий» масштаб
	# сжимается вместе с высотой яруса и шириной комнаты.
	var v := clampf(room_h / 2.1, 0.3, 1.0)
	var u := clampf(hw / 1.25, 0.35, 1.0)
	var bed_len := minf(1.95 * u + 0.5, room_len * 0.5)
	match kind:
		"torpedo_bow", "bow":
			# Торпедные аппараты в носовой переборке, стеллаж запасных торпед.
			var tube_r := clampf(0.27 * u, 0.09, 0.34)
			for i in 4:
				var x := -hw * 0.66 + hw * 1.32 * float(i) / 3.0
				_cyl(root, tube_r, room_len * 0.4, Vector3(x, floor + tube_r * 1.2, front + room_len * 0.3),
					dark, Vector3(90.0, 0.0, 0.0), 8)
			_box(root, Vector3(hw * 1.5, 0.22 * v, room_len * 0.24),
				Vector3(0.0, floor + 0.11 * v, back - room_len * 0.2), dark)
			for side in [-1.0, 1.0]:
				_cyl(root, tube_r * 0.5, room_len * 0.22, Vector3(float(side) * hw * 0.35,
					floor + tube_r * 0.9, back - room_len * 0.2), brass, Vector3(90.0, 0.0, 0.0), 8)
		"torpedo_stern":
			# Два кормовых аппарата и ручной привод клапанов.
			for side in [-1.0, 1.0]:
				_cyl(root, clampf(0.26 * u, 0.09, 0.32), room_len * 0.4,
					Vector3(float(side) * hw * 0.4, floor + 0.3 * v, back - room_len * 0.26),
					dark, Vector3(90.0, 0.0, 0.0), 8)
			_box(root, Vector3(hw * 1.1, 0.26 * v, room_len * 0.18),
				Vector3(0.0, floor + 0.13 * v, front + room_len * 0.2), dark)
		"torpedo_storage":
			# Стеллажи и торпеды на них.
			for i in 3:
				_box(root, Vector3(hw * 1.6, 0.06, room_len * 0.82),
					Vector3(0.0, floor + (0.25 + 0.3 * float(i)) * v, zc), dark)
			for side in [-1.0, 1.0]:
				_cyl(root, 0.13 * u, room_len * 0.46, Vector3(float(side) * hw * 0.4,
					floor + 0.38 * v, zc), brass, Vector3(90.0, 0.0, 0.0), 8)
		"control_room", "control":
			# Тумба перископа, штурманский стол, маховик, клапанная колонка.
			_cyl(root, 0.13, room_h * 0.9, Vector3(0.0, fy + room_h * 0.55, front + room_len * 0.35), brass)
			_box(root, Vector3(hw * 0.8, 0.08, room_len * 0.28),
				Vector3(-hw * 0.45, floor + 0.85 * v, zc + room_len * 0.12), light)
			for side in [-1.0, 1.0]:
				_box(root, Vector3(0.06, 0.85 * v, 0.06), Vector3(-hw * 0.45 + float(side) * hw * 0.35,
					floor + 0.42 * v, zc + room_len * 0.12), dark)
			_cyl(root, 0.38 * u, 0.07, Vector3(hw * 0.5, floor + 1.0 * v, front + room_len * 0.5),
				brass, Vector3(90.0, 0.0, 0.0))
			_box(root, Vector3(0.1, room_h * 0.55, room_len * 0.4),
				Vector3(-hw + 0.08, floor + room_h * 0.3, zc), dark)
		"conning_tower":
			# Перископы, машинный телеграф, глубомер, переговорная труба.
			for i in 2:
				_cyl(root, 0.1, room_h * 0.9, Vector3(-0.4 + 0.8 * float(i), fy + room_h * 0.5,
					zc - room_len * 0.1), brass)
			_box(root, Vector3(0.3, 0.45 * v, 0.3), Vector3(0.0, floor + 0.85 * v, zc + room_len * 0.18), light)
			_cyl(root, 0.14, 0.05, Vector3(0.0, floor + 1.12 * v, zc + room_len * 0.18),
				light, Vector3(90.0, 0.0, 0.0))
			_box(root, Vector3(hw * 0.45, 0.4 * v, 0.1), Vector3(-hw * 0.4, floor + 1.05 * v, front + 0.1), dark)
		"radio_room":
			# Передатчик, приёмник, шифровальный стол, антенный ввод.
			_box(root, Vector3(hw * 0.85, 1.1 * v, room_len * 0.32),
				Vector3(-hw * 0.35, floor + 0.55 * v, zc), dark)
			_box(root, Vector3(hw * 0.45, 0.26 * v, 0.1), Vector3(-hw * 0.35, floor + 1.1 * v,
				zc + room_len * 0.2), light)
			_rod(root, Vector3(-hw * 0.35, floor + 1.25 * v, zc + room_len * 0.2),
				Vector3(-hw * 0.35, minf(fy + room_h * 0.95, floor + 1.25 * v + 0.9), zc + room_len * 0.2),
				0.02, brass)
			_box(root, Vector3(hw * 0.42, 0.7 * v, room_len * 0.28), Vector3(hw * 0.45,
				floor + 0.35 * v, zc + room_len * 0.1), light)
		"sonar_room":
			# Гидрофонный купол, пульт, шумопеленгатор.
			_cyl(root, 0.32 * u, 0.26, Vector3(0.0, floor + 0.13 * v, zc), dark, Vector3.ZERO, 12)
			_box(root, Vector3(hw * 0.55, 0.85 * v, room_len * 0.28), Vector3(-hw * 0.4,
				floor + 0.42 * v, zc + room_len * 0.2), dark)
			_cyl(root, 0.08, 0.85 * v, Vector3(-hw * 0.2, floor + 0.9 * v, zc + room_len * 0.2),
				brass, Vector3(0.0, 0.0, 90.0))
		"captain_cabin":
			# Койка вдоль борта, откидной стол, сейф с картами.
			_berths(root, zc, room_len, hw, floor, room_h, 1, mat)
			_box(root, Vector3(hw * 0.7, 0.06, room_len * 0.26), Vector3(hw * 0.4, floor + 0.7 * v,
				zc + room_len * 0.2), dark)
			_box(root, Vector3(0.26 * u, 0.3 * v, 0.26 * u), Vector3(hw * 0.55, floor + 0.15 * v,
				zc - room_len * 0.25), dark)
		"officer_cabin":
			# Две койки вдоль борта, стол, рундуки.
			_berths(root, zc, room_len, hw, floor, room_h, 2, mat)
			_box(root, Vector3(hw * 0.55, 0.06, room_len * 0.28), Vector3(hw * 0.45, floor + 0.7 * v, zc), dark)
		"crew_berth":
			# Койки вдоль бортов в два яруса, рундуки, стол.
			_berths(root, zc, room_len, hw, floor, room_h, 6, mat)
			_box(root, Vector3(hw * 0.5, 0.06, room_len * 0.24), Vector3(0.0, floor + 0.66 * v, zc), dark)
		"galley":
			# Плита с баками и мойка.
			_box(root, Vector3(hw * 0.85, 0.7 * v, room_len * 0.36),
				Vector3(-hw * 0.4, floor + 0.35 * v, zc), dark)
			_cyl(root, 0.15 * u, 0.16, Vector3(-hw * 0.55, floor + 0.78 * v, zc - room_len * 0.1),
				brass, Vector3.ZERO, 8)
			_cyl(root, 0.11 * u, 0.13, Vector3(-hw * 0.2, floor + 0.76 * v, zc - room_len * 0.1),
				brass, Vector3.ZERO, 8)
			_box(root, Vector3(hw * 0.5, 0.16 * v, room_len * 0.26),
				Vector3(hw * 0.45, floor + 0.78 * v, zc + room_len * 0.15), light)
		"head":
			# Гальюн, умывальник, шкафчик.
			_box(root, Vector3(0.4 * u, 0.4 * v, 0.45), Vector3(-hw * 0.4, floor + 0.2 * v, zc), light)
			_box(root, Vector3(0.12, 0.45 * v, 0.45), Vector3(-hw * 0.4, floor + 0.62 * v, zc - 0.18), dark)
			_box(root, Vector3(0.45 * u, 0.08, 0.35), Vector3(hw * 0.5, floor + 0.78 * v, zc), light)
		"provision":
			# Стеллажи с провизией.
			for i in 3:
				_box(root, Vector3(hw * 1.5, 0.06, room_len * 0.76),
					Vector3(0.0, floor + (0.24 + 0.3 * float(i)) * v, zc), dark)
			for i in 2:
				_box(root, Vector3(0.3 * u, 0.24 * v, 0.36), Vector3(-hw * 0.5 + hw * float(i),
					floor + 0.45 * v, zc), light)
		"battery_room":
			# Ряды элементов вдоль бортов и вентиляционная труба.
			for side in [-1.0, 1.0]:
				for i in 4:
					var z := zc - room_len * 0.3 + room_len * 0.2 * float(i)
					_box(root, Vector3(hw * 0.45, 0.5 * v, room_len * 0.16),
						Vector3(float(side) * hw * 0.55, floor + 0.25 * v, z), dark)
			_cyl(root, 0.05, room_h * 0.7, Vector3(0.0, floor + room_h * 0.35, zc), brass)
		"engine_room", "engine":
			# Двигатели с головками и клапанная колонка.
			for side in [-1.0, 1.0]:
				_cyl(root, 0.42 * u, room_len * 0.58, Vector3(float(side) * hw * 0.4,
					floor + 0.45 * v, zc), dark, Vector3(90.0, 0.0, 0.0), 8)
				_box(root, Vector3(0.45 * u, 0.4 * v, room_len * 0.45),
					Vector3(float(side) * hw * 0.4, floor + 0.85 * v, zc), light)
				_box(root, Vector3(0.1, room_h * 0.5, room_len * 0.28),
					Vector3(hw - 0.08, floor + room_h * 0.3, front + room_len * 0.3), dark)
		"motor_room":
			# Гребные электромоторы и распределительный щит.
			for side in [-1.0, 1.0]:
				_cyl(root, 0.4 * u, room_len * 0.46, Vector3(float(side) * hw * 0.42,
					floor + 0.4 * v, zc), light, Vector3(90.0, 0.0, 0.0), 10)
			_box(root, Vector3(0.12, room_h * 0.5, room_len * 0.3),
				Vector3(-hw + 0.09, floor + room_h * 0.28, zc + room_len * 0.2), dark)
		"pump_room":
			# Трюмные помпы и компрессор высокого давления.
			for i in 2:
				_cyl(root, 0.22 * u, 0.6 * v, Vector3(-hw * 0.5 + hw * 0.9 * float(i),
					floor + 0.3 * v, zc - room_len * 0.15), dark, Vector3.ZERO, 8)
			_cyl(root, 0.26 * u, room_len * 0.24, Vector3(0.0, floor + 0.45 * v,
				zc + room_len * 0.25), light, Vector3(0.0, 0.0, 90.0), 8)
		"maneuver_room":
			# Рулевая машина и тяги к кормовым рулям.
			_cyl(root, 0.28 * u, 0.8 * v, Vector3(0.0, floor + 0.4 * v, zc), dark, Vector3.ZERO, 8)
			for side in [-1.0, 1.0]:
				_rod(root, Vector3(float(side) * 0.3, floor + 0.5 * v, zc),
					Vector3(float(side) * 0.5, floor + 0.5 * v, back + 1.2), 0.05, brass)
		"radar_room":
			# Индикатор, шкаф с блоками, планшет.
			_box(root, Vector3(hw * 0.55, 0.95 * v, room_len * 0.28), Vector3(-hw * 0.4,
				floor + 0.47 * v, zc), dark)
			_cyl(root, 0.22 * u, 0.06, Vector3(-hw * 0.4, floor + 1.0 * v, zc - room_len * 0.1),
				light, Vector3(90.0, 0.0, 0.0))
			_box(root, Vector3(hw * 0.45, 0.06, room_len * 0.24), Vector3(hw * 0.4,
				floor + 0.72 * v, zc), light)
		"workshop":
			# Верстак, станок, стеллаж инструмента.
			_box(root, Vector3(hw * 1.1, 0.72 * v, room_len * 0.38), Vector3(-hw * 0.25,
				floor + 0.36 * v, zc), dark)
			_box(root, Vector3(hw * 1.1, 0.06, room_len * 0.38), Vector3(-hw * 0.25,
				floor + 0.76 * v, zc), light)
			_box(root, Vector3(hw * 0.45, 0.85 * v, room_len * 0.24), Vector3(hw * 0.5,
				floor + 0.42 * v, zc + room_len * 0.2), dark)
		"mess_room":
			# Длинный стол со скамьями, буфет.
			_box(root, Vector3(hw * 0.9, 0.08, room_len * 0.58), Vector3(0.0, floor + 0.7 * v, zc), light)
			for side in [-1.0, 1.0]:
				_box(root, Vector3(hw * 0.28, 0.05, room_len * 0.58), Vector3(float(side) * hw * 0.72,
					floor + 0.36 * v, zc), dark)
			_box(root, Vector3(hw * 0.55, 0.8 * v, room_len * 0.18), Vector3(0.0,
				floor + 0.4 * v, zc + room_len * 0.36), dark)
		"cargo_hold", "hangar":
			# Стеллажи и крепления: трюм/ангар — объём, а не каюта.
			for side in [-1.0, 1.0]:
				_box(root, Vector3(hw * 0.28, room_h * 0.6, room_len * 0.84),
					Vector3(float(side) * hw * 0.72, floor + room_h * 0.3, zc), dark)
			_box(root, Vector3(hw * 1.2, 0.06, room_len * 0.5), Vector3(0.0, floor + 0.4 * v, zc), light)
			_rod(root, Vector3(-hw * 0.42, floor + room_h * 0.85, zc),
				Vector3(hw * 0.42, floor + room_h * 0.85, zc), 0.05, brass)
			_rod(root, Vector3(0.0, floor + room_h * 0.85, zc - room_len * 0.3),
				Vector3(0.0, floor + room_h * 0.85, zc + room_len * 0.3), 0.04, brass)
		"air_lock":
			# Шлюзовая камера.
			_cyl(root, hw * 0.5, room_len * 0.7, Vector3(0.0, floor + room_h * 0.45, zc),
				light, Vector3(90.0, 0.0, 0.0), 12)
		_:
			_box(root, Vector3(hw * 1.4, 0.4, room_len * 0.35),
				Vector3(0.0, floor + 0.2, zc), dark)


## Койки вдоль бортов: длина по комнате, два яруса при достаточной высоте.
static func _berths(root: Node3D, zc: float, room_len: float, hw: float, floor: float,
		room_h: float, count: int, mat: Dictionary) -> void:
	var u := clampf(hw / 1.25, 0.35, 1.0)
	var v := clampf(room_h / 2.1, 0.3, 1.0)
	var bed_len := minf(1.9 * v + 0.35, room_len * 0.6)
	var bed_w := clampf(0.62 * u + 0.1, 0.26, hw * 0.75)
	var tiers := 2 if room_h > 1.75 else 1
	var slots := maxi(1, int(floor(room_len / maxf(0.9, bed_len + 0.25))))
	var placed := 0
	for side in [-1.0, 1.0]:
		for slot in slots:
			for tier in tiers:
				if placed >= count:
					return
				var z := zc - room_len * 0.5 + (float(slot) + 0.5) * room_len / float(slots)
				var y := floor + 0.5 + float(tier) * 0.72 * v
				if y + 0.16 > floor + room_h - 0.04:
					continue
				var x := float(side) * (hw - bed_w * 0.5 - 0.05)
				_box(root, Vector3(bed_w, 0.1, bed_len), Vector3(x, y, z), mat["interior"])
				_box(root, Vector3(bed_w * 0.86, 0.06, bed_len * 0.26),
					Vector3(x, y + 0.05, z - bed_len * 0.28), mat["interior_dark"])
				_rod(root, Vector3(x, y - 0.02, z - bed_len * 0.46),
					Vector3(x, minf(y + 0.3, floor + room_h - 0.02), z - bed_len * 0.46),
					0.02, mat["interior_dark"])
				placed += 1


# --- Ходовые части: винт, кормовые рули, вертикальный руль ---

static func _build_running_gear(parent: Node3D, spec: SubmarineSpec, half_len: float,
		half_beam: float, half_h: float, mat: Dictionary) -> Dictionary:
	var root := _node(parent, "RunningGear")
	# Кормовое оперение и винт масштабируются от габаритов: у малой лодки
	# 16 м перья не должны быть размером с её половину.
	var plane_span := clampf(half_beam * 0.75, 0.5, 7.0)
	var plane_chord := clampf(half_len * 0.12, 0.7, 6.0)
	var plane_thick := clampf(half_beam * 0.03, 0.08, 0.4)
	# Вал и дейдвуд.
	_rod(root, Vector3(0.0, 0.0, half_len * 0.55), Vector3(0.0, 0.0, half_len + 0.15),
		clampf(half_beam * 0.03, 0.07, 0.4), mat["hull_dark"])

	var planes := Node3D.new()
	planes.name = "Planes"
	planes.position = Vector3(0.0, 0.0, spec.planes_center.z)
	root.add_child(planes)
	for side in [-1.0, 1.0]:
		_box(planes, Vector3(plane_span, plane_thick, plane_chord),
			Vector3(float(side) * (half_beam + plane_span * 0.5), 0.0, 0.0), mat["deck_dark"])

	var rudder := Node3D.new()
	rudder.name = "Rudder"
	rudder.position = Vector3(0.0, 0.0, spec.rudder_center.z + 1.0)
	root.add_child(rudder)
	_box(rudder, Vector3(clampf(half_beam * 0.06, 0.12, 0.8), half_h * 1.2,
		clampf(half_len * 0.1, 0.8, 6.0)), Vector3.ZERO, mat["deck_dark"])

	var blade_len := clampf(half_h * 0.55, 0.35, 3.4)
	var propeller := Node3D.new()
	propeller.name = "Propeller"
	propeller.position = Vector3(0.0, 0.0, half_len + 0.5)
	root.add_child(propeller)
	var hub := CylinderMesh.new()
	hub.top_radius = clampf(half_h * 0.05, 0.08, 0.34)
	hub.bottom_radius = clampf(half_h * 0.09, 0.12, 0.5)
	hub.height = clampf(half_h * 0.25, 0.3, 1.6)
	hub.radial_segments = 8
	var hub_instance := MeshInstance3D.new()
	hub_instance.mesh = hub
	hub_instance.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	hub_instance.material_override = mat["brass"]
	propeller.add_child(hub_instance)
	for i in 3:
		var pivot := Node3D.new()
		pivot.rotation_degrees = Vector3(0.0, 0.0, float(i) * 120.0)
		propeller.add_child(pivot)
		var blade := BoxMesh.new()
		blade.size = Vector3(clampf(blade_len * 0.14, 0.12, 0.5), blade_len,
			clampf(blade_len * 0.42, 0.2, 1.2))
		var blade_instance := MeshInstance3D.new()
		blade_instance.mesh = blade
		blade_instance.position = Vector3(0.0, blade_len * 0.5, 0.0)
		blade_instance.rotation_degrees = Vector3(20.0, 0.0, 0.0)
		blade_instance.material_override = mat["brass"]
		pivot.add_child(blade_instance)

	return {"propeller": propeller, "planes": planes, "rudder": rudder}


## Оценка полигонажа корпуса — для панели редактора.
static func triangle_estimate(spec: SubmarineSpec) -> int:
	var st := Stations.new(spec)
	var quads := maxi(1, st.list.size() - 1) * RING_SEGMENTS
	return quads * 2 + 2 * RING_SEGMENTS


## Каркас для режима «рёбра»: линии шпангоутов, продольные линии и контур палубы.
static func build_edges(parent: Node3D, spec: SubmarineSpec) -> MeshInstance3D:
	var st := Stations.new(spec)
	var half_len := spec.length_m * 0.5
	var half_beam := spec.beam_m * 0.5
	var half_h := spec.height_m * 0.5
	var power := ring_power_of(spec)
	var points := PackedVector3Array()
	var rings: Array[PackedVector3Array] = []
	for s: Dictionary in st.list:
		rings.append(_hull_ring(s, half_len, half_beam, half_h, false, power))
	for i in rings.size():
		var ring := rings[i]
		for j in RING_SEGMENTS:
			points.append(ring[j])
			points.append(ring[(j + 1) % RING_SEGMENTS])
		if i > 0:
			var prev := rings[i - 1]
			for j in RING_SEGMENTS:
				points.append(prev[j])
				points.append(ring[j])
	# Контур палубы по тем же t, что и в меше.
	var cfg := deck_of(spec)
	for i in 11:
		var u := float(i) / 10.0
		var ring := _deck_ring(st, lerpf(float(cfg["t0"]), float(cfg["t1"]), u), u,
			float(cfg["width"]), float(cfg["height"]), float(cfg["lift"]), half_len, half_beam, half_h)
		for j in 4:
			points.append(ring[j])
			points.append(ring[(j + 1) % 4])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = points
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_LINES, arrays)
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.albedo_color = Color(0.55, 0.86, 1.0)
	var instance := MeshInstance3D.new()
	instance.name = "Edges"
	instance.mesh = mesh
	instance.material_override = material
	parent.add_child(instance)
	return instance


## Сводка ТТХ для панели редактора: сразу видно, сходится ли проект с физикой.
static func metrics(spec: SubmarineSpec, density := 1025.0) -> Dictionary:
	var displacement := density * spec.volume_m3
	var neutral := spec.neutral_ballast_m3(density)
	var tanks := spec.total_tank_volume_m3()
	var comp_volume := CompartmentCatalog.total_volume(spec.compartments)
	var comp_length := CompartmentCatalog.total_length(spec.compartments)
	return {
		"displacement_t": displacement / 1000.0,
		"reserve_t": (displacement - spec.dry_mass_kg) / 1000.0,
		"neutral_m3": neutral,
		"tanks_m3": tanks,
		"tanks_ok": tanks >= neutral - 0.5,
		"triangles": triangle_estimate(spec),
		"comps": spec.compartments.size(),
		"comp_volume_m3": comp_volume,
		"comp_length_m": comp_length,
		# Интерьер занимает ~84 % длины корпуса: если отсеки не влезают, они налезут друг на друга.
		"comp_fits": comp_length <= spec.length_m * 0.88,
		"crew": CompartmentCatalog.total_crew(spec.compartments),
	}
