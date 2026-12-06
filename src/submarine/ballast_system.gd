class_name BallastSystem
extends RefCounted
## Балластные цистерны + запас сжатого воздуха.
## Заполнение — это масса, а не объём: именно она даёт инерцию погружения и осадку.

class Tank:
	var id := ""
	var volume_m3 := 10.0
	var center := Vector3.ZERO
	var fill := 0.0          # 0..1, текущее заполнение
	var target := 0.0        # 0..1, куда качаем

	func water_m3() -> float:
		return volume_m3 * fill

	func water_kg(density: float) -> float:
		return water_m3() * density


var tanks: Array[Tank] = []
var vent_m3s := 12.0
var blow_m3s := 9.0
var trim_pump_m3s := 0.2
var air := 100.0
var air_capacity := 100.0
var air_per_m3 := 0.45
var emergency := false


func setup(spec: SubmarineSpec) -> void:
	tanks.clear()
	for raw: Dictionary in spec.ballast_tanks:
		var tank := Tank.new()
		tank.id = str(raw["id"])
		tank.volume_m3 = float(raw["volume_m3"])
		tank.center = raw["center"]
		tanks.append(tank)
	vent_m3s = spec.ballast_vent_m3s
	blow_m3s = spec.ballast_blow_m3s
	trim_pump_m3s = spec.trim_pump_m3s
	air_capacity = spec.air_capacity
	air = spec.air_capacity
	air_per_m3 = spec.air_per_m3


func tick(delta: float) -> void:
	for tank: Tank in tanks:
		var want := tank.target
		var current := tank.fill
		if is_equal_approx(current, want):
			continue
		if want > current:
			# Заполнение через кингстоны: бесплатно, но медленнее, чем продувка.
			var rate := vent_m3s * delta / tank.volume_m3
			tank.fill = minf(want, current + rate)
		else:
			# Продувка: быстро, но тратит сжатый воздух.
			var rate_m3s := blow_m3s
			if emergency:
				rate_m3s *= 2.5
			if air <= 0.0:
				rate_m3s = trim_pump_m3s  # воздух кончился — только помпа
			var delta_m3 := minf((current - want) * tank.volume_m3, rate_m3s * delta)
			if rate_m3s > trim_pump_m3s:
				air = maxf(0.0, air - delta_m3 * air_per_m3)
			tank.fill = maxf(want, current - delta_m3 / tank.volume_m3)


func water_mass_kg(density: float) -> float:
	var total := 0.0
	for tank: Tank in tanks:
		total += tank.water_kg(density)
	return total


func water_volume_m3() -> float:
	var total := 0.0
	for tank: Tank in tanks:
		total += tank.water_m3()
	return total


func capacity_m3() -> float:
	var total := 0.0
	for tank: Tank in tanks:
		total += tank.volume_m3
	return total


func fill_fraction() -> float:
	var capacity := capacity_m3()
	return water_volume_m3() / capacity if capacity > 0.0 else 0.0


func air_fraction() -> float:
	return air / air_capacity if air_capacity > 0.0 else 0.0


func set_all_targets(value: float) -> void:
	for tank: Tank in tanks:
		tank.target = clampf(value, 0.0, 1.0)
	emergency = false


func flood_all() -> void:
	set_all_targets(1.0)


func blow_all() -> void:
	set_all_targets(0.0)


func emergency_blow() -> void:
	set_all_targets(0.0)
	emergency = true


## Медленная подкачка/откачка трим-цистерны — то, чем капитан ловит дифферент.
func trim(delta_volume_m3: float) -> void:
	for tank: Tank in tanks:
		if tank.id == "trim":
			tank.target = clampf(tank.target + delta_volume_m3 / tank.volume_m3, 0.0, 1.0)
			return


func recharge_air(delta: float, rate: float) -> void:
	air = minf(air_capacity, air + rate * delta)
