class_name FloodModel
extends RefCounted
## Затопление отсеков. Это ВНУТРЕННЯЯ вода — отдельная от WaterVolume (внешнее поле).
## Для прототипа: объём воды на отсек, скорость течи, откачка. Сетка клеток — следующий шаг.

class Compartment:
	var id := ""
	var display_name := ""
	var volume_m3 := 30.0
	var center := Vector3.ZERO
	var water_m3 := 0.0
	var leak_m3s := 0.0

	func fill_fraction() -> float:
		return clampf(water_m3 / volume_m3, 0.0, 1.0)

	func is_breached() -> bool:
		return leak_m3s > 0.0


var compartments: Array[Compartment] = []
var pump_m3s := 0.12


func setup(spec: SubmarineSpec) -> void:
	compartments.clear()
	for raw: Dictionary in spec.compartments:
		var comp := Compartment.new()
		comp.id = str(raw["id"])
		comp.display_name = str(raw["name"])
		comp.volume_m3 = float(raw["volume_m3"])
		comp.center = raw["center"]
		compartments.append(comp)
	pump_m3s = maxf(0.01, spec.trim_pump_m3s)


func tick(delta: float) -> void:
	for comp: Compartment in compartments:
		if comp.leak_m3s > 0.0:
			comp.water_m3 = minf(comp.volume_m3, comp.water_m3 + comp.leak_m3s * delta)


## Пробоина: отсек принимает воду с заданной скоростью.
func breach(compartment_id: String, leak_m3s: float) -> void:
	for comp: Compartment in compartments:
		if comp.id == compartment_id:
			comp.leak_m3s = maxf(0.0, leak_m3s)


func breach_all(leak_m3s: float) -> void:
	for comp: Compartment in compartments:
		comp.leak_m3s = maxf(0.0, leak_m3s)


func repair(compartment_id: String) -> void:
	breach(compartment_id, 0.0)


## Откачка: забираем воду из самого полного отсека (в прототипе — одна помпа).
func pump(delta: float, rate_scale := 1.0) -> void:
	var worst: Compartment = null
	for comp: Compartment in compartments:
		if comp.water_m3 > 0.0 and (worst == null or comp.water_m3 > worst.water_m3):
			worst = comp
	if worst == null:
		return
	worst.water_m3 = maxf(0.0, worst.water_m3 - pump_m3s * rate_scale * delta)


func water_volume_m3() -> float:
	var total := 0.0
	for comp: Compartment in compartments:
		total += comp.water_m3
	return total


func water_mass_kg(density: float) -> float:
	return water_volume_m3() * density


func worst_fill_fraction() -> float:
	var worst := 0.0
	for comp: Compartment in compartments:
		worst = maxf(worst, comp.fill_fraction())
	return worst


func is_breached() -> bool:
	for comp: Compartment in compartments:
		if comp.is_breached():
			return true
	return false
