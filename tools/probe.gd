extends SceneTree
## Служебная проба: габариты собранного меша против спеки.
## Запуск: godot --headless --path . --script res://tools/probe.gd
## Если меш не совпадает со спекой, ошибка в шпангоутах или масштабе корпуса.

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
	quit()
