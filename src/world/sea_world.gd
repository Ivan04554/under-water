class_name SeaWorld
extends Node3D
## Сборка окружения прототипа: свет, туман, поверхность моря, дно и ориентиры.
## Всё создаётся кодом — пока прототип, сцены собирать вручную рано.

const SEA_FLOOR_Y := -140.0
const WATER_SIZE_M := 600.0

var water := WaterVolume.new()
var environment: Environment
var _sun: DirectionalLight3D


func _ready() -> void:
	_build_environment()
	_build_water_surface()
	_build_sea_floor()
	_build_landmarks()


func _build_environment() -> void:
	environment = Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.05, 0.11, 0.16)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.26, 0.40, 0.48)
	environment.ambient_light_energy = 0.9
	environment.fog_enabled = true
	environment.fog_light_color = Color(0.09, 0.21, 0.27)
	environment.fog_density = 0.004
	environment.fog_sky_affect = 0.0

	var world_env := WorldEnvironment.new()
	world_env.name = "WorldEnvironment"
	world_env.environment = environment
	add_child(world_env)

	_sun = DirectionalLight3D.new()
	_sun.name = "Sun"
	_sun.rotation_degrees = Vector3(-42.0, 28.0, 0.0)
	_sun.light_energy = 1.25
	_sun.light_color = Color(0.92, 0.95, 1.0)
	_sun.shadow_enabled = true
	_sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	add_child(_sun)


func _build_water_surface() -> void:
	var plane := PlaneMesh.new()
	plane.size = Vector2(4000.0, 4000.0)
	var surface := MeshInstance3D.new()
	surface.name = "WaterSurface"
	surface.mesh = plane
	surface.position.y = water.surface_y
	surface.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF

	var mat := StandardMaterial3D.new()
	# Цвет задан «на бумаге» вдвое ярче: шум-текстура в среднем снижает альбедо в 2 раза.
	# Вода должна просвечивать: камера погони остаётся над поверхностью, и лодка
	# на 20–30 м видна как тень под водой. 0.94 делало море непрозрачным.
	mat.albedo_color = Color(0.15, 0.46, 0.66, 0.60)
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	mat.roughness = 0.18
	mat.metallic = 0.45
	mat.metallic_specular = 0.85
	mat.emission_enabled = true
	mat.emission = Color(0.02, 0.09, 0.14)
	mat.emission_energy_multiplier = 1.0
	mat.albedo_texture = _noise_texture(11)
	mat.uv1_scale = Vector3(40.0, 40.0, 40.0)
	mat.texture_filter = BaseMaterial3D.TEXTURE_FILTER_NEAREST
	surface.material_override = mat
	add_child(surface)


func _build_sea_floor() -> void:
	var plane := PlaneMesh.new()
	plane.size = Vector2(WATER_SIZE_M * 1.5, WATER_SIZE_M * 1.5)
	var floor_mesh := MeshInstance3D.new()
	floor_mesh.name = "SeaFloor"
	floor_mesh.mesh = plane
	floor_mesh.position.y = SEA_FLOOR_Y
	var sand := _material(Color(0.46, 0.44, 0.32), 0.95)
	sand.albedo_texture = _noise_texture(3)
	sand.uv1_scale = Vector3(24.0, 24.0, 24.0)
	sand.texture_filter = BaseMaterial3D.TEXTURE_FILTER_NEAREST
	floor_mesh.material_override = sand
	add_child(floor_mesh)


func _build_landmarks() -> void:
	# Буи на поверхности и затонувшее судно — чтобы глаз цеплялся за масштаб и движение.
	for i in 6:
		var buoy := MeshInstance3D.new()
		var mesh := CylinderMesh.new()
		mesh.top_radius = 0.5
		mesh.bottom_radius = 0.8
		mesh.height = 2.6
		buoy.mesh = mesh
		buoy.material_override = _material(Color(0.72, 0.18, 0.14), 0.7)
		buoy.position = Vector3(-160.0 + float(i) * 64.0, 0.6, -50.0 + float(i % 2) * 70.0)
		add_child(buoy)

	var wreck := MeshInstance3D.new()
	wreck.name = "Wreck"
	var hull := BoxMesh.new()
	hull.size = Vector3(14.0, 9.0, 92.0)
	wreck.mesh = hull
	wreck.material_override = _material(Color(0.22, 0.20, 0.17), 0.9)
	wreck.position = Vector3(120.0, SEA_FLOOR_Y + 6.0, 40.0)
	wreck.rotation_degrees = Vector3(-6.0, 24.0, 12.0)
	add_child(wreck)

	for i in 5:
		var rock := MeshInstance3D.new()
		var box := BoxMesh.new()
		var size := 6.0 + float(i) * 3.0
		box.size = Vector3(size * 1.6, size, size * 1.2)
		rock.mesh = box
		rock.material_override = _material(Color(0.20, 0.21, 0.18), 0.95)
		rock.position = Vector3(-160.0 + float(i) * 18.0, SEA_FLOOR_Y + size * 0.4, -170.0 + float(i) * 45.0)
		rock.rotation_degrees = Vector3(0.0, float(i) * 37.0, 0.0)
		add_child(rock)


## Туман и свет подстраиваются под глубину лодки: чем глубже, тем темнее и плотнее.
## Глубину берём у лодки, а не у камеры: в режимах погони и обзора сверху камера
## висит над водой, и по ней туман никогда бы не включился.
func update_for_depth(depth_m: float) -> void:
	if environment == null:
		return
	var t := clampf(depth_m / 120.0, 0.0, 1.0)
	environment.fog_density = lerpf(0.005, 0.035, t)
	environment.fog_light_color = Color(0.09, 0.21, 0.27).lerp(Color(0.02, 0.05, 0.08), t)
	environment.background_color = Color(0.05, 0.11, 0.16).lerp(Color(0.02, 0.04, 0.06), t)
	_sun.light_energy = lerpf(1.25, 0.35, t)


static func _material(color: Color, roughness := 0.8) -> StandardMaterial3D:
	var mat := StandardMaterial3D.new()
	mat.albedo_color = color
	mat.roughness = roughness
	return mat


## Бесшовный шум-текст 128x128: даёт «фактуру» поверхности без внешних ассетов.
static func _noise_texture(seed_value: int) -> NoiseTexture2D:
	var noise := FastNoiseLite.new()
	noise.noise_type = FastNoiseLite.TYPE_SIMPLEX_SMOOTH
	noise.seed = seed_value
	noise.frequency = 0.02
	noise.fractal_octaves = 3
	var texture := NoiseTexture2D.new()
	texture.width = 128
	texture.height = 128
	texture.seamless = true
	texture.generate_mipmaps = false
	texture.noise = noise
	return texture
