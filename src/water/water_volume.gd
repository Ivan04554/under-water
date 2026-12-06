class_name WaterVolume
extends RefCounted
## Внешняя вода — это ПОЛЕ, а не жидкость.
## Даёт высоту поверхности, глубину, давление, плотность.
## Затопление отсеков живёт в отдельной системе (FloodModel) — не путать эти две "воды".

const SEA_LEVEL_EPSILON := 0.001

var density_kg_m3 := 1025.0
var gravity := 9.81
var surface_y := 0.0

## Волны — только визуально-тактильные: амплитуда, длина, скорость. 0 = штиль.
var wave_amplitude_m := 0.0
var wave_length_m := 48.0
var wave_speed_mps := 2.4


func surface_height_at(x: float, z: float) -> float:
	if wave_amplitude_m <= 0.0:
		return surface_y
	var k := TAU / wave_length_m
	var t := float(Time.get_ticks_msec()) * 0.001
	return surface_y + wave_amplitude_m * (
		sin(x * k - t * wave_speed_mps * k) * 0.6
		+ cos(z * k * 1.37 + t * 0.7) * 0.4
	)


func depth_at(world_position: Vector3) -> float:
	return surface_height_at(world_position.x, world_position.z) - world_position.y


func is_submerged(world_position: Vector3) -> bool:
	return depth_at(world_position) > SEA_LEVEL_EPSILON


## Гидростатическое давление, Па (избыточное над атмосферным).
func pressure_at(world_position: Vector3) -> float:
	return maxf(0.0, depth_at(world_position)) * density_kg_m3 * gravity


func buoyant_force(volume_m3: float) -> float:
	return volume_m3 * density_kg_m3 * gravity
