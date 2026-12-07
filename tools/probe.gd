extends SceneTree
## Служебная проба: габариты собранного меша против спеки и интерьер против обвода.
## Запуск: godot --headless --path . --script res://tools/probe.gd
##
## Проверяется и баг «при уменьшении интерьер вылезает из корпуса»: те же
## отсеки ставятся в корпус 80%, 60% и 45% длины, интерьер обязан остаться
## внутри обшивки. Отдельно — переполнение: 20 отсеков в 52-метровой лодке
## должны дать отчёт «не влезают», а не молчаливое сжатие.

var _fails := 0


func _init() -> void:
	for file: String in DirAccess.get_files_at("res://data/subs"):
		if not file.ends_with(".json"):
			continue
		var name := file.get_basename()
		var path := "res://data/subs/%s" % file
		var data: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(path))
		var spec := SubmarineSpec.from_dict(data)
		_check_mesh(name, spec)
		_check_details(name, spec)
		_check_shrunk(name, data)
		_check_overflow(name, data)
		_check_levels(name, data)
	print("РЕЗУЛЬТАТ: %s" % ("PASS" if _fails == 0 else "FAIL (%d)" % _fails))
	quit(1 if _fails > 0 else 0)


func _check(condition: bool, what: String) -> void:
	print(("  OK   " if condition else "  ФЕЙЛ ") + what)
	if not condition:
		_fails += 1


func _check_mesh(name: String, spec: SubmarineSpec) -> void:
	var root := Node3D.new()
	var parts := HullBuilder.build(root, spec)
	var hull: MeshInstance3D = (parts["hull"] as Node3D).get_child(0)
	var aabb := hull.get_aabb()
	_check(absf(aabb.size.z - spec.length_m) < 0.05 and absf(aabb.size.x - spec.beam_m) < 0.05,
		"%s: меш %.2f x %.2f совпадает со спекой %.1f x %.1f" % [
			name, aabb.size.z, aabb.size.x, spec.length_m, spec.beam_m])
	root.free()
	_check_interior(name, spec, "как в спеке")


## Наружные детали (торпедные крышки, киль, кронштейны) не должны улетать
## далеко от обшивки: иначе на модели висят «летающие» патрубки.
func _check_details(name: String, spec: SubmarineSpec) -> void:
	var root := Node3D.new()
	var parts := HullBuilder.build(root, spec)
	var box := _mesh_aabb(parts["details"] as Node3D)
	var half_len := spec.length_m * 0.5
	var half_beam := spec.beam_m * 0.5
	var half_h := spec.height_m * 0.5
	var pad := maxf(0.6, spec.length_m * 0.02)
	var inside := box.position.x >= -half_beam - pad and box.end.x <= half_beam + pad \
		and box.position.z >= -half_len - pad and box.end.z <= half_len + pad \
		and box.position.y >= -half_h - maxf(0.4, spec.height_m * 0.3)
	_check(inside, "%s: детали в габарите обшивки (x %.1f, y %.1f, z %.1f)" % [
		name, box.size.x, box.size.y, box.size.z])
	root.free()


## Уменьшаем корпус, оставляя только отсеки, которым гарантированно хватает места.
func _check_shrunk(name: String, data: Dictionary) -> void:
	for factor: float in [0.8, 0.6, 0.45]:
		var small_data: Dictionary = data.duplicate(true)
		var hull: Dictionary = small_data["hull"]
		hull["length_m"] = float(hull.get("length_m", 50.0)) * factor
		hull["beam_m"] = float(hull.get("beam_m", 6.0)) * factor
		hull["height_m"] = float(hull.get("height_m", 6.0)) * factor
		var comps: Array = small_data.get("compartments", [])
		var keep: Array = []
		var capacity := float(hull["length_m"]) * 0.88
		var used := 0.0
		for comp: Variant in comps:
			var entry: Dictionary = comp
			var length := maxf(1.0, float(entry.get("length_m", 3.0)))
			if used + length > capacity:
				break
			keep.append(entry)
			used += length
		small_data["compartments"] = keep
		var spec := SubmarineSpec.from_dict(small_data)
		_check_interior("%s x%.2f" % [name, factor], spec,
			"уменьшение до %.0f%% (%d отсеков, %.1f м)" % [factor * 100.0, keep.size(), used])


## Переполнение: отсеков больше, чем корпус. Должен быть отчёт, а не сжатие.
func _check_overflow(name: String, data: Dictionary) -> void:
	var packed: Dictionary = data.duplicate(true)
	var comps: Array = packed.get("compartments", [])
	for i in 20:
		comps.append({
			"id": "probe_%d" % i, "kind": "galley", "name": "Камбуз",
			"volume_m3": 8.0, "length_m": 1.8, "level": 0, "center": [0.0, -0.5, 0.0],
		})
	packed["compartments"] = comps
	var spec := SubmarineSpec.from_dict(packed)
	var report := HullBuilder.interior_report(spec)
	_check(not bool(report["fits"]) and not str(report["message"]).is_empty(),
		"%s: 20 лишних отсеков дают отчёт «не влезают» (%.1f из %.1f м)" % [
			name, float(report["used_m"]), float(report["capacity_m"])])


## Многоярусность: отсек на ярусе 1 обязан получить пол выше нижнего яруса.
func _check_levels(name: String, data: Dictionary) -> void:
	var stacked: Dictionary = data.duplicate(true)
	var hull: Dictionary = stacked["hull"]
	hull["height_m"] = maxf(8.0, float(hull.get("height_m", 6.0)))
	var comps: Array = [
		{"id": "low", "kind": "battery_room", "name": "Аккумуляторная", "volume_m3": 30.0,
			"length_m": 4.0, "level": 0, "center": [0.0, -0.5, 0.0]},
		{"id": "high", "kind": "crew_berth", "name": "Кубрик", "volume_m3": 24.0,
			"length_m": 4.2, "level": 1, "center": [0.0, 0.5, 0.0]},
	]
	stacked["compartments"] = comps
	var spec := SubmarineSpec.from_dict(stacked)
	var report := HullBuilder.interior_report(spec)
	var low := {}
	var high := {}
	for entry: Dictionary in report.get("entries", []):
		if int(entry.get("index", -1)) == 0:
			low = entry
		elif int(entry.get("index", -1)) == 1:
			high = entry
	_check(int(report.get("levels", 1)) >= 2 and bool(low.get("fits", false))
		and bool(high.get("fits", false))
		and float(high.get("floor_y", 0.0)) > float(low.get("floor_y", 0.0)),
		"%s: ярус 1 выше яруса 0 (%.2f > %.2f м)" % [name,
			float(high.get("floor_y", 0.0)), float(low.get("floor_y", 0.0))])


## Модель в разрезе: интерьер внутри обшивки по X и Z и не ниже днища.
func _check_interior(name: String, spec: SubmarineSpec, note: String) -> void:
	var root := Node3D.new()
	var parts := HullBuilder.build(root, spec, {}, {"cutaway": true})
	var room := _mesh_aabb(parts["interior"] as Node3D)
	var half_len := spec.length_m * 0.5
	var half_beam := spec.beam_m * 0.5
	var half_h := spec.height_m * 0.5
	var tower_top := half_h + float(HullBuilder.tower_of(spec).get("height_m", 0.0)) + 0.2
	var inside := room.position.x >= -half_beam - 0.06 and room.end.x <= half_beam + 0.06 \
		and room.position.z >= -half_len - 0.06 and room.end.z <= half_len + 0.06 \
		and room.position.y >= -half_h - 0.06 and room.end.y <= tower_top
	_check(inside, "%s: интерьер %.1f x %.1f x %.1f внутри обшивки (%s)" % [
		name, room.size.x, room.size.y, room.size.z, note])
	if not inside:
		print("       границы: x %.2f..%.2f (борт +-%.2f), z %.2f..%.2f (нос/корма +-%.2f), y %.2f..%.2f" % [
			room.position.x, room.end.x, half_beam, room.position.z, room.end.z, half_len,
			room.position.y, room.end.y])
	root.free()


## Габарит всех мешей поддерева (узлы не в дереве — считаем трансформы вручную).
static func _mesh_aabb(node: Node3D, xform := Transform3D.IDENTITY) -> AABB:
	var box := AABB()
	var has := false
	for child: Node in node.get_children():
		if not child is Node3D:
			continue
		var child_3d := child as Node3D
		var t := xform * child_3d.transform
		if child_3d is MeshInstance3D:
			var b: AABB = t * (child_3d as MeshInstance3D).get_aabb()
			box = b if not has else box.merge(b)
			has = true
		var sub := _mesh_aabb(child_3d, t)
		if sub.size != Vector3.ZERO:
			box = sub if not has else box.merge(sub)
			has = true
	return box
