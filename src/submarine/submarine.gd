class_name Submarine
extends RigidBody3D
## Физика подводной лодки. Силы считаем сами, Godot отвечает только за интегрирование
## и столкновения (gravity_scale = 0, свой вес и своя плавучесть).
##
## Оси (Godot): +X — правый борт, +Y — вверх, -Z — нос. Масштаб 1 unit = 1 м.
## Плавучесть считается по "срезам" корпуса: так бесплатно получаются дифферент
## и продольная остойчивость, а поперечная — через метацентрический момент (GM).

const GRAVITY := 9.81

var spec: SubmarineSpec
var water: WaterVolume
var ballast := BallastSystem.new()
var flood := FloodModel.new()
var autopilot := BoatAutopilot.new()

# Команды (их выставляет игрок или сценарий), -1..1 / 0..1
var throttle_target := 0.0
var throttle := 0.0
var rudder_cmd := 0.0
var planes_cmd := 0.0

var _slice_pos: Array[Vector3] = []
var _slice_volume_m3: Array[float] = []
var _slice_half_height: Array[float] = []
var _crushed := false
var pump_active := false

# Подвижные части модели (оживают от команд, но физику не трогают).
var _propeller: Node3D
var _planes_visual: Node3D
var _rudder_visual: Node3D
var _propeller_angle := 0.0

signal hull_crushed(depth_m: float)


func _ready() -> void:
	if spec == null:
		spec = SubmarineSpec.from_file()
	if water == null:
		water = WaterVolume.new()
	ballast.setup(spec)
	flood.setup(spec)
	autopilot.setup(spec)

	mass = maxf(1.0, spec.dry_mass_kg)
	gravity_scale = 0.0
	linear_damp = 0.0
	angular_damp = 0.0
	can_sleep = false
	linear_damp_mode = RigidBody3D.DAMP_MODE_REPLACE
	angular_damp_mode = RigidBody3D.DAMP_MODE_REPLACE
	_build_collision()
	_build_slices()
	_build_visual()


func _build_collision() -> void:
	var shape := CapsuleShape3D.new()
	shape.radius = spec.beam_m * 0.5
	shape.height = maxf(spec.length_m * 0.92, shape.radius * 2.0 + 0.1)
	var collision := CollisionShape3D.new()
	collision.name = "HullShape"
	collision.shape = shape
	collision.rotation_degrees = Vector3(90.0, 0.0, 0.0)  # капсула вдоль Z
	add_child(collision)


func _build_slices() -> void:
	_slice_pos.clear()
	_slice_volume_m3.clear()
	_slice_half_height.clear()
	var count := spec.slice_count
	var weights := PackedFloat32Array()
	var weight_sum := 0.0
	for i in count:
		var t := (float(i) + 0.5) / float(count)
		var w := sqrt(maxf(0.0, 1.0 - pow(2.0 * t - 1.0, 2.0)))  # эллиптический профиль
		weights.append(w)
		weight_sum += w
	if weight_sum <= 0.0:
		weight_sum = 1.0
	for i in count:
		var t := (float(i) + 0.5) / float(count)
		var z := (t - 0.5) * spec.length_m  # t=0 -> нос (-Z)
		var w := weights[i]
		_slice_pos.append(Vector3(0.0, 0.0, z))
		_slice_volume_m3.append(spec.volume_m3 * w / weight_sum)
		_slice_half_height.append(spec.height_m * 0.5 * w)
	_validate_slices()


func _validate_slices() -> void:
	# Проверка целостности модели: сумма объёмов срезов должна совпадать с объёмом корпуса.
	var total := 0.0
	for volume: float in _slice_volume_m3:
		total += volume
	if absf(total - spec.volume_m3) > maxf(0.5, spec.volume_m3 * 0.01):
		push_warning("Submarine: сумма объёмов срезов %.1f != объёма корпуса %.1f" % [total, spec.volume_m3])


# --- Внешний вид (низкополигональный, PSX-стиль; физику не трогает) ---

func _build_visual() -> void:
	var visual := Node3D.new()
	visual.name = "Visual"
	add_child(visual)

	var iron := _make_material(Color(0.30, 0.32, 0.35), 0.72, 0.30)
	var iron_dark := _make_material(Color(0.16, 0.17, 0.19), 0.80, 0.25)
	var deck := _make_material(Color(0.34, 0.33, 0.28), 0.88, 0.10)
	var rust := _make_material(Color(0.48, 0.29, 0.18), 0.92, 0.05)
	var brass := _make_material(Color(0.66, 0.51, 0.20), 0.42, 0.70)

	var half_length := spec.length_m * 0.5
	var half_height := spec.height_m * 0.5
	var half_beam := spec.beam_m * 0.5

	# Корпус: капсула вдоль Z, сечение вытянуто по высоте.
	var hull_mesh := CapsuleMesh.new()
	hull_mesh.radius = half_beam
	hull_mesh.height = spec.length_m
	hull_mesh.radial_segments = 12
	hull_mesh.rings = 5
	var hull := MeshInstance3D.new()
	hull.name = "Hull"
	hull.mesh = hull_mesh
	hull.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	hull.scale = Vector3(1.0, 1.0, spec.height_m / spec.beam_m)
	hull.material_override = iron
	visual.add_child(hull)

	# Палуба-надстройка и ограждение.
	_add_box(visual, Vector3(half_beam * 1.1, 1.0, spec.length_m * 0.72),
		Vector3(0.0, half_height - 0.55, 0.0), deck)
	_add_box(visual, Vector3(half_beam * 1.15, 0.22, spec.length_m * 0.72),
		Vector3(0.0, half_height + 0.05, 0.0), iron_dark)

	# Рубка с ходовым мостиком и иллюминатором.
	_add_box(visual, Vector3(2.9, 2.6, 8.5), Vector3(0.0, half_height + 1.6, -2.0), iron)
	_add_box(visual, Vector3(3.3, 0.35, 9.2), Vector3(0.0, half_height + 2.95, -2.0), deck)
	_add_box(visual, Vector3(1.5, 0.8, 0.3), Vector3(0.0, half_height + 2.0, -6.3), brass)
	_add_box(visual, Vector3(0.35, 0.35, 6.0), Vector3(0.0, half_height + 3.2, -2.0), rust)

	# Перископ и антенна.
	var periscope := CylinderMesh.new()
	periscope.top_radius = 0.15
	periscope.bottom_radius = 0.22
	periscope.height = 3.4
	periscope.radial_segments = 8
	var scope := MeshInstance3D.new()
	scope.mesh = periscope
	scope.position = Vector3(0.0, half_height + 4.6, -3.6)
	scope.material_override = brass
	visual.add_child(scope)

	# Кормовые горизонтальные рули (ходят от команды).
	_planes_visual = Node3D.new()
	_planes_visual.name = "PlanesVisual"
	_planes_visual.position = Vector3(0.0, 0.0, spec.planes_center.z)
	visual.add_child(_planes_visual)
	for side in [-1.0, 1.0]:
		_add_box(_planes_visual, Vector3(3.4, 0.25, 4.0),
			Vector3(float(side) * (half_beam + 1.5), 0.0, 0.0), deck)

	# Вертикальный руль.
	_rudder_visual = Node3D.new()
	_rudder_visual.name = "RudderVisual"
	_rudder_visual.position = Vector3(0.0, 0.0, spec.rudder_center.z + 1.5)
	visual.add_child(_rudder_visual)
	_add_box(_rudder_visual, Vector3(0.30, 5.2, 4.2), Vector3.ZERO, deck)

	# Гребной винт.
	_propeller = Node3D.new()
	_propeller.name = "Propeller"
	_propeller.position = Vector3(0.0, 0.0, half_length + 0.5)
	visual.add_child(_propeller)
	var hub := CylinderMesh.new()
	hub.top_radius = 0.45
	hub.bottom_radius = 0.6
	hub.height = 1.3
	hub.radial_segments = 8
	var hub_instance := MeshInstance3D.new()
	hub_instance.mesh = hub
	hub_instance.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	hub_instance.material_override = brass
	_propeller.add_child(hub_instance)
	for i in 3:
		var blade := MeshInstance3D.new()
		var blade_mesh := BoxMesh.new()
		blade_mesh.size = Vector3(0.35, 2.4, 1.1)
		blade.mesh = blade_mesh
		blade.position = Vector3(0.0, 1.2, 0.0)
		blade.rotation_degrees = Vector3(18.0, 0.0, 0.0)
		blade.material_override = brass
		var blade_pivot := Node3D.new()
		blade_pivot.rotation_degrees = Vector3(0.0, 0.0, float(i) * 120.0)
		blade_pivot.add_child(blade)
		_propeller.add_child(blade_pivot)

	# Носовая скула — чтобы нос читался на фоне корпуса.
	_add_box(visual, Vector3(half_beam * 0.9, 0.4, 5.0), Vector3(0.0, -half_height * 0.55, -half_length + 6.0), rust)


func _add_box(parent: Node3D, size: Vector3, position: Vector3, material: StandardMaterial3D) -> MeshInstance3D:
	var mesh := BoxMesh.new()
	mesh.size = size
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.position = position
	instance.material_override = material
	parent.add_child(instance)
	return instance


static func _make_material(color: Color, roughness: float, metallic: float) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = color
	material.roughness = roughness
	material.metallic = metallic
	return material


# --- Состояние для HUD и автопилота ---

func depth_m() -> float:
	return water.depth_at(global_position)


func forward_vector() -> Vector3:
	return -global_transform.basis.z


func vertical_speed_mps() -> float:
	## Положительно — всплытие, отрицательно — погружение.
	return linear_velocity.y


func forward_speed_mps() -> float:
	return (-global_transform.basis.z).dot(linear_velocity)


func speed_knots() -> float:
	return linear_velocity.length() * 1.94384


func pitch_deg() -> float:
	return rad_to_deg(asin(clampf(forward_vector().y, -1.0, 1.0)))


func roll_deg() -> float:
	return rad_to_deg(asin(clampf(global_transform.basis.x.y, -1.0, 1.0)))


func heading_deg() -> float:
	var fwd := forward_vector()
	return fposmod(rad_to_deg(atan2(fwd.x, -fwd.z)), 360.0)


func heading_rad() -> float:
	var fwd := forward_vector()
	return atan2(fwd.x, -fwd.z)


func displacement_kg() -> float:
	return water.density_kg_m3 * spec.volume_m3


## Сколько объёма корпуса реально под водой (с учётом дифферента и положения у поверхности).
func submerged_volume_m3() -> float:
	var total := 0.0
	var xf := global_transform
	for i in _slice_pos.size():
		var half_height: float = maxf(_slice_half_height[i], 0.01)
		var depth := water.depth_at(xf * _slice_pos[i])
		if depth <= -half_height:
			continue
		total += _slice_volume_m3[i] * segment_area_fraction(clampf(depth / half_height, -1.0, 1.0))
	return total


## Остаточная плавучесть: >0 — лодка всплывает, <0 — тонет. В килограммах.
func reserve_buoyancy_kg() -> float:
	return submerged_volume_m3() * water.density_kg_m3 - total_weight_kg()


func total_weight_kg() -> float:
	return spec.dry_mass_kg + ballast.water_mass_kg(water.density_kg_m3) + flood.water_mass_kg(water.density_kg_m3)


# --- Команды ---

func set_throttle(value: float) -> void:
	throttle_target = clampf(value, -spec.max_reverse_fraction, 1.0)


func adjust_throttle(step: float) -> void:
	set_throttle(throttle_target + step)


func set_rudder(value: float) -> void:
	rudder_cmd = clampf(value, -1.0, 1.0)


func set_planes(value: float) -> void:
	planes_cmd = clampf(value, -1.0, 1.0)


func flood_main_ballast() -> void:
	ballast.flood_all()


func blow_main_ballast() -> void:
	ballast.blow_all()


func emergency_blow() -> void:
	ballast.emergency_blow()


func set_pump(active: bool) -> void:
	pump_active = active


func damage(compartment_id: String, leak_m3s: float) -> void:
	flood.breach(compartment_id, leak_m3s)


func repair(compartment_id: String) -> void:
	flood.repair(compartment_id)


# --- Главный физический шаг ---

func _integrate_forces(state: PhysicsDirectBodyState3D) -> void:
	var dt := state.step
	var xf := state.transform
	var basis := xf.basis
	var up := basis.y
	var forward := -basis.z
	var right := basis.x
	var velocity := state.linear_velocity
	var angular := state.angular_velocity
	var density := water.density_kg_m3
	var g := water.gravity

	# --- Корабельные системы ---
	ballast.tick(dt)
	flood.tick(dt)
	if pump_active:
		flood.pump(dt)
	if depth_m() < 1.0:
		ballast.recharge_air(dt, 1.2)
	throttle = move_toward(throttle, throttle_target, dt / maxf(0.2, spec.spool_time_s))

	# --- Автопилот перекрывает команды на рули ---
	if autopilot.depth_enabled or autopilot.course_enabled:
		var angular_body := basis.transposed() * angular
		var cmd := autopilot.update(
			depth_m(),
			linear_velocity.y,
			pitch_deg(),
			rad_to_deg(angular_body.x),
			heading_rad(),
			angular_body.y,
			velocity.length())
		if autopilot.depth_enabled:
			planes_cmd = cmd["planes"]
		if autopilot.course_enabled:
			rudder_cmd = cmd["rudder"]

	# --- Вес: корпус в центр масс, балласт и вода - в свои точки (отсюда дифферент) ---
	state.apply_central_force(Vector3.DOWN * spec.dry_mass_kg * g)
	for tank: BallastSystem.Tank in ballast.tanks:
		var tank_mass := tank.water_kg(density)
		if tank_mass > 0.0:
			state.apply_force(Vector3.DOWN * tank_mass * g, basis * tank.center)
	for comp: FloodModel.Compartment in flood.compartments:
		if comp.water_m3 > 0.0:
			state.apply_force(Vector3.DOWN * comp.water_m3 * density * g, basis * comp.center)

	# --- Плавучесть по срезам корпуса ---
	for i in _slice_pos.size():
		var body_point: Vector3 = _slice_pos[i]
		var half_height: float = maxf(_slice_half_height[i], 0.01)
		var world_point := xf * body_point
		var depth := water.depth_at(world_point)
		if depth <= -half_height:
			continue
		var u := clampf(depth / half_height, -1.0, 1.0)
		var submerged := segment_area_fraction(u)
		if submerged <= 0.0:
			continue
		var volume: float = _slice_volume_m3[i] * submerged
		state.apply_force(Vector3.UP * volume * density * g, basis * body_point)

	# --- Сопротивление воды (квадратичное, разные коэффициенты по осям) ---
	var v_body := basis.transposed() * velocity
	state.apply_central_force(basis * Vector3(
		-signf(v_body.x) * spec.drag_lateral * v_body.x * v_body.x,
		-signf(v_body.y) * spec.drag_vertical * v_body.y * v_body.y,
		-signf(v_body.z) * spec.drag_forward * v_body.z * v_body.z
	))

	# --- Демпфирование вращения (гидродинамика в грубом виде) ---
	# Коэффициенты заданы как «момент на рад/с при скорости 1 м/с»: быстро идущий корпус
	# гасит вращение сильнее, и это автоматически согласует рули (сила ~ v²) с демпфером (~ v).
	var w_body := basis.transposed() * angular
	var speed_scale := maxf(velocity.length(), 0.5)
	state.apply_torque(basis * Vector3(
		-spec.damping_pitch * speed_scale * w_body.x,
		-spec.damping_yaw * speed_scale * w_body.y,
		-spec.damping_roll * w_body.z
	))

	# --- Поперечная остойчивость: метацентрический момент m*g*GM ---
	var align := up.cross(Vector3.UP)
	var roll_torque := forward * align.dot(forward) * (spec.dry_mass_kg * g * spec.metacentric_height_m)
	state.apply_torque(roll_torque)

	# --- Движитель ---
	var thrust := thrust_curve(throttle) * spec.max_thrust_n
	state.apply_force(forward * thrust, basis * spec.propulsion_center)

	# --- Кормовые горизонтальные рули (глубина) ---
	var forward_speed := -v_body.z
	var dynamic_pressure := 0.5 * density * forward_speed * forward_speed
	var plane_force := dynamic_pressure * spec.planes_area_m2 * sin(planes_cmd * spec.planes_max_angle_rad) \
		* spec.planes_authority * signf(forward_speed)
	state.apply_force(up * plane_force, basis * spec.planes_center)

	# --- Вертикальный руль (курс) ---
	var rudder_force := dynamic_pressure * spec.rudder_area_m2 * sin(rudder_cmd * spec.rudder_max_angle_rad) \
		* spec.rudder_authority * signf(forward_speed)
	state.apply_force(-right * rudder_force, basis * spec.rudder_center)

	# --- Оживляем модель: винт и рули повторяют команды ---
	_propeller_angle = wrapf(_propeller_angle + throttle * dt * 9.0, 0.0, TAU)
	if _propeller != null:
		_propeller.rotation.z = _propeller_angle
	if _planes_visual != null:
		_planes_visual.rotation.x = -planes_cmd * spec.planes_max_angle_rad
	if _rudder_visual != null:
		_rudder_visual.rotation.y = -rudder_cmd * spec.rudder_max_angle_rad

	# --- Прочность корпуса ---
	if not _crushed and depth_m() > spec.crush_depth_m:
		_crushed = true
		flood.breach_all(0.9)
		hull_crushed.emit(depth_m())


func thrust_curve(value: float) -> float:
	if value >= 0.0:
		return pow(clampf(value, 0.0, 1.0), 1.35)
	return value * spec.max_reverse_fraction


## Доля площади круга/эллипса ниже хорды на высоте u (u=-1 дно, +1 верх).
static func segment_area_fraction(u: float) -> float:
	var uu := clampf(u, -1.0, 1.0)
	return (acos(-uu) + uu * sqrt(maxf(0.0, 1.0 - uu * uu))) / PI

