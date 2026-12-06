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

	var hull_root := _node(parent, "Hull")
	_build_hull(hull_root, st, half_len, half_beam, half_h, mat, cut)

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
		mat: Dictionary, cut := false) -> void:
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var rings: Array[PackedVector3Array] = []
	for s: Dictionary in st.list:
		rings.append(_hull_ring(s, half_len, half_beam, half_h, cut))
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
		cut := false) -> PackedVector3Array:
	var t := float(s["t"])
	var w := float(s["w"])
	var h := float(s["h"])
	var y := float(s["y"])
	var z := (t - 0.5) * 2.0 * half_len
	var points := PackedVector3Array()
	if cut:
		# Дуга от днища (-90°) через правый борт (0°) к верху (+90°): левый борт снят.
		var arc := RING_SEGMENTS / 2 + 1
		for j in arc:
			var angle := -PI * 0.5 + PI * float(j) / float(arc - 1)
			points.append(Vector3(
				cos(angle) * half_beam * w,
				(y + sin(angle) * h) * half_h,
				z))
		return points
	for j in RING_SEGMENTS:
		var angle := TAU * float(j) / float(RING_SEGMENTS)
		points.append(Vector3(
			cos(angle) * half_beam * w,
			(y + sin(angle) * h) * half_h,
			z))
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

	# Палубное орудие (88 мм): тумба, щит, ствол.
	var gun_t := clampf(float(fit.get("deck_gun_t", 0.28)), 0.02, 0.95)
	var gz := (gun_t - 0.5) * 2.0 * half_len
	var gy := st.top_y(gun_t, half_h) + 0.03
	_box(root, Vector3(1.2, 0.22, 1.3), Vector3(0.0, gy + 0.11, gz), mat["deck_dark"])
	_cyl(root, 0.42, 0.6, Vector3(0.0, gy + 0.5, gz), mat["hull_dark"])
	_box(root, Vector3(1.7, 1.0, 0.16), Vector3(0.0, gy + 1.1, gz - 0.15), mat["hull"])
	_rod(root, Vector3(0.0, gy + 1.15, gz - 0.2), Vector3(0.0, gy + 1.75, gz - 2.7), 0.09, mat["hull_dark"])

	# Зенитка на кормовой площадке рубки.
	var tw_len := float(tower.get("length_m", 8.6))
	var tw_h := float(tower.get("height_m", 3.4))
	var tw_z := (float(tower.get("t", 0.42)) - 0.5) * 2.0 * half_len
	var az := tw_z + tw_len * 0.52
	var ay := deck_top + tw_h - tw_h * 0.22 + 0.1
	_cyl(root, 0.26, 0.3, Vector3(0.0, ay + 0.15, az), mat["hull_dark"])
	_rod(root, Vector3(0.0, ay + 0.3, az), Vector3(0.0, ay + 0.95, az - 0.9), 0.055, mat["hull_dark"])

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


# --- Интерьер: отсеки по данным спеки (объёмы и центры берём из физики) ---

static func _build_interior(root: Node3D, spec: SubmarineSpec, half_len: float,
		half_beam: float, half_h: float, deck_top: float, tower: Dictionary, mat: Dictionary,
		cut := false) -> void:
	var comps := spec.compartments
	if comps.is_empty():
		return
	var floor_y := -half_h * 0.42
	var room_h := half_h * 0.76
	var inner_len := spec.length_m * 0.84
	var total := 0.0
	for comp: Dictionary in comps:
		total += float(comp.get("volume_m3", 0.0))
	if total <= 0.0:
		return
	var tower_half_w := maxf(0.7, float(tower.get("width_m", 2.9)) * 0.5 - 0.25)
	var st := Stations.new(spec)
	for comp: Dictionary in comps:
		var length := float(comp.get("length_m", 0.0))
		if length <= 0.0:
			# Старые спеки без длины: делим интерьер пропорционально объёму.
			length = maxf(2.0, inner_len * float(comp.get("volume_m3", 20.0)) / total)
		length = clampf(length, 1.0, inner_len)
		var level := int(comp.get("level", 0))
		var fy := floor_y
		var hw := half_beam * 0.55
		var h := room_h
		if level > 0:
			# Верхний ярус живёт внутри рубки: пол на палубе, ширина по ограждению.
			fy = deck_top + 0.05
			hw = tower_half_w
		var zc := CompartmentCatalog.center_z(comp)
		zc = clampf(zc, -inner_len * 0.5 + length * 0.5, inner_len * 0.5 - length * 0.5)
		if level <= 0:
			# Обвод сужается к носу и корме: комната не должна торчать из обшивки.
			var section := st.at(clampf(0.5 + zc / (2.0 * half_len), 0.0, 1.0))
			hw = clampf(minf(hw, half_beam * section.x - 0.15), 0.2, hw)
			var hull_bottom := (section.z - section.y) * half_h
			var hull_top := (section.z + section.y) * half_h
			fy = maxf(fy, hull_bottom + 0.12)
			h = clampf(minf(room_h, hull_top - fy - 0.1), 0.6, room_h)
		_room(root, zc, length, hw, fy, h, mat, cut)
		_props(root, comp, zc, length, hw, fy, h, mat)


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
	match kind:
		"torpedo_bow", "bow":
			# Четыре аппарата в носовой переборке, стеллаж запасных торпед.
			for i in 4:
				var x := -hw * 0.66 + hw * 1.32 * float(i) / 3.0
				_cyl(root, 0.27, room_len * 0.45, Vector3(x, floor + 0.32, front + room_len * 0.3),
					dark, Vector3(90.0, 0.0, 0.0), 8)
			_box(root, Vector3(hw * 1.6, 0.26, room_len * 0.26),
				Vector3(0.0, floor + 0.13, back - room_len * 0.2), dark)
			for side in [-1.0, 1.0]:
				_cyl(root, 0.14, room_len * 0.24, Vector3(float(side) * hw * 0.35, floor + 0.3,
					back - room_len * 0.2), brass, Vector3(90.0, 0.0, 0.0), 8)
		"torpedo_stern":
			# Два кормовых аппарата и ручной привод клапанов.
			for side in [-1.0, 1.0]:
				_cyl(root, 0.26, room_len * 0.42, Vector3(float(side) * hw * 0.4, floor + 0.32,
					back - room_len * 0.26), dark, Vector3(90.0, 0.0, 0.0), 8)
			_box(root, Vector3(hw * 1.2, 0.3, room_len * 0.2),
				Vector3(0.0, floor + 0.15, front + room_len * 0.2), dark)
		"torpedo_storage":
			# Стеллажи и торпеды на них.
			for i in 3:
				_box(root, Vector3(hw * 1.7, 0.07, room_len * 0.86),
					Vector3(0.0, floor + 0.3 + 0.32 * float(i), zc), dark)
			for side in [-1.0, 1.0]:
				_cyl(root, 0.15, room_len * 0.5, Vector3(float(side) * hw * 0.4, floor + 0.42, zc),
					brass, Vector3(90.0, 0.0, 0.0), 8)
		"control_room", "control":
			# Тумба перископа, штурманский стол, маховик, клапанная колонка.
			_cyl(root, 0.15, room_h * 0.9, Vector3(0.0, fy + room_h * 0.55, front + room_len * 0.35), brass)
			_box(root, Vector3(hw * 0.85, 0.09, room_len * 0.3),
				Vector3(-hw * 0.45, floor + 0.9, zc + room_len * 0.12), light)
			for side in [-1.0, 1.0]:
				_box(root, Vector3(0.07, 0.9, 0.07), Vector3(-hw * 0.45 + float(side) * hw * 0.35,
					floor + 0.45, zc + room_len * 0.12), dark)
			_cyl(root, 0.42, 0.08, Vector3(hw * 0.5, floor + 1.1, front + room_len * 0.5),
				brass, Vector3(90.0, 0.0, 0.0))
			_box(root, Vector3(0.12, room_h * 0.55, room_len * 0.42),
				Vector3(-hw + 0.09, floor + room_h * 0.35, zc), dark)
		"conning_tower":
			# Перископы, машинный телеграф, глубомер, переговорная труба.
			for i in 2:
				_cyl(root, 0.11, room_h * 1.15, Vector3(-0.45 + 0.9 * float(i), fy + room_h * 0.45,
					zc - room_len * 0.1), brass)
			_box(root, Vector3(0.34, 0.5, 0.34), Vector3(0.0, floor + 0.95, zc + room_len * 0.18), light)
			_cyl(root, 0.16, 0.05, Vector3(0.0, floor + 1.25, zc + room_len * 0.18),
				light, Vector3(90.0, 0.0, 0.0))
			_box(root, Vector3(hw * 0.5, 0.45, 0.12), Vector3(-hw * 0.4, floor + 1.15, front + 0.1), dark)
		"radio_room":
			# Передатчик, приёмник, шифровальный стол, антенный ввод.
			_box(root, Vector3(hw * 0.9, 1.2, room_len * 0.34), Vector3(-hw * 0.35, floor + 0.6, zc), dark)
			_box(root, Vector3(hw * 0.5, 0.3, 0.12), Vector3(-hw * 0.35, floor + 1.2,
				zc + room_len * 0.2), light)
			_rod(root, Vector3(-hw * 0.35, floor + 1.35, zc + room_len * 0.2),
				Vector3(-hw * 0.35, fy + room_h * 0.9, zc + room_len * 0.2), 0.02, brass)
			_box(root, Vector3(hw * 0.45, 0.75, room_len * 0.3), Vector3(hw * 0.45, floor + 0.38,
				zc + room_len * 0.1), light)
		"sonar_room":
			# Гидрофонный купол, пульт, шумопеленгатор.
			_cyl(root, 0.36, 0.3, Vector3(0.0, floor + 0.15, zc), dark, Vector3.ZERO, 12)
			_box(root, Vector3(hw * 0.6, 0.9, room_len * 0.3), Vector3(-hw * 0.4, floor + 0.45,
				zc + room_len * 0.2), dark)
			_cyl(root, 0.09, 0.9, Vector3(-hw * 0.2, floor + 1.0, zc + room_len * 0.2),
				brass, Vector3(0.0, 0.0, 90.0))
		"captain_cabin":
			# Койка, откидной стол, сейф с картами.
			_box(root, Vector3(hw * 0.62, 0.3, room_len * 0.6), Vector3(-hw * 0.6, floor + 0.4, zc), light)
			_box(root, Vector3(hw * 0.62, 0.16, room_len * 0.6), Vector3(-hw * 0.6, floor + 0.7, zc - 0.02), dark)
			_box(root, Vector3(hw * 0.7, 0.07, room_len * 0.28), Vector3(hw * 0.4, floor + 0.75,
				zc + room_len * 0.2), dark)
			_box(root, Vector3(0.3, 0.35, 0.3), Vector3(hw * 0.55, floor + 0.2, zc - room_len * 0.25), dark)
		"officer_cabin":
			# Две койки в два яруса и общий стол.
			for i in 2:
				var z := zc - room_len * 0.22 + room_len * 0.44 * float(i)
				_box(root, Vector3(hw * 0.6, 0.22, room_len * 0.4),
					Vector3(-hw * 0.6, floor + 0.35 + 0.5 * float(i), z), light)
				_box(root, Vector3(hw * 0.6, 0.12, room_len * 0.4),
					Vector3(-hw * 0.6, floor + 0.58 + 0.5 * float(i), z), dark)
			_box(root, Vector3(hw * 0.6, 0.07, room_len * 0.3), Vector3(hw * 0.4, floor + 0.75, zc), dark)
		"crew_berth":
			# Подвесные койки вдоль борта, стол, рундуки.
			for i in 3:
				var z := zc - room_len * 0.28 + room_len * 0.28 * float(i)
				_rod(root, Vector3(-hw * 0.9, floor + 1.0, z), Vector3(hw * 0.9, floor + 1.0, z), 0.03, light)
				_box(root, Vector3(hw * 1.7, 0.12, room_len * 0.2), Vector3(0.0, floor + 0.98, z), dark)
			_box(root, Vector3(hw * 0.8, 0.07, room_len * 0.5), Vector3(0.0, floor + 0.72, zc), dark)
		"galley":
			# Плита с баками и мойка.
			_box(root, Vector3(hw * 0.9, 0.8, room_len * 0.4), Vector3(-hw * 0.4, floor + 0.4, zc), dark)
			_cyl(root, 0.18, 0.2, Vector3(-hw * 0.55, floor + 0.9, zc - room_len * 0.1), brass, Vector3.ZERO, 8)
			_cyl(root, 0.14, 0.16, Vector3(-hw * 0.2, floor + 0.88, zc - room_len * 0.1), brass, Vector3.ZERO, 8)
			_box(root, Vector3(hw * 0.6, 0.2, room_len * 0.3), Vector3(hw * 0.45, floor + 0.9,
				zc + room_len * 0.15), light)
		"head":
			# Гальюн, умывальник, шкафчик.
			_box(root, Vector3(0.45, 0.45, 0.5), Vector3(-hw * 0.4, floor + 0.22, zc), light)
			_box(root, Vector3(0.14, 0.5, 0.5), Vector3(-hw * 0.4, floor + 0.7, zc - 0.2), dark)
			_box(root, Vector3(0.5, 0.1, 0.4), Vector3(hw * 0.5, floor + 0.85, zc), light)
		"provision":
			# Стеллажи с провизией.
			for i in 3:
				_box(root, Vector3(hw * 1.6, 0.07, room_len * 0.8),
					Vector3(0.0, floor + 0.3 + 0.35 * float(i), zc), dark)
			for i in 2:
				_box(root, Vector3(0.35, 0.28, 0.4), Vector3(-hw * 0.5 + hw * float(i), floor + 0.5, zc), light)
		"battery_room":
			# Ряды элементов вдоль бортов и вентиляционная труба.
			for side in [-1.0, 1.0]:
				for i in 4:
					var z := zc - room_len * 0.3 + room_len * 0.2 * float(i)
					_box(root, Vector3(hw * 0.5, 0.55, room_len * 0.17),
						Vector3(float(side) * hw * 0.55, floor + 0.28, z), dark)
			_cyl(root, 0.05, room_h * 0.7, Vector3(0.0, floor + room_h * 0.35, zc), brass)
		"engine_room", "engine":
			# Два дизеля с головками и клапанная колонка.
			for side in [-1.0, 1.0]:
				_cyl(root, 0.46, room_len * 0.62, Vector3(float(side) * hw * 0.4, floor + 0.7, zc),
					dark, Vector3(90.0, 0.0, 0.0), 8)
				_box(root, Vector3(0.5, 0.5, room_len * 0.5),
					Vector3(float(side) * hw * 0.4, floor + 1.5, zc), light)
			_box(root, Vector3(0.12, room_h * 0.6, room_len * 0.3),
				Vector3(hw - 0.09, floor + room_h * 0.35, front + room_len * 0.3), dark)
		"motor_room":
			# Гребные электромоторы и распределительный щит.
			for side in [-1.0, 1.0]:
				_cyl(root, 0.44, room_len * 0.5, Vector3(float(side) * hw * 0.42, floor + 0.62, zc),
					light, Vector3(90.0, 0.0, 0.0), 10)
			_box(root, Vector3(0.14, room_h * 0.55, room_len * 0.34),
				Vector3(-hw + 0.1, floor + room_h * 0.32, zc + room_len * 0.2), dark)
		"pump_room":
			# Трюмные помпы и компрессор высокого давления.
			for i in 2:
				_cyl(root, 0.24, 0.7, Vector3(-hw * 0.5 + hw * 0.9 * float(i), floor + 0.35,
					zc - room_len * 0.15), dark, Vector3.ZERO, 8)
			_cyl(root, 0.3, 1.1, Vector3(0.0, floor + 0.55, zc + room_len * 0.25),
				light, Vector3(0.0, 0.0, 90.0), 8)
		"maneuver_room":
			# Рулевая машина и тяги к кормовым рулям.
			_cyl(root, 0.3, 0.9, Vector3(0.0, floor + 0.45, zc), dark, Vector3.ZERO, 8)
			for side in [-1.0, 1.0]:
				_rod(root, Vector3(float(side) * 0.3, floor + 0.6, zc),
					Vector3(float(side) * 0.5, floor + 0.6, back + 1.2), 0.06, brass)
		"air_lock":
			# Шлюзовая камера.
			_cyl(root, hw * 0.55, room_len * 0.8, Vector3(0.0, floor + 0.55, zc),
				light, Vector3(90.0, 0.0, 0.0), 12)
		_:
			_box(root, Vector3(hw * 1.4, 0.45, room_len * 0.35),
				Vector3(0.0, floor + 0.22, zc), dark)


# --- Ходовые части: винт, кормовые рули, вертикальный руль ---

static func _build_running_gear(parent: Node3D, spec: SubmarineSpec, half_len: float,
		half_beam: float, half_h: float, mat: Dictionary) -> Dictionary:
	var root := _node(parent, "RunningGear")
	# Вал и дейдвуд.
	_rod(root, Vector3(0.0, 0.0, half_len * 0.55), Vector3(0.0, 0.0, half_len + 0.15), 0.13, mat["hull_dark"])

	var planes := Node3D.new()
	planes.name = "Planes"
	planes.position = Vector3(0.0, 0.0, spec.planes_center.z)
	root.add_child(planes)
	for side in [-1.0, 1.0]:
		_box(planes, Vector3(1.7, 0.16, 3.2), Vector3(float(side) * (half_beam + 0.75), 0.0, 0.0), mat["deck_dark"])

	var rudder := Node3D.new()
	rudder.name = "Rudder"
	rudder.position = Vector3(0.0, 0.0, spec.rudder_center.z + 1.0)
	root.add_child(rudder)
	_box(rudder, Vector3(0.22, half_h * 1.45, 3.0), Vector3.ZERO, mat["deck_dark"])

	var propeller := Node3D.new()
	propeller.name = "Propeller"
	propeller.position = Vector3(0.0, 0.0, half_len + 0.5)
	root.add_child(propeller)
	var hub := CylinderMesh.new()
	hub.top_radius = 0.30
	hub.bottom_radius = 0.46
	hub.height = 1.1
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
		blade.size = Vector3(0.24, 1.5, 0.62)
		var blade_instance := MeshInstance3D.new()
		blade_instance.mesh = blade
		blade_instance.position = Vector3(0.0, 0.78, 0.0)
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
	var points := PackedVector3Array()
	var rings: Array[PackedVector3Array] = []
	for s: Dictionary in st.list:
		rings.append(_hull_ring(s, half_len, half_beam, half_h))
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
