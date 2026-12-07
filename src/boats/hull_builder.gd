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

const RING_SEGMENTS := 32
## Шаг продольной разбивки корпуса: одно сечение на 0.45 м длины. Шпангоуты в
## JSON задают форму, а между ними обвод ведёт кубический сплайн — иначе на
## силуэте видны грани «из лего» на каждом шпангоуте.
const HULL_RING_STEP := 0.45
const HULL_RINGS_MIN := 48
const HULL_RINGS_MAX := 160
## Сколько процентов длины у оконечностей стягивается в остриё: без этого
## концевой шпангоут закрывается плоской заглушкой и нос читается «обрубком».
const END_TAPER_T := 0.06
const END_TAPER_SCALE := 0.22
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
	# Торпедные аппараты видны снаружи крышками: {"bow": 2, "stern": 1}.
	"torpedo_tubes": {},
	# Кормовой киль-плавник под дейдвудом и скуловые кили вдоль борта.
	"skeg": false,
	"bilge_keels": false,
	"shaft_struts": true,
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
	_build_hull(hull_root, st, half_len, half_beam, half_h, mat, cut, power, spec.draft_m)

	var deck_cfg := deck_of(spec)
	var deck_root := _node(parent, "Deck")
	var deck_top := _build_deck(deck_root, st, deck_cfg, half_len, half_beam, half_h, mat, cut, power)

	var tower_cfg := tower_of(spec)
	var tower_root := _node(parent, "Tower")
	var tower_top := _build_tower(tower_root, tower_cfg, half_len, deck_top, mat,
		fittings_of(spec))

	var details := _node(parent, "Details")
	_build_fittings(details, st, fittings_of(spec), tower_cfg, half_len, half_beam, half_h, deck_top, mat, cut)

	var interior := _node(parent, "Interior")
	_build_interior(interior, spec, half_len, half_beam, half_h, deck_top, tower_cfg, mat, cut)
	interior.visible = cut

	var moving := _build_running_gear(parent, spec, half_len, half_beam, half_h, mat,
		fittings_of(spec))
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


## Палитра боевой лодки 1939–1945: тёмно-серый Dunkelgrau 51 над водой,
## красно-коричневый антифоулинг ниже ватерлинии и чёрный поясок между ними.
## Цвета заданы в ЛИНЕЙНОМ пространстве: 0.20 — это уже sRGB #7a7f82, то есть
## светло-серая «заливка», которая и читалась пластиковой игрушкой.
## Dunkelgrau 51 — sRGB #3f4447, то есть линейно около 0.06.
static func make_materials() -> Dictionary:
	var paint := _plate_texture()
	return {
		"hull": _mat(Color(0.075, 0.085, 0.092), 0.78, 0.02, true, paint, 0.167),
		"hull_dark": _mat(Color(0.035, 0.039, 0.042), 0.82, 0.02, false, paint, 0.167),
		"hull_below": _mat(Color(0.230, 0.075, 0.055), 0.90, 0.0, true, paint, 0.167),
		"boot": _mat(Color(0.018, 0.019, 0.022), 0.90, 0.0, true),
		"deck": _mat(Color(0.115, 0.100, 0.076), 0.92, 0.02, false,
			_noise_texture("deck_big", 0.015, 0.76, 1.0, 23), 0.10),
		"deck_light": _mat(Color(0.150, 0.130, 0.098), 0.92, 0.02, false,
			_noise_texture("deck_big", 0.015, 0.76, 1.0, 23), 0.10),
		"deck_dark": _mat(Color(0.055, 0.052, 0.044), 0.94, 0.02, false,
			_noise_texture("deck_big", 0.015, 0.76, 1.0, 23), 0.10),
		# Водосливные отверстия и торпедные крышки: чёрные, без реакции на свет.
		"hole": _unshaded(Color(0.006, 0.007, 0.009)),
		"steel": _mat(Color(0.045, 0.050, 0.055), 0.55, 0.40, false),
		"rust": _mat(Color(0.230, 0.115, 0.060), 0.95, 0.02, false,
			_noise_texture("rust", 0.07, 0.6, 1.0, 31), 0.7),
		# Латунь двусторонняя: лопасти винта — тонкий лофт, а не замкнутая коробка.
		"brass": _mat(Color(0.260, 0.175, 0.070), 0.42, 0.75, true),
		"interior": _mat(Color(0.30, 0.33, 0.28), 0.90, 0.02),
		"interior_dark": _mat(Color(0.17, 0.16, 0.14), 0.92, 0.02),
	}


static func _unshaded(color: Color) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.albedo_color = color
	return material


static func _mat(color: Color, roughness: float, metallic: float, two_sided := false,
		texture: Texture2D = null, tex_scale := 0.0) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = color
	material.roughness = roughness
	material.metallic = metallic
	if two_sided:
		# Лофт собран вручную: не зависим от порядка обхода треугольников.
		material.cull_mode = BaseMaterial3D.CULL_DISABLED
	if texture != null and tex_scale > 0.0:
		# Трипланарно: у лофта нет UV, а швов на обшивке быть не должно.
		material.albedo_texture = texture
		material.uv1_triplanar = true
		material.uv1_scale = Vector3.ONE * tex_scale
		material.texture_filter = BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS_ANISOTROPIC
		material.albedo_texture_force_srgb = false
	return material


static var _noise_cache: Dictionary = {}


## Серый шум краски 128x128, генерируется один раз на материал.
static func _noise_texture(key: String, frequency: float, low: float, high: float,
		seed_value: int) -> ImageTexture:
	if _noise_cache.has(key):
		return _noise_cache[key]
	var noise := FastNoiseLite.new()
	noise.seed = seed_value
	noise.noise_type = FastNoiseLite.TYPE_SIMPLEX_SMOOTH
	noise.frequency = frequency
	noise.fractal_octaves = 4
	var size := 128
	var image := Image.create(size, size, false, Image.FORMAT_RGB8)
	for y in size:
		for x in size:
			var n := noise.get_noise_2d(float(x), float(y)) * 0.5 + 0.5
			var v := low + (high - low) * clampf(n, 0.0, 1.0)
			image.set_pixel(x, y, Color(v, v, v))
	var texture := ImageTexture.create_from_image(image)
	_noise_cache[key] = texture
	return texture


static var _plate_cache: ImageTexture


## Текстура обшивки: сетка листов с тёмными сварными швами и заклёпками
## поверх шума краски. Трипланарно она ложится и на борт, и на днище, и на
## надстройку — гладкая заливка без листов в любом случае читается пластиком.
static func _plate_texture() -> ImageTexture:
	if _plate_cache != null:
		return _plate_cache
	var size := 256
	var image := Image.create(size, size, false, Image.FORMAT_RGB8)
	var noise := FastNoiseLite.new()
	noise.seed = 71
	noise.noise_type = FastNoiseLite.TYPE_SIMPLEX_SMOOTH
	noise.frequency = 0.045
	noise.fractal_octaves = 4
	var plate := 128  # при uv1_scale 0.167 лист получается ~3 м
	for y in size:
		for x in size:
			var n := noise.get_noise_2d(float(x), float(y)) * 0.5 + 0.5
			var v := 0.78 + 0.22 * n
			var sx := x % plate
			var sy := y % plate
			# Шов в 3 px — это ~7 см на листе 2.3 м. Множитель 0.64, а не 0.40:
			# чёрные борозды читались как кирпичная кладка, а не как обшивка.
			if sx < 3 or sy < 3:
				v *= 0.64
			elif sx < 5 or sy < 5:
				v *= 0.88
			# Заклёпки вдоль швов, шаг ~19 см.
			if (sx < 3 and y % 8 < 2) or (sy < 3 and x % 8 < 2):
				v *= 0.74
			image.set_pixel(x, y, Color(v, v, v))
	_plate_cache = ImageTexture.create_from_image(image)
	return _plate_cache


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

	## Высота верхней точки обвода на доле полуширины x_frac (0…1):
	## по ней садится кромка палубы, чтобы не висеть над сужающимся бортом.
	func section_y_at(x_frac: float, t: float, half_h: float, power: float) -> float:
		var s := at(t)
		var k := HullBuilder.width_factor_at(x_frac, power)
		return (s.z + s.y * k) * half_h

	func weight(t: float) -> float:
		var s := at(t)
		return s.x * s.y


## Сечение по длине: кубический сплайн Эрмита с ограничением наклона
## (Фрич—Карлсон). Линейная интерполяция между 8–14 шпангоутами давала
## гранёный силуэт; сплайн ведёт обвод плавно и при этом не выдумывает
## «пузырей» за крайними шпангоутами.
static func section_at(stations: Array, t: float) -> Vector3:
	var tt := clampf(t, 0.0, 1.0)
	var n := stations.size()
	if n < 2:
		var only: Dictionary = stations[0]
		return Vector3(float(only["w"]), float(only["h"]), float(only["y"]))
	var i := 0
	while i < n - 2 and tt > float(stations[i + 1]["t"]):
		i += 1
	var a: Dictionary = stations[i]
	var b: Dictionary = stations[i + 1]
	var t0 := float(a["t"])
	var t1 := float(b["t"])
	var dt := maxf(1e-5, t1 - t0)
	var u := clampf((tt - t0) / dt, 0.0, 1.0)
	var v0 := _station_vec(a)
	var v1 := _station_vec(b)
	var m0 := _station_tangent(stations, i)
	var m1 := _station_tangent(stations, i + 1)
	var u2 := u * u
	var u3 := u2 * u
	var h00 := 2.0 * u3 - 3.0 * u2 + 1.0
	var h10 := u3 - 2.0 * u2 + u
	var h01 := -2.0 * u3 + 3.0 * u2
	var h11 := u3 - u2
	var out := v0 * h00 + m0 * (h10 * dt) + v1 * h01 + m1 * (h11 * dt)
	# Сплайн не должен загонять полуоси в минус на крутых участках оконечностей.
	out.x = maxf(0.02, out.x)
	out.y = maxf(0.02, out.y)
	out.z = clampf(out.z, -0.5, 0.5)
	return out


static func _station_vec(entry: Dictionary) -> Vector3:
	return Vector3(float(entry["w"]), float(entry["h"]), float(entry["y"]))


## Касательная в узле: средняя из односторонних наклонов, урезанная так,
## чтобы участок оставался монотонным. На экстремуме наклон обнуляется.
static func _station_tangent(stations: Array, i: int) -> Vector3:
	var n := stations.size()
	var cur := _station_vec(stations[i])
	if i <= 0:
		var t1 := float(stations[1]["t"]) - float(stations[0]["t"])
		return (_station_vec(stations[1]) - cur) / maxf(1e-5, t1)
	if i >= n - 1:
		var tp := float(stations[n - 1]["t"]) - float(stations[n - 2]["t"])
		return (cur - _station_vec(stations[n - 2])) / maxf(1e-5, tp)
	var prev := _station_vec(stations[i - 1])
	var next := _station_vec(stations[i + 1])
	var t_prev := float(stations[i - 1]["t"])
	var t_cur := float(stations[i]["t"])
	var t_next := float(stations[i + 1]["t"])
	var d0 := (cur - prev) / maxf(1e-5, t_cur - t_prev)
	var d1 := (next - cur) / maxf(1e-5, t_next - t_cur)
	return Vector3(
		_limit_slope((d0.x + d1.x) * 0.5, d0.x, d1.x),
		_limit_slope((d0.y + d1.y) * 0.5, d0.y, d1.y),
		_limit_slope((d0.z + d1.z) * 0.5, d0.z, d1.z))


static func _limit_slope(m: float, d0: float, d1: float) -> float:
	if d0 * d1 <= 0.0:
		return 0.0
	var bound := 3.0 * minf(absf(d0), absf(d1))
	return clampf(m, -bound, bound)


## Вес сечения для физики: относительная площадь шпангоута (объём среза).
static func section_weight(spec: SubmarineSpec, t: float) -> float:
	var s := section_at(stations_of(spec), t)
	return maxf(0.02, s.x * s.y)


# --- Корпус: лофт по шпангоутам ---

## Корпус: лофт по шпангоутам, разрезанный ватерлинией на три пояса.
## Меш один (габариты и физика видят целый корпус), но у него три поверхности
## с разными материалами: серый борт, чёрный поясок и красный антифоулинг.
static func _build_hull(root: Node3D, st: Stations, half_len: float, half_beam: float, half_h: float,
		mat: Dictionary, cut := false, power := DEFAULT_RING_POWER, draft := 0.0) -> void:
	# Сечения не только в шпангоутах: сплайн сэмплируется вдоль корпуса, иначе
	# на модели видны плоские пояса между узлами чертежа.
	var samples := clampi(int(round(half_len * 2.0 / HULL_RING_STEP)), HULL_RINGS_MIN, HULL_RINGS_MAX)
	var rings: Array[PackedVector3Array] = []
	var axes: Array[Vector3] = []
	for i in samples + 1:
		var t := float(i) / float(samples)
		var section := st.at(t)
		rings.append(_hull_ring({"t": t, "w": section.x, "h": section.y, "y": section.z},
			half_len, half_beam, half_h, cut, power))
		axes.append(Vector3(0.0, section.z * half_h, (t - 0.5) * 2.0 * half_len))
	var normals := _ring_normals(rings, not cut, axes)
	# Ватерлиния в координатах модели: киль на -half_h, осадка от киля.
	var waterline := -half_h + clampf(draft, half_h * 0.2, half_h * 1.95)
	var boot_half := clampf(half_h * 0.05, 0.08, 0.22)
	var tools := {
		"hull": SurfaceTool.new(),
		"boot": SurfaceTool.new(),
		"hull_below": SurfaceTool.new(),
	}
	for key: String in tools:
		(tools[key] as SurfaceTool).begin(Mesh.PRIMITIVE_TRIANGLES)
	_emit_hull_bands(tools, rings, normals, not cut, waterline, boot_half)
	_cap_ring(tools["hull"] as SurfaceTool, rings[0], -1.0)
	_cap_ring(tools["hull"] as SurfaceTool, rings[rings.size() - 1], 1.0)
	var mesh := ArrayMesh.new()
	for key: String in ["hull", "boot", "hull_below"]:
		var tool: SurfaceTool = tools[key]
		tool.index()
		var part := tool.commit() as ArrayMesh
		if part == null or part.get_surface_count() == 0:
			continue
		var arrays := part.surface_get_arrays(0)
		mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
		mesh.surface_set_material(mesh.get_surface_count() - 1, mat[key])
	var instance := MeshInstance3D.new()
	instance.name = "Shell"
	instance.mesh = mesh
	root.add_child(instance)


## Раскладывает квады обшивки по трём поясам: материал выбирается по центру
## квада, поэтому граница ватерлинии ровная вдоль всего корпуса.
static func _emit_hull_bands(tools: Dictionary, rings: Array[PackedVector3Array],
		normals: Array[PackedVector3Array], closed: bool, waterline: float,
		boot_half: float) -> void:
	for i in rings.size() - 1:
		var a := rings[i]
		var b := rings[i + 1]
		var na := normals[i]
		var nb := normals[i + 1]
		var count := a.size()
		var segs := count if closed else count - 1
		for j in segs:
			var k := (j + 1) % count
			var cy := (a[j].y + a[k].y + b[j].y + b[k].y) * 0.25
			var key := "hull"
			if cy < waterline - boot_half:
				key = "hull_below"
			elif cy < waterline + boot_half:
				key = "boot"
			_quad(tools[key] as SurfaceTool, a[j], na[j], a[k], na[k], b[k], nb[k], b[j], nb[j])


static func _hull_ring(s: Dictionary, half_len: float, half_beam: float, half_h: float,
		cut := false, power := DEFAULT_RING_POWER) -> PackedVector3Array:
	var t := float(s["t"])
	var taper := _end_taper(t)
	var w := float(s["w"]) * taper
	var h := float(s["h"]) * taper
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


## Оконечности стягиваются в остриё: плоская заглушка на последнем шпангоуте
## читается «обрубленным» носом. Масштаб плавно возвращается к 1 за END_TAPER_T.
static func _end_taper(t: float) -> float:
	var e := clampf(minf(t, 1.0 - t) / END_TAPER_T, 0.0, 1.0)
	return lerpf(END_TAPER_SCALE, 1.0, pow(e, 0.75))


## Нормали в узлах сетки: считаются по соседям вдоль длины и по обводу.
## Плоская нормаль на треугольник превращала корпус в гранёный брус; общая
## нормаль на узел даёт ощущение гнутой стальной обшивки.
static func _ring_normals(rings: Array[PackedVector3Array], closed: bool,
		axes: Array[Vector3]) -> Array[PackedVector3Array]:
	var out: Array[PackedVector3Array] = []
	var ring_count := rings.size()
	for i in ring_count:
		var ring := rings[i]
		var count := ring.size()
		var prev := rings[maxi(i - 1, 0)]
		var next := rings[mini(i + 1, ring_count - 1)]
		var normals := PackedVector3Array()
		normals.resize(count)
		for j in count:
			var along := next[j] - prev[j]
			var around: Vector3
			if closed:
				around = ring[(j + 1) % count] - ring[(j + count - 1) % count]
			else:
				around = ring[mini(j + 1, count - 1)] - ring[maxi(j - 1, 0)]
			var n := around.cross(along)
			if n.length_squared() < 1e-10:
				n = ring[j] - axes[i]
			if n.length_squared() < 1e-10:
				n = Vector3.UP
			n = n.normalized()
			if n.dot(ring[j] - axes[i]) < 0.0:
				n = -n
			normals[j] = n
		out.append(normals)
	return out


## Выводит лофт с уже посчитанными нормалями. face_filter позволяет разложить
## один и тот же лофт на два материала (борт надстройки и её палуба).
static func _emit_loft(tool: SurfaceTool, rings: Array[PackedVector3Array],
		normals: Array[PackedVector3Array], closed: bool,
		face_filter := Callable()) -> void:
	for i in rings.size() - 1:
		var a := rings[i]
		var b := rings[i + 1]
		var na := normals[i]
		var nb := normals[i + 1]
		var count := a.size()
		var segs := count if closed else count - 1
		for j in segs:
			if face_filter.is_valid() and not bool(face_filter.call(j)):
				continue
			var k := (j + 1) % count
			_quad(tool, a[j], na[j], a[k], na[k], b[k], nb[k], b[j], nb[j])


## Четырёхугольник лофта с проверкой обхода по нормалям. Godot считает
## лицевыми треугольники с обходом по часовой стрелке, поэтому
## face·normal > 0 — это изнанка: её нужно развернуть, иначе односторонние
## палуба, настил и площадки отсекаются, а двусторонний корпус темнеет.
static func _quad(tool: SurfaceTool, p00: Vector3, n00: Vector3, p10: Vector3, n10: Vector3,
		p11: Vector3, n11: Vector3, p01: Vector3, n01: Vector3) -> void:
	var normal := (p10 - p00).cross(p11 - p00)
	if normal.dot(n00 + n10 + n11) > 0.0:
		_tri_smooth(tool, p00, n00, p11, n11, p10, n10)
		_tri_smooth(tool, p00, n00, p01, n01, p11, n11)
	else:
		_tri_smooth(tool, p00, n00, p10, n10, p11, n11)
		_tri_smooth(tool, p00, n00, p11, n11, p01, n01)


static func _tri_smooth(tool: SurfaceTool, p0: Vector3, n0: Vector3, p1: Vector3,
		n1: Vector3, p2: Vector3, n2: Vector3) -> void:
	_vert(tool, p0, n0)
	_vert(tool, p1, n1)
	_vert(tool, p2, n2)


static func _vert(tool: SurfaceTool, p: Vector3, n: Vector3) -> void:
	tool.set_normal(n)
	tool.add_vertex(p)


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
	var face := (p1 - p0).cross(p2 - p0)
	if face.length_squared() < 1e-10:
		return
	var normal := face.normalized()
	var centroid := (p0 + p1 + p2) / 3.0
	if normal.dot(centroid - axis) < 0.0:
		normal = -normal
	# Godot считает лицевыми CW-треугольники: геометрическая нормаль должна
	# смотреть от камеры. Если обход CCW, разворачиваем.
	if normal.dot(face) > 0.0:
		var tmp := p1
		p1 = p2
		p2 = tmp
	for p: Vector3 in [p0, p1, p2]:
		tool.set_normal(normal)
		tool.add_vertex(p)

# --- Палуба-надстройка (casing) ---

## Профиль борта надстройки: (доля полуширины, доля высоты) от нижней кромки
## у обшивки до диаметрали. Плечо скруглено, поэтому палуба не читается
## поставленной сверху плитой, как при жёстком «шатре» из шести точек.
const CASING_PROFILE := [
	Vector2(1.000, 0.000), Vector2(1.000, 0.340), Vector2(0.992, 0.620),
	Vector2(0.958, 0.790), Vector2(0.898, 0.905), Vector2(0.790, 0.975),
	Vector2(0.600, 0.998), Vector2(0.300, 1.000), Vector2(0.000, 1.000),
]
## Грани между этими индексами кольца — палуба (материал настила).
const CASING_TOP_FROM := 5
const CASING_TOP_TO := 10


static func _build_deck(root: Node3D, st: Stations, cfg: Dictionary, half_len: float,
		half_beam: float, half_h: float, mat: Dictionary, cut := false,
		power := DEFAULT_RING_POWER) -> float:
	var t0 := float(cfg["t0"])
	var t1 := float(cfg["t1"])
	var height := maxf(0.15, float(cfg["height"]))
	var lift := float(cfg["lift"])
	var width := float(cfg["width"])
	# «Юбка»: насколько борт надстройки опускается ниже палубной кромки.
	# У VIIB это почти до воды — тогда виден вертикальный борт с водосливами,
	# а не узкая полоска настила на круглом корпусе.
	var skirt := clampf(float(cfg.get("skirt", 0.0)), 0.0, half_h)
	# Продольная разбивка надстройки: погибь и затухание к концам должны быть
	# плавными, на десяти сечениях скруглённое плечо всё равно ломается.
	var segs := 28
	var rings: Array[PackedVector3Array] = []
	var axes: Array[Vector3] = []
	for i in segs + 1:
		var u := float(i) / float(segs)
		var t := lerpf(t0, t1, u)
		rings.append(_deck_ring(st, t, u, width, height, lift, half_len,
			half_beam, half_h, cut, power, skirt))
		axes.append(Vector3(0.0, st.top_y(t, half_h) + lift - height * 0.5,
			(t - 0.5) * 2.0 * half_len))
	var normals := _ring_normals(rings, true, axes)
	# Борт надстройки красим в цвет корпуса, а верх — в цвет палубы: иначе
	# светлая обшивка палубы читается белой полосой по всему борту.
	var side_tool := SurfaceTool.new()
	side_tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var top_tool := SurfaceTool.new()
	top_tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var is_top_face := func(j: int) -> bool:
		# В разрезе у кольца лишняя точка на днище — вся правая половина
		# сдвинута на единицу, поэтому и верхние грани сдвинуты.
		if cut:
			return j >= CASING_TOP_FROM + 1 and j <= CASING_TOP_TO - 2
		return j >= CASING_TOP_FROM and j <= CASING_TOP_TO - 1
	_emit_loft(side_tool, rings, normals, true,
		func(j: int) -> bool: return not is_top_face.call(j))
	_emit_loft(top_tool, rings, normals, true, is_top_face)
	_close_quad(side_tool, rings[0], -1.0)
	_close_quad(side_tool, rings[rings.size() - 1], 1.0)
	side_tool.index()
	top_tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "Casing"
	instance.mesh = side_tool.commit()
	instance.material_override = mat["hull"]
	root.add_child(instance)
	var deck_face := MeshInstance3D.new()
	deck_face.name = "CasingTop"
	deck_face.mesh = top_tool.commit()
	# Верх надстройки — «конопатка»: доски настила лягут поверх с зазорами,
	# и тёмные швы между ними будут видны и на дистанции.
	deck_face.material_override = mat["deck_dark"]
	root.add_child(deck_face)

	var mid_t := (t0 + t1) * 0.5
	var top := st.top_y(mid_t, half_h) + lift
	# Настил по всей ширине надстройки, как на реальной лодке: узкая дорожка
	# посередине читалась как «язык» поверх круглого борта.
	var walk_w := 2.0 * half_beam * width * 0.96
	var walk_x := 0.0
	if cut:
		walk_w *= 0.5
		walk_x = walk_w * 0.5
	_deck_planks(root, st, t0, t1, walk_w, walk_x, half_len, half_h, lift, mat["deck"],
		mat["deck_light"])
	_limber_holes(root, st, cfg, t0, t1, height, lift, half_len, half_beam, half_h, skirt, cut, mat)
	return top


## Водосливные отверстия в борту надстройки — ряд чёрных прямоугольников,
## самый узнаваемый силуэтный признак немецких лодок. Один меш на оба борта.
static func _limber_holes(root: Node3D, st: Stations, cfg: Dictionary, t0: float, t1: float,
		height: float, lift: float, half_len: float, half_beam: float, half_h: float,
		skirt: float, cut: bool, mat: Dictionary) -> void:
	if not bool(cfg.get("limber_holes", true)):
		return
	var width := float(cfg["width"])
	var count := 20
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var dz := clampf(float(cfg.get("limber_dz", 0.55)), 0.12, 0.9)
	var dy := clampf(float(cfg.get("limber_dy", 0.16)), 0.05, 0.3)
	for i in count:
		var u := (float(i) + 0.5) / float(count)
		var t := lerpf(t0, t1, u)
		var taper := 1.0 - 0.42 * pow(absf(2.0 * u - 1.0), 2.0)
		var half_w := half_beam * width * taper
		var top := st.top_y(t, half_h) + lift
		# Низ борта надстройки — та же «юбка», что и в _deck_ring; отверстия
		# ставим в середину вертикальной стенки, а не под самой палубой.
		var fade := maxf(0.12, smoothstep(0.0, 0.12, u) * smoothstep(0.0, 0.12, 1.0 - u))
		var bottom := top - maxf(height, skirt) * fade
		var y := lerpf(top, bottom, 0.42)
		var z := (t - 0.5) * 2.0 * half_len
		for side in [-1.0, 1.0]:
			if cut and side < 0.0:
				continue
			var x := float(side) * (half_w + 0.025)
			var p00 := Vector3(x, y - dy * 0.5, z - dz * 0.5)
			var p10 := Vector3(x, y - dy * 0.5, z + dz * 0.5)
			var p11 := Vector3(x, y + dy * 0.5, z + dz * 0.5)
			var p01 := Vector3(x, y + dy * 0.5, z - dz * 0.5)
			# _tri сам развернёт обход и направит нормаль от диаметрали.
			var inner := Vector3(0.0, y, z)
			_tri(tool, p00, p10, p11, inner)
			_tri(tool, p00, p11, p01, inner)
	tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "LimberHoles"
	instance.mesh = tool.commit()
	instance.material_override = mat["hole"]
	root.add_child(instance)


## Доски настила — непрерывные ленты по погиби палубы, а не 40 коробок:
## коробки давали «лего»-ряд черепицы на скуле надстройки. Доски идут по всей
## ширине надстройки и сужаются к концам вместе с ней, а зазоры открывают
## тёмную «конопатку» — палуба читается деревом даже на PSX-разрешении.
static func _deck_planks(root: Node3D, st: Stations, t0: float, t1: float,
		walk_w: float, walk_x: float, half_len: float, half_h: float, lift: float,
		material: Material, light: Material = null) -> void:
	var planks := clampi(int(round(walk_w / 0.5)), 4, 12)
	var gap := 0.06
	var slabs := 22
	var tools: Array[SurfaceTool] = [SurfaceTool.new(), SurfaceTool.new()]
	for tool: SurfaceTool in tools:
		tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	for i in planks:
		var tool: SurfaceTool = tools[i % 2]
		var fx0 := -0.5 + float(i) / float(planks) + gap / maxf(0.2, walk_w) * 0.5
		var fx1 := -0.5 + float(i + 1) / float(planks) - gap / maxf(0.2, walk_w) * 0.5
		for j in slabs:
			var ua := float(j) / float(slabs)
			var ub := float(j + 1) / float(slabs)
			var ta := lerpf(t0, t1, ua)
			var tb := lerpf(t0, t1, ub)
			var ka := 1.0 - 0.42 * pow(absf(2.0 * ua - 1.0), 2.0)
			var kb := 1.0 - 0.42 * pow(absf(2.0 * ub - 1.0), 2.0)
			var za: float = (ta - 0.5) * 2.0 * half_len
			var zb: float = (tb - 0.5) * 2.0 * half_len
			# Доска повторяет погибь палубы и сужение надстройки к оконечностям.
			var ya := st.top_y(ta, half_h) + lift + 0.018
			var yb := st.top_y(tb, half_h) + lift + 0.018
			var xa0 := walk_x + fx0 * walk_w * ka
			var xa1 := walk_x + fx1 * walk_w * ka
			var xb0 := walk_x + fx0 * walk_w * kb
			var xb1 := walk_x + fx1 * walk_w * kb
			var slope := (yb - ya) / maxf(1e-4, zb - za)
			var n := Vector3(0.0, 1.0, -slope).normalized()
			# Godot лицевой считает CW-обход: у доски, видимой сверху,
			# геометрическая нормаль смотрит вниз (x0 → x1 → дальний край).
			_vert(tool, Vector3(xa0, ya, za), n)
			_vert(tool, Vector3(xa1, ya, za), n)
			_vert(tool, Vector3(xb1, yb, zb), n)
			_vert(tool, Vector3(xa0, ya, za), n)
			_vert(tool, Vector3(xb1, yb, zb), n)
			_vert(tool, Vector3(xb0, yb, zb), n)
	for index in tools.size():
		var tool: SurfaceTool = tools[index]
		tool.index()
		var instance := MeshInstance3D.new()
		instance.name = "Planking"
		instance.mesh = tool.commit()
		# Череда светлых и тёмных досок: на дистанции швы уже не видны,
		# а чередование тона читается как деревянный настил.
		instance.material_override = material if index == 0 or light == null else light
		root.add_child(instance)


static func _deck_ring(st: Stations, t: float, u: float, width: float, height: float,
		lift: float, half_len: float, half_beam: float, half_h: float,
		cut := false, power := DEFAULT_RING_POWER, skirt := 0.0) -> PackedVector3Array:
	var taper := 1.0 - 0.42 * pow(absf(2.0 * u - 1.0), 2.0)
	var section := st.at(t)
	var half_w := half_beam * width * taper
	# Верх палубы повторяет обвод: в средней части он плоский, у концов
	# опускается вместе с сужающимся корпусом — появляется погибь.
	var y_top := (section.z + section.y) * half_h + lift
	# Низ надстройки уходит в корпус: на кромке палубы повторяем обвод шпангоута,
	# иначе на концах надстройка висит в воздухе над сужающимся корпусом.
	# Высота надстройки сходит на нет к концам: иначе палуба обрывается
	# вертикальным уступом и торчит над сужающимся корпусом.
	var fade := maxf(0.12, smoothstep(0.0, 0.12, u) * smoothstep(0.0, 0.12, 1.0 - u))
	var y_shell := y_top - height * fade
	if section.x > 0.02 and half_w > 0.01:
		var ratio := clampf(half_w / (half_beam * section.x), 0.0, 1.0)
		# Верх обвода на кромке палубы — по тому же суперэллипсу, что и обшивка.
		var y_edge := st.section_y_at(ratio, t, half_h, power)
		y_shell = minf(y_shell, y_edge - 0.02)
	# Юбка продолжает борт вниз, в корпус: снаружи видна вертикальная стенка,
	# а её низ спрятан внутри обшивки. К концам юбка сходит на нет вместе с палубой.
	if skirt > 0.0:
		y_shell = minf(y_shell, y_top - skirt * fade)
	# Кольцо не должно выворачиваться, если обвод на кромке прошёл выше верха.
	y_shell = minf(y_shell, y_top - 0.006)
	var z := (t - 0.5) * 2.0 * half_len
	var points := PackedVector3Array()
	if cut:
		# Половина надстройки: диаметраль на днище, правый борт, диаметраль
		# на палубе — сечение надстройки видно в разрезе.
		points.append(Vector3(0.0, y_shell, z))
		for p: Vector2 in CASING_PROFILE:
			points.append(Vector3(p.x * half_w, lerpf(y_shell, y_top, p.y), z))
		return points
	for p: Vector2 in CASING_PROFILE:
		points.append(Vector3(p.x * half_w, lerpf(y_shell, y_top, p.y), z))
	# Левая половина зеркалится без повторения диаметральной точки.
	for i in range(CASING_PROFILE.size() - 2, -1, -1):
		var p: Vector2 = CASING_PROFILE[i]
		points.append(Vector3(-p.x * half_w, lerpf(y_shell, y_top, p.y), z))
	return points


static func _close_quad(tool: SurfaceTool, ring: PackedVector3Array, outward: float) -> void:
	var center := Vector3.ZERO
	for p: Vector3 in ring:
		center += p
	center /= float(ring.size())
	var axis := center - Vector3(0.0, 0.0, outward * 1e-3)
	for j in ring.size():
		_tri(tool, center, ring[j], ring[(j + 1) % ring.size()], axis)



# --- Рубка (conning tower) с ходовым мостиком ---

## Рубка — лофт по сечениям вдоль корпуса, а не два поставленных друг на
## друга ящика: передняя стенка наклонена назад, верх уже низа, к палубе
## рубка расширяется. Стили:
##   "streamlined" — обтекаемая рубка 1910-х — 1940-х (по умолчанию);
##   "box"         — широкая коробчатая рубка VIIB;
##   "dome"        — низкая рубка с куполом, как у Holland VI и «Дельфина».
static func _build_tower(root: Node3D, cfg: Dictionary, half_len: float, deck_top: float,
		mat: Dictionary, fit := {}) -> float:
	var t := float(cfg.get("t", 0.42))
	var z := (t - 0.5) * 2.0 * half_len
	var length := maxf(2.0, float(cfg.get("length_m", 8.6)))
	var width := maxf(1.2, float(cfg.get("width_m", 2.9)))
	var height := maxf(1.0, float(cfg.get("height_m", 3.4)))
	var style := str(cfg.get("style", "streamlined"))
	var base_y := deck_top - 0.3
	# У «купола» рубка ниже: высота по стилю, дальше всё считается от неё.
	var hull_h := height * (0.78 if style == "dome" else 1.0)
	_tower_shell(root, style, z, length, width, hull_h, base_y, mat["hull"])
	var periscopes := clampi(int(fit.get("periscopes", 2)), 0, 4)
	var scale := clampf(width / 2.9, 0.6, 1.2)
	var platform_y := base_y + hull_h

	# Купол вместо открытого мостика у лодок рубежа веков: у Holland VI и
	# «Дельфина» наверху маленькая полусфера с иллюминаторами.
	if style == "dome":
		var dome := SphereMesh.new()
		dome.is_hemisphere = true
		dome.radius = width * 0.44
		dome.height = hull_h * 0.60
		dome.radial_segments = 20
		dome.rings = 8
		var dome_instance := MeshInstance3D.new()
		dome_instance.name = "Dome"
		dome_instance.mesh = dome
		dome_instance.position = Vector3(0.0, platform_y, z - length * 0.04)
		dome_instance.material_override = mat["hull"]
		root.add_child(dome_instance)
		for i in 4:
			var angle := -0.55 + 0.36 * float(i)
			var eye_x := sin(angle) * width * 0.34
			var eye_z := cos(angle) * width * 0.34
			_cyl(root, width * 0.055, 0.05, Vector3(eye_x, platform_y + hull_h * 0.18,
				z - length * 0.04 + eye_z), mat["brass"], Vector3(90.0, 0.0, 0.0), 8)
		platform_y += hull_h * 0.60
		_periscopes(root, platform_y - 0.1, z - length * 0.04, periscopes, mat, scale * 0.8)
		return platform_y

		# Коробчатая рубка VIIB: открытый мостик с бруствером и волноломом,
	# перископные «ножницы», за мостиком — «зимний сад» с зениткой.
	if style == "box":
		_box_tower_details(root, cfg, z, length, width, hull_h, platform_y,
			deck_top, mat, periscopes, scale)
		return platform_y

	# Ходовой мостик: площадка с ограждением — главный силуэт SH3.
	var plat_half_w := width * 0.62 + 0.2
	var plat_half_l := length * 0.42
	# Площадка — скруглённая плита, а не параллелепипед поверх рубки.
	_plate(root, plat_half_w, plat_half_l, platform_y + 0.10, z - length * 0.06,
		0.16, mat["deck_dark"])
	_railing(root, plat_half_w, plat_half_l, platform_y + 0.18, z - length * 0.06,
		mat["steel"], 0.95)
	# Задняя площадка («зимний сад») под зенитку: у лодок 1910-х — 1940-х.
	var rear_y := platform_y - hull_h * 0.18
	_plate(root, width * 0.45, length * 0.17, rear_y, z + length * 0.52,
		0.14, mat["deck_dark"])
	_railing(root, width * 0.45, length * 0.17, rear_y + 0.08,
		z + length * 0.52, mat["steel"])

	_periscopes(root, platform_y + 0.1, z - length * 0.18, periscopes, mat, scale)
	_rod(root, Vector3(0.0, platform_y + 0.2, z + length * 0.30),
		Vector3(0.0, platform_y + 2.9, z + length * 0.24), 0.035, mat["steel"])

	# Волнолом перед мостиком — только на высоких рубках.
	_box(root, Vector3(width * 0.86, 0.5, 0.12),
		Vector3(0.0, platform_y + 0.25, z - length * 0.52), mat["hull_dark"])
	return platform_y


## Перископы: труба и горизонтальная головка, смотрящая вперёд (-Z).
static func _periscopes(root: Node3D, base_y: float, z: float, count: int,
		mat: Dictionary, k := 1.0) -> void:
	for i in count:
		var px := (float(i) - float(count - 1) * 0.5) * 0.55 * k
		var shaft := 2.55 * k
		_cyl(root, 0.085 * k, shaft, Vector3(px, base_y + shaft * 0.5, z),
			mat["steel"], Vector3.ZERO, 8)
		_cyl(root, 0.13 * k, 0.46 * k, Vector3(px, base_y + shaft, z - 0.17 * k),
			mat["hull_dark"], Vector3(90.0, 0.0, 0.0), 8)


## Надстройка рубки VIIB: бруствер открытого мостика, козырёк, UZO,
## антенный контур и кормовая площадка. Всё — от габаритов рубки, чтобы
## тот же код работал и на 52-метровой серии I, и на лодке-матке.
static func _box_tower_details(root: Node3D, cfg: Dictionary, z: float, length: float,
		width: float, hull_h: float, platform_y: float, deck_top: float,
		mat: Dictionary, periscopes: int, scale: float) -> void:
	var bridge_z := z - length * 0.02
	var bw := width * 0.44
	var bl := length * 0.30
	var wall_h := clampf(hull_h * 0.24, 0.40, 0.90)
	var wall_top := platform_y + wall_h
	_plate(root, bw + 0.10, bl + 0.10, platform_y + 0.12, bridge_z, 0.12, mat["deck_dark"])
	_bulwark(root, bw, bl, platform_y - 0.02, wall_top, bridge_z, mat["hull"])
	# Волнолом-козырёк над лобовой стенкой: с него стекает вода, и он же
	# даёт характерный «клин» в силуэте немецкой рубки.
	_box(root, Vector3(bw * 1.7, 0.34, 0.10),
		Vector3(0.0, wall_top + 0.04, bridge_z - bl - 0.05), mat["hull"],
		Vector3(-18.0, 0.0, 0.0))
	_box(root, Vector3(bw * 1.62, 0.26, 0.04),
		Vector3(0.0, wall_top + 0.28, bridge_z - bl + 0.10), mat["steel"],
		Vector3(-8.0, 0.0, 0.0))
	_periscopes(root, platform_y + 0.06, bridge_z - length * 0.10, periscopes, mat, scale)
	# Перископные «ножницы»: две толстые стойки с распорками за мостиком.
	# Это главная вертикаль силуэта немецкой лодки — тонкие спицы терялись.
	var shear_x := width * 0.26
	for side in [-1.0, 1.0]:
		_rod(root, Vector3(float(side) * shear_x, platform_y, bridge_z + length * 0.10),
			Vector3(float(side) * shear_x * 0.55, wall_top + 1.9, bridge_z + length * 0.02),
			0.085 * scale, mat["steel"])
	for i in 4:
		var yy := platform_y + wall_h * 0.5 + float(i) * 0.55
		_rod(root, Vector3(-shear_x, yy, bridge_z + length * 0.08),
			Vector3(shear_x, yy, bridge_z + length * 0.08), 0.05 * scale, mat["steel"])
	# Прицел UZO на лобовой площадке мостика.
	var uzo_z := bridge_z - bl * 0.55
	_rod(root, Vector3(0.0, wall_top - 0.05, uzo_z), Vector3(0.0, wall_top + 0.55, uzo_z),
		0.035 * scale, mat["steel"])
	_box(root, Vector3(0.36, 0.22, 0.26), Vector3(0.0, wall_top + 0.64, uzo_z), mat["steel"])
	# Радиопеленгатор: вертикальный контур на корме мостика.
	var loop := TorusMesh.new()
	loop.inner_radius = 0.28
	loop.outer_radius = 0.34
	loop.rings = 12
	loop.ring_segments = 8
	var loop_inst := MeshInstance3D.new()
	loop_inst.name = "DfLoop"
	loop_inst.mesh = loop
	loop_inst.position = Vector3(0.0, wall_top + 0.62, bridge_z + bl * 0.62)
	loop_inst.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	loop_inst.material_override = mat["steel"]
	root.add_child(loop_inst)
	_rod(root, Vector3(0.0, wall_top - 0.05, bridge_z + bl * 0.62),
		Vector3(0.0, wall_top + 0.48, bridge_z + bl * 0.62), 0.025 * scale, mat["steel"])
	# Ограждение по верху бруствера: на мостике стоят открыто.
	_railing(root, bw, bl, wall_top + 0.02, bridge_z, mat["steel"], 0.75)
	# «Зимний сад»: кормовая площадка с зениткой.
	var rear_y := platform_y - hull_h * 0.34
	var rw := width * 0.72
	var rl := length * 0.22
	var rz := z + length * 0.56
	_plate(root, rw, rl, rear_y, rz, 0.14, mat["deck_dark"])
	_railing(root, rw, rl, rear_y + 0.06, rz, mat["steel"], 0.85)
	if absf(rear_y - tower_rear_y(cfg, deck_top)) > 0.01:
		push_warning("HullBuilder: высота зимнего сада разошлась с зениткой")


## Высота кормовой площадки рубки — общая для модели и для зенитки,
## иначе орудие висит в воздухе или тонет в палубе.
static func tower_rear_y(cfg: Dictionary, deck_top: float) -> float:
	var style := str(cfg.get("style", "streamlined"))
	var height := float(cfg.get("height_m", 3.4))
	var hull_h := height * (0.78 if style == "dome" else 1.0)
	var base_y := deck_top - 0.3
	if style == "box":
		return base_y + hull_h * 0.66
	return base_y + hull_h * 0.82


## Бруствер открытого мостика: вертикальная стенка по скруглённому контуру,
## без крышки — сверху видно, что мостик открытый.
static func _bulwark(root: Node3D, half_w: float, half_l: float, y_bottom: float,
		y_top: float, z_center: float, material: Material) -> void:
	var count := 28
	var exponent := 2.0 / 4.2
	var rings: Array[PackedVector3Array] = []
	var axes: Array[Vector3] = []
	for y: float in [y_bottom, y_top]:
		var ring := PackedVector3Array()
		for j in count:
			var a := TAU * float(j) / float(count)
			var c := cos(a)
			var s := sin(a)
			ring.append(Vector3(signf(c) * pow(absf(c), exponent) * half_w, y,
				z_center + signf(s) * pow(absf(s), exponent) * half_l))
		rings.append(ring)
		axes.append(Vector3(0.0, (y_bottom + y_top) * 0.5, z_center))
	var normals := _ring_normals(rings, true, axes)
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	_emit_loft(tool, rings, normals, true)
	tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "Bulwark"
	instance.mesh = tool.commit()
	instance.material_override = material
	root.add_child(instance)
## а не по четырём точкам — грани ящика и давали «лего»-силуэт. Высота
## сечений падает к носу и корме, поэтому стенки наклонены, а верх —
## обтекаемый гребень, как у настоящих рубок 1900–1940-х.
static func _tower_shell(root: Node3D, style: String, z: float, length: float,
		width: float, height: float, base_y: float, material: Material) -> void:
	var half_l := length * 0.5
	var half_w := width * 0.5
	var fs := [0.0, 0.05, 0.16, 0.34, 0.58, 0.80, 0.94, 1.0]
	var ws := [0.62, 0.80, 0.97, 1.0, 1.0, 0.99, 0.92, 0.70]
	var hs := [0.26, 0.52, 0.90, 1.0, 1.0, 0.965, 0.86, 0.38]
	var power := 4.0
	if style == "box":
		fs = [0.0, 0.06, 0.18, 0.50, 0.82, 0.94, 1.0]
		ws = [0.86, 0.95, 1.0, 1.0, 1.0, 0.97, 0.88]
		hs = [0.80, 0.94, 1.0, 1.0, 1.0, 0.98, 0.90]
		power = 6.0
	elif style == "dome":
		fs = [0.0, 0.06, 0.18, 0.40, 0.62, 0.84, 0.96, 1.0]
		ws = [0.50, 0.66, 0.88, 1.0, 0.99, 0.92, 0.80, 0.58]
		hs = [0.34, 0.60, 0.86, 1.0, 0.99, 0.90, 0.72, 0.38]
	var rings: Array[PackedVector3Array] = []
	var axes: Array[Vector3] = []
	for i in fs.size():
		var f := float(fs[i])
		var zr := z - half_l + length * f
		var top := base_y + height * float(hs[i])
		rings.append(_tower_ring(zr, half_w * float(ws[i]), base_y, top, power))
		axes.append(Vector3(0.0, (base_y + top) * 0.5, zr))
	var normals := _ring_normals(rings, true, axes)
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	_emit_loft(tool, rings, normals, true)
	_cap_ring(tool, rings[0], -1.0)
	_cap_ring(tool, rings[rings.size() - 1], 1.0)
	tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "TowerShell"
	instance.mesh = tool.commit()
	instance.material_override = material
	root.add_child(instance)


## Сечение рубки: суперэллипс в плоскости XY, растянутый по высоте.
static func _tower_ring(z: float, half_w: float, y_bottom: float, y_top: float,
		power: float) -> PackedVector3Array:
	var count := 28
	var exponent := 2.0 / clampf(power, 2.0, 8.0)
	var mid := (y_bottom + y_top) * 0.5
	var hh := maxf(0.02, (y_top - y_bottom) * 0.5)
	var points := PackedVector3Array()
	for j in count:
		var a := TAU * float(j) / float(count)
		var c := cos(a)
		var s := sin(a)
		points.append(Vector3(
			signf(c) * pow(absf(c), exponent) * half_w,
			mid + signf(s) * pow(absf(s), exponent) * hh,
			z))
	return points


## Горизонтальная площадка со скруглёнными концами (мостик, кормовая площадка).
static func _plate(root: Node3D, half_w: float, half_l: float, y: float,
		z_center: float, thickness: float, material: Material) -> void:
	var count := 24
	var exponent := 2.0 / 3.4
	var rings: Array[PackedVector3Array] = []
	var axes: Array[Vector3] = []
	# Верхнее кольцо первым: тогда обход боковых граней даёт наружные нормали.
	for level in [0.0, 1.0]:
		var ring := PackedVector3Array()
		for j in count:
			var a := TAU * float(j) / float(count)
			var c := cos(a)
			var s := sin(a)
			ring.append(Vector3(
				signf(c) * pow(absf(c), exponent) * half_w,
				y - thickness * float(level),
				z_center + signf(s) * pow(absf(s), exponent) * half_l))
		rings.append(ring)
		axes.append(Vector3(0.0, y - thickness * 0.5, z_center))
	var normals := _ring_normals(rings, true, axes)
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	_emit_loft(tool, rings, normals, true)
	# Верхняя крышка видна сверху: у CW-обхода геометрическая нормаль смотрит вниз.
	_cap_fan(tool, rings[0], Vector3(0.0, y, z_center), Vector3.UP, false)
	_cap_fan(tool, rings[1], Vector3(0.0, y - thickness, z_center), Vector3.DOWN, true)
	tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "Platform"
	instance.mesh = tool.commit()
	instance.material_override = material
	root.add_child(instance)


## Веер-крышка с явной нормалью. flip — обратный обход для one-sided материала.
static func _cap_fan(tool: SurfaceTool, ring: PackedVector3Array, center: Vector3,
		normal: Vector3, flip: bool) -> void:
	for j in ring.size():
		var p1 := ring[j]
		var p2 := ring[(j + 1) % ring.size()]
		_vert(tool, center, normal)
		if flip:
			_vert(tool, p2, normal)
			_vert(tool, p1, normal)
		else:
			_vert(tool, p1, normal)
			_vert(tool, p2, normal)


## Лофт по четырёхугольным сечениям: (низ-лево, низ-право, верх-право, верх-лево).
## Тот же обход, что у палубы, поэтому наклонные стенки получаются даром.
static func _loft_box(root: Node3D, sections: Array, material: Material) -> void:
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var rings: Array[PackedVector3Array] = []
	for raw: Dictionary in sections:
		var w0 := float(raw["w0"])
		var w1 := float(raw["w1"])
		var y0 := float(raw["y0"])
		var y1 := float(raw["y1"])
		var z0 := float(raw["z0"])
		var z1 := float(raw["z1"])
		rings.append(PackedVector3Array([
			Vector3(-w0, y0, z0), Vector3(w0, y0, z0),
			Vector3(w1, y1, z1), Vector3(-w1, y1, z1),
		]))
	for i in rings.size() - 1:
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
	instance.name = "TowerShell"
	instance.mesh = tool.commit()
	instance.material_override = material
	root.add_child(instance)



static func _railing(root: Node3D, half_w: float, half_l: float, y: float, z_center: float,
		mat: Material, height := 0.95) -> void:
	var h := height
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


## Дуговой щит орудия: цилиндрическая стенка вокруг станка, открытая сзади.
## arc_deg = 180 — полукольцо впереди; нормали наружу, обход CW.
static func _gun_shield(root: Node3D, at: Vector3, radius: float, height: float,
		arc_deg: float, material: Material) -> void:
	var steps := 14
	var span := deg_to_rad(clampf(arc_deg, 30.0, 340.0))
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	for i in steps:
		var a0 := -span * 0.5 + span * float(i) / float(steps)
		var a1 := -span * 0.5 + span * float(i + 1) / float(steps)
		var n0 := Vector3(sin(a0), 0.0, -cos(a0))
		var n1 := Vector3(sin(a1), 0.0, -cos(a1))
		var p00 := at + n0 * radius
		var p10 := at + n1 * radius
		var p01 := p00 + Vector3.UP * height
		var p11 := p10 + Vector3.UP * height
		_quad(tool, p00, n0, p10, n1, p11, n1, p01, n0)
	tool.index()
	var instance := MeshInstance3D.new()
	instance.name = "GunShield"
	instance.mesh = tool.commit()
	instance.material_override = material
	root.add_child(instance)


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
			_saddle_tank(root, st, half_len, half_beam, half_h, float(side), mat)

	# Палубное орудие (88 мм): тумба, станок, дуговой щит и ствол с кожухом.
	# Щит — главный силуэтный элемент: без него орудие читается игрушечным.
	if bool(fit.get("deck_gun", true)):
		var gun_k := clampf(half_beam / 3.1, 0.6, 1.25)
		var gun_t := clampf(float(fit.get("deck_gun_t", 0.28)), 0.02, 0.95)
		var gz := (gun_t - 0.5) * 2.0 * half_len
		var gy := st.top_y(gun_t, half_h) + 0.05
		_cyl(root, 0.42 * gun_k, 0.55 * gun_k, Vector3(0.0, gy + 0.40 * gun_k, gz),
			mat["hull_dark"], Vector3.ZERO, 12)
		# Орудие стоит на приподнятой площадке: так щит и ствол выходят
		# из силуэта палубы и читаются на дистанции.
		_box(root, Vector3(2.1 * gun_k, 0.26 * gun_k, 2.2 * gun_k),
			Vector3(0.0, gy + 0.13 * gun_k, gz), mat["deck_dark"])
		_box(root, Vector3(0.9 * gun_k, 0.35 * gun_k, 1.0 * gun_k),
			Vector3(0.0, gy + 0.85 * gun_k, gz), mat["hull_dark"])
		_gun_shield(root, Vector3(0.0, gy + 0.42 * gun_k, gz), 1.05 * gun_k,
			1.30 * gun_k, 168.0, mat["hull"])
		var breech := Vector3(0.0, gy + 1.15 * gun_k, gz - 0.35 * gun_k)
		var muzzle := Vector3(0.0, gy + 1.62 * gun_k, gz - 3.4 * gun_k)
		_rod(root, breech, muzzle, 0.075 * gun_k, mat["steel"])
		_rod(root, breech, breech.lerp(muzzle, 0.30), 0.115 * gun_k, mat["hull_dark"])
		_cyl(root, 0.12 * gun_k, 0.14 * gun_k, muzzle - (muzzle - breech).normalized() * 0.07,
			mat["hull_dark"], Vector3(90.0, 0.0, 0.0), 10)

	# Размеры рубки нужны и зенитке, и антенному проводу.
	var tw_len := float(tower.get("length_m", 8.6))
	var tw_h := float(tower.get("height_m", 3.4))
	var tw_z := (float(tower.get("t", 0.42)) - 0.5) * 2.0 * half_len
	# Зенитка на кормовой площадке рубки (появилась к Первой мировой).
	if bool(fit.get("aa_gun", true)):
		# aa_gun_t — сдвиг от центра рубки к корме в долях её длины.
		var aa_k := clampf(half_beam / 3.1, 0.55, 1.2)
		var az := tw_z + tw_len * clampf(float(fit.get("aa_gun_t", 0.52)), 0.0, 1.0)
		var ay := tower_rear_y(tower, deck_top) + 0.16
		_cyl(root, 0.24 * aa_k, 0.26 * aa_k, Vector3(0.0, ay + 0.13 * aa_k, az),
			mat["hull_dark"], Vector3.ZERO, 10)
		_box(root, Vector3(0.46 * aa_k, 0.30 * aa_k, 0.46 * aa_k),
			Vector3(0.0, ay + 0.40 * aa_k, az), mat["steel"])
		# Ствол 20 мм с пламегасителем, поднят на 25°.
		var aa_base := Vector3(0.0, ay + 0.55 * aa_k, az)
		_rod(root, aa_base, aa_base + Vector3(0.0, 0.95, -1.35) * aa_k,
			0.045 * aa_k, mat["steel"])
		_cyl(root, 0.075 * aa_k, 0.12 * aa_k,
			aa_base + Vector3(0.0, 0.95, -1.35) * aa_k, mat["hull_dark"],
			Vector3(35.0, 0.0, 0.0), 8)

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
	# Крышки торпедных аппаратов: их видно на обшивке, а не только в разрезе.
	var tubes: Variant = fit.get("torpedo_tubes", {})
	if tubes is Dictionary and not (tubes as Dictionary).is_empty():
		_torpedo_ports(root, st, tubes, half_len, half_beam, half_h, mat)
	if bool(fit.get("skeg", false)):
		_skeg(root, st, half_len, half_h, mat)
	if bool(fit.get("bilge_keels", false)):
		for side in [-1.0, 1.0]:
			if cut and side < 0.0:
				continue
			_bilge_keel(root, st, half_len, half_beam, half_h, float(side), mat)
	if bool(fit.get("era_details", true)):
		_era_details(root, st, half_len, half_beam, half_h, mat, cut, fit)


## Бортовая цистерна: не «белая сигара» поверх обшивки, а прижатый к борту
## обтекаемый буль с заострёнными оконечностями и горловинами сверху.
static func _saddle_tank(root: Node3D, st: Stations, half_len: float, half_beam: float,
		half_h: float, side: float, mat: Dictionary) -> void:
	var material: Material = mat["hull"]
	var t0 := 0.22
	var t1 := 0.78
	var radius := half_beam * 0.19
	var y := -half_h * 0.16
	var prev := Vector3.ZERO
	var sections := 9
	for i in sections:
		var f := float(i) / float(sections - 1)
		var t := lerpf(t0, t1, f)
		var s := st.at(t)
		var bulge := sin(f * PI)
		var r := radius * clampf(0.35 + bulge * 0.8, 0.2, 1.0)
		var x := float(side) * (half_beam * s.x - r * 0.45)
		var p := Vector3(x, y, (t - 0.5) * 2.0 * half_len)
		if i > 0:
			_rod(root, prev, p, r, material)
		prev = p
	# Горловины/клапаны: на цистерне видно, что это танк, а не поплавок.
	for f: float in [0.3, 0.5, 0.7]:
		var t := lerpf(t0, t1, f)
		var s := st.at(t)
		var x := float(side) * (half_beam * s.x - radius * 0.2)
		_cyl(root, radius * 0.16, 0.12,
			Vector3(x, y + radius * 0.85, (t - 0.5) * 2.0 * half_len),
			mat["hull_dark"], Vector3.ZERO, 8)

## 4 — квадратом 2x2. Радиус ужимается под фактический обвод шпангоута.
static func _torpedo_ports(root: Node3D, st: Stations, tubes: Dictionary, half_len: float,
		half_beam: float, half_h: float, mat: Dictionary) -> void:
	var bow := int(tubes.get("bow", 0))
	var stern := int(tubes.get("stern", 0))
	if bow > 0:
		_tube_bank(root, st, bow, 0.045, -1.0, half_len, half_beam, half_h, mat)
	if stern > 0:
		_tube_bank(root, st, stern, 0.955, 1.0, half_len, half_beam, half_h, mat)


static func _tube_bank(root: Node3D, st: Stations, count: int, t: float, dir: float,
		half_len: float, half_beam: float, half_h: float, mat: Dictionary) -> void:
	var s := st.at(t)
	var z: float = (float(t) - 0.5) * 2.0 * half_len
	var radius := clampf(half_beam * 0.095, 0.13, 0.42)
	radius = minf(radius, half_beam * s.x * 0.44)
	radius = minf(radius, half_h * s.y * 0.4)
	if radius < 0.08:
		return
	var columns := 2 if count >= 4 else count
	var rows := 2 if count >= 4 else 1
	var spacing := radius * 2.0 + clampf(radius * 0.55, 0.07, 0.22)
	var y0 := -half_h * 0.05
	var placed := 0
	for row in rows:
		for col in columns:
			if placed >= count:
				break
			var x := (float(col) - float(columns - 1) * 0.5) * spacing
			var y := y0 + (float(row) - float(rows - 1) * 0.5) * spacing * 0.75
			# Патрубок выступает из обшивки, внутри — тёмное зеркало крышки.
			_cyl(root, radius, 0.18, Vector3(x, y, z + dir * 0.05), mat["hull_dark"],
				Vector3(90.0, 0.0, 0.0), 12)
			_cyl(root, radius * 0.68, 0.05, Vector3(x, y, z + dir * 0.15), mat["rust"],
				Vector3(90.0, 0.0, 0.0), 12)
			_cyl(root, radius * 0.18, 0.08, Vector3(x, y, z + dir * 0.18), mat["brass"],
				Vector3(90.0, 0.0, 0.0), 8)
			placed += 1


## Кормовой киль-плавник: пластина под дейдвудом, защищает винт и руль.
static func _skeg(root: Node3D, st: Stations, half_len: float, half_h: float,
		mat: Dictionary) -> void:
	var bottom := func(t: float) -> float:
		var s := st.at(t)
		return (s.z - s.y) * half_h
	var sections: Array = []
	for t: float in [0.78, 0.90, 0.985]:
		var z: float = (t - 0.5) * 2.0 * half_len
		var drop := 0.0
		if t > 0.80:
			drop = (t - 0.80) / 0.20 * half_h * 0.42
		sections.append({
			"z0": z, "z1": z, "w0": 0.05, "w1": 0.05,
			"y0": bottom.call(t) + 0.02, "y1": bottom.call(t) - drop,
		})
	_loft_box(root, sections, mat["hull_dark"])


## Скуловой киль: узкая лента по скуле, гасит качку на переходе.
static func _bilge_keel(root: Node3D, st: Stations, half_len: float, half_beam: float,
		half_h: float, side: float, mat: Dictionary) -> void:
	var prev := Vector3.ZERO
	for i in 9:
		var t := lerpf(0.22, 0.80, float(i) / 8.0)
		var s := st.at(t)
		var p := Vector3(float(side) * half_beam * s.x * 0.74,
			(s.z - s.y * 0.62) * half_h, (t - 0.5) * 2.0 * half_len)
		if i > 0:
			_rod(root, prev, p, clampf(half_beam * 0.012, 0.03, 0.09), mat["hull_dark"])
		prev = p


## Подробности лодок 1890-х — 1910-х: штевни, люки, грибки вентиляции,
## кнехты, якорь в клюзе, леера вдоль палубы, флагшток. Это то, чего не
## хватало «гладкой сигаре»: масштаб деталей — от габаритов самой лодки.
static func _era_details(root: Node3D, st: Stations, half_len: float, half_beam: float,
		half_h: float, mat: Dictionary, cut: bool, fit := {}) -> void:
	# Детали мельче на малых лодках: кнехт в 0.4 м на 16-метровом Holland —
	# это уже тумба в человеческий рост. Масштаб — от полуширины корпуса.
	var k := clampf(half_beam / 3.2, 0.45, 1.3)
	# Штевни по концам: брус от днища до верхней палубы.
	for t in [0.015, 0.985]:
		var s := st.at(t)
		var z: float = (float(t) - 0.5) * 2.0 * half_len
		var top := (s.z + s.y) * half_h
		var bottom := (s.z - s.y) * half_h
		_box(root, Vector3(0.14 * k, maxf(0.4 * k, top - bottom), 0.45 * k),
			Vector3(0.0, (top + bottom) * 0.5, z), mat["hull_dark"])
	# Палубные люки (горловины с комингсом) — по ним спускались внутрь.
	for lt in [0.20, 0.50, 0.74]:
		var t := float(lt)
		var top := st.top_y(t, half_h)
		var z: float = (t - 0.5) * 2.0 * half_len
		_cyl(root, clampf(half_beam * 0.1, 0.12, 0.5), 0.12 * k,
			Vector3(0.0, top + 0.06 * k, z), mat["deck_dark"], Vector3.ZERO, 10)
		_cyl(root, clampf(half_beam * 0.035, 0.04, 0.16), 0.1 * k,
			Vector3(0.0, top + 0.14 * k, z), mat["brass"], Vector3.ZERO, 8)
	# Вентиляционные грибки и кнехты по бортам.
	for side in [-1.0, 1.0]:
		if cut and side < 0.0:
			continue
		for vt in [0.34, 0.62]:
			var t := float(vt)
			var s := st.at(t)
			var z: float = (t - 0.5) * 2.0 * half_len
			var x := float(side) * half_beam * s.x * 0.55
			var y := (s.z + s.y) * half_h
			_cyl(root, 0.11 * k, 0.2 * k, Vector3(x, y + 0.1 * k, z), mat["hull_dark"],
				Vector3.ZERO, 8)
			_cyl(root, 0.18 * k, 0.07 * k, Vector3(x, y + 0.23 * k, z), mat["hull_dark"],
				Vector3.ZERO, 8)
		for bt in [0.16, 0.86]:
			var t := float(bt)
			var s := st.at(t)
			var z: float = (t - 0.5) * 2.0 * half_len
			var x := float(side) * half_beam * s.x * 0.6
			var y := (s.z + s.y) * half_h + 0.12 * k
			for i in 2:
				_cyl(root, 0.07 * k, 0.2 * k, Vector3(x, y, z + (float(i) * 0.5 - 0.25) * k),
					mat["deck_dark"], Vector3.ZERO, 8)
	# Якорь в носовом клюзе.
	var anchor := st.at(0.06)
	_box(root, Vector3(0.08 * k, 0.7 * k, 0.08 * k),
		Vector3(half_beam * anchor.x * 0.82, anchor.z * half_h, -half_len * 0.88), mat["hull_dark"])
	_box(root, Vector3(0.1 * k, 0.1 * k, 0.5 * k),
		Vector3(half_beam * anchor.x * 0.82, anchor.z * half_h - 0.3 * k, -half_len * 0.88),
		mat["hull_dark"])
	# Леера на носовом и кормовом участках палубы (надстройка в середине).
	if bool(fit.get("railings", true)):
		for side in [-1.0, 1.0]:
			if cut and side < 0.0:
				continue
			_rail_run(root, st, half_len, half_beam, half_h, 0.14, 0.26, side, mat["brass"], k)
			_rail_run(root, st, half_len, half_beam, half_h, 0.72, 0.88, side, mat["brass"], k)
	# Флагшток на корме.
	var stern := st.at(0.97)
	_rod(root, Vector3(0.0, stern.z * half_h, half_len * 0.94),
		Vector3(0.0, stern.z * half_h + 1.6 * k, half_len * 0.94), 0.03 * k, mat["brass"])


## Отрезок леера вдоль борта: стойки и две нитки по обводу.
static func _rail_run(root: Node3D, st: Stations, half_len: float, half_beam: float,
		half_h: float, t0: float, t1: float, side: float, material: Material,
		k := 1.0) -> void:
	var steps := 5
	var prev_top := Vector3.ZERO
	for i in steps + 1:
		var t := lerpf(t0, t1, float(i) / float(steps))
		var s := st.at(t)
		var z: float = (t - 0.5) * 2.0 * half_len
		var x := side * half_beam * s.x * 0.7
		var y := (s.z + s.y) * half_h
		var top := Vector3(x, y + 0.85 * k, z)
		_rod(root, Vector3(x, y, z), top, 0.03 * k, material)
		if i > 0:
			_rod(root, prev_top, top, 0.025 * k, material)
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
			# Высота комнаты — по рубке, а не «минимум 1.2 м»: у Holland VI
			# рубка всего 1 м, и интерьер не должен торчать над ней.
			h = clampf(float(tower.get("height_m", 3.4)) - 0.35, 0.55, 8.0)
			hw = minf(tower_hw, half_beam * 0.85)
			length = maxf(1.5, float(tower.get("length_m", 3.0)) - 0.6)
		_room(root, zc, length, hw, fy, h, mat, cut)
		_props(root, comp, zc, length, hw, fy, h, mat)
		# Трап наверх: у ярусов выше нулевого он соединяет палубы, а не
		# оставляет «этажи» изолированными.
		if int(entry["level"]) > 0:
			var z_start := zc - length * 0.5 + clampf(length * 0.22, 0.55, 1.3)
			_ladder(root, z_start, hw, fy - storey, fy, mat)


## Трап между ярусами: две тетивы, ступени и рамка люка в палубе — по нему
## видно, что этажи связаны, а не нарисованы друг над другом.
static func _ladder(root: Node3D, z: float, hw: float, y_bottom: float, y_top: float,
		mat: Dictionary) -> void:
	var rise := y_top - y_bottom
	if rise < 0.5:
		return
	var run := clampf(rise * 0.5, 0.3, 1.0)
	var half := clampf(hw * 0.25, 0.24, 0.42)
	for side in [-1.0, 1.0]:
		_rod(root, Vector3(float(side) * half, y_bottom, z),
			Vector3(float(side) * half, y_top, z + run), 0.035, mat["brass"])
	var steps := clampi(int(round(rise / 0.26)), 2, 8)
	for i in steps:
		var f := (float(i) + 0.5) / float(steps)
		_box(root, Vector3(half * 2.0 + 0.08, 0.035, 0.18),
			Vector3(0.0, lerpf(y_bottom, y_top, f), lerpf(z, z + run, f)),
			mat["interior_dark"])
	# Рамка люка: вокруг трапа видно проём, а не глухой лист палубы.
	var z_mid := lerpf(z, z + run, 0.5)
	for side in [-1.0, 1.0]:
		_box(root, Vector3(half * 2.0 + 0.3, 0.05, 0.06),
			Vector3(0.0, y_top + 0.02, z_mid + float(side) * 0.26), mat["brass"])
		_box(root, Vector3(0.06, 0.05, 0.58),
			Vector3(float(side) * (half + 0.13), y_top + 0.02, z_mid), mat["brass"])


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
		# Перемычка идёт от верха двери до потолка: в низком ярусе она не
		# должна висеть над палубой выше самого отсека.
		var door_h := minf(1.7, maxf(0.5, room_h - 0.12))
		var lintel_h := maxf(0.0, room_h - door_h)
		if lintel_h > 0.02:
			_box(root, Vector3(door_w, lintel_h, 0.07),
				Vector3(0.0, floor_y + door_h + lintel_h * 0.5, z_bulk), mat["interior_dark"])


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
		half_beam: float, half_h: float, mat: Dictionary, fit := {}) -> Dictionary:
	var root := _node(parent, "RunningGear")
	# Кормовое оперение и винт масштабируются от габаритов: у малой лодки
	# 16 м перья не должны быть размером с её половину.
	var plane_span := clampf(half_beam * 0.55, 0.4, 5.0)
	var plane_chord := clampf(half_len * 0.08, 0.6, 4.0)
	var plane_thick := clampf(half_beam * 0.03, 0.08, 0.4)
	# Вал и дейдвуд.
	_rod(root, Vector3(0.0, 0.0, half_len * 0.55), Vector3(0.0, 0.0, half_len + 0.15),
		clampf(half_beam * 0.03, 0.07, 0.4), mat["hull_dark"])
	# Кронштейны вала: без них винт «висит в воздухе».
	if bool(fit.get("shaft_struts", true)):
		var strut_r := clampf(half_beam * 0.024, 0.045, 0.18)
		for side in [-1.0, 1.0]:
			_rod(root, Vector3(float(side) * half_beam * 0.52, -half_h * 0.30, half_len * 0.78),
				Vector3(0.0, 0.0, half_len * 0.93), strut_r, mat["hull_dark"])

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
	var blade := _blade_mesh(blade_len)
	for i in 3:
		var pivot := Node3D.new()
		pivot.rotation_degrees = Vector3(0.0, 0.0, float(i) * 120.0)
		propeller.add_child(pivot)
		var blade_instance := MeshInstance3D.new()
		blade_instance.mesh = blade
		blade_instance.material_override = mat["brass"]
		pivot.add_child(blade_instance)

	return {"propeller": propeller, "planes": planes, "rudder": rudder}


## Лопасть гребного винта: скрученный по радиусу сужающийся профиль вместо
## плоской коробки. Корень у ступицы, кончик заострён, шаг растёт к концу.
static func _blade_mesh(length: float) -> ArrayMesh:
	var stations := [0.0, 0.28, 0.52, 0.74, 0.90, 1.0]
	var rings: Array[PackedVector3Array] = []
	var axes: Array[Vector3] = []
	for s: float in stations:
		var chord := length * (0.26 + 0.34 * sin(PI * clampf(s * 1.15, 0.0, 1.0)))
		chord = maxf(chord, length * 0.07)
		var thick := length * 0.05 * (1.0 - 0.8 * s)
		var twist := deg_to_rad(14.0 + 30.0 * s)
		var chord_dir := Vector3(sin(twist), 0.0, cos(twist))
		var thick_dir := Vector3(cos(twist), 0.0, -sin(twist))
		var center := Vector3(0.0, length * s, 0.0)
		var lead := center + chord_dir * (chord * 0.5)
		var trail := center - chord_dir * (chord * 0.5)
		rings.append(PackedVector3Array([
			lead - thick_dir * thick, lead + thick_dir * thick,
			trail + thick_dir * thick * 0.35, trail - thick_dir * thick * 0.35,
		]))
		axes.append(center)
	var normals := _ring_normals(rings, true, axes)
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	_emit_loft(tool, rings, normals, true)
	_cap_fan(tool, rings[0], Vector3(0.0, 0.0, 0.0), Vector3.DOWN, false)
	_cap_fan(tool, rings[rings.size() - 1],
		Vector3(0.0, length, 0.0), Vector3.UP, true)
	tool.index()
	return tool.commit()


## Оценка полигонажа корпуса — для панели редактора.
static func triangle_estimate(spec: SubmarineSpec) -> int:
	var half_len := spec.length_m * 0.5
	var samples := clampi(int(round(half_len * 2.0 / HULL_RING_STEP)),
		HULL_RINGS_MIN, HULL_RINGS_MAX) + 1
	var hull := samples * RING_SEGMENTS * 2
	# Надстройка (29 сечений по 16 точек), рубка (8 по 28), площадки.
	var casing := 29 * 16 * 2
	var tower := 8 * 28 * 2
	var plates := 2 * 24 * 4
	return hull + casing + tower + plates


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
