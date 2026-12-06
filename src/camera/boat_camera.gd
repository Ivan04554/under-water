class_name BoatCamera
extends Camera3D
## Камера капитана: 0 — погоня снаружи, 1 — "мостик" из рубки, 2 — сверху.

var target: Node3D
var mode := 0

var chase_distance := 42.0
var chase_height := 11.0
var chase_side := 19.0
var _smooth_position := Vector3.ZERO
var _initialized := false


func _ready() -> void:
	fov = 62.0
	near = 0.1
	far = 900.0


func set_target(node: Node3D) -> void:
	target = node
	_initialized = false


func toggle_mode() -> void:
	mode = (mode + 1) % 3
	_initialized = false


func _physics_process(delta: float) -> void:
	if target == null:
		return
	var xf := target.global_transform
	var desired := xf.origin
	var look := xf.origin
	match mode:
		0:
			# Три четверти сзади: так корпус читается в длину, а не в точку.
			desired = xf.origin + xf.basis.z * chase_distance + xf.basis.x * chase_side + Vector3.UP * chase_height
			look = xf.origin - xf.basis.z * 6.0 + Vector3.UP * 2.0
		1:
			# Стоим на носовом краю мостика: перед нами палуба, бак и море.
			# Камеру поднимаем над срезом рубки (иначе в кадре её тёмная масса)
			# и наклоняем вниз, чтобы была видна палуба, а не пустой горизонт.
			desired = xf * Vector3(0.0, 9.0, -8.6)
			look = desired - xf.basis.z * 60.0 - Vector3.UP * 12.0
		_:
			desired = xf.origin + Vector3.UP * 80.0 + xf.basis.z * 35.0
			look = xf.origin
	if not _initialized:
		_smooth_position = desired
		_initialized = true
	var blend := 1.0 - exp(-delta * 4.5) if mode != 1 else 1.0
	_smooth_position = _smooth_position.lerp(desired, blend)
	global_position = _smooth_position
	if global_position.distance_to(look) > 0.5:
		look_at(look, Vector3.UP)
