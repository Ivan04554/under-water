extends SceneTree
## Служебная проба: габариты собранного меша против спеки.
## Запуск: godot --headless --path . --script res://tools/probe.gd
## Если меш не совпадает со спекой, ошибка в шпангоутах или масштабе корпуса.
## Второй блок — интерьер разреза: отсеки не должны вылезать за обшивку.

func _init() -> void:
	for name in ["ss_kraken_1", "ss_kraken_2"]:
		var spec := SubmarineSpec.from_file("res://data/subs/%s.json" % name)
		var root := Node3D.new()
		var parts := HullBuilder.build(root, spec)
		var hull: MeshInstance3D = (parts["hull"] as Node3D).get_child(0)
		var aabb := hull.get_aabb()
		print("%s: спека %.1f x %.1f x %.1f, меш %.2f x %.2f x %.2f" % [
			name, spec.length_m, spec.beam_m, spec.height_m,
			aabb.size.z, aabb.size.x, aabb.size.y])
		root.free()

		# Разрез: интерьер должен жить внутри того же обвода.
		var cut_root := Node3D.new()
		var cut_parts := HullBuilder.build(cut_root, spec, {}, {"cutaway": true})
		var room := _mesh_aabb(cut_parts["interior"] as Node3D)
		var tower_h := float(HullBuilder.tower_of(spec).get("height_m", 0.0))
		var fits := room.size.x <= aabb.size.x - 0.2 and room.size.z <= aabb.size.z - 0.2 \
			and room.size.y <= aabb.size.y + tower_h
		print("  интерьер: %.1f x %.1f x %.1f (y %.2f..%.2f) — %s" % [
			room.size.x, room.size.y, room.size.z, room.position.y, room.end.y,
			"влезает" if fits else "ТОРЧИТ ИЗ ОБШИВКИ"])
		var half_h := spec.height_m * 0.5
		if room.position.y < -half_h - 0.05:
			print("  ФЕЙЛ: что-то в интерьере ниже днища на %.2f м" % (-half_h - room.position.y))
		cut_root.free()
	quit()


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
