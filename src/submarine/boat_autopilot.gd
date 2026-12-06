class_name BoatAutopilot
extends RefCounted
## Автопилоты глубины и курса.
##
## Глубина — каскад из двух контуров, как на реальной лодке:
##   ошибка глубины -> желаемая вертикальная скорость -> желаемый дифферент -> рули.
## Так рули не «задирают» лодку на 40°, а держат дифферент в разумных пределах,
## а на малом ходу автопилот честно бесполезен: погружение делает балласт.

var depth_enabled := false
var course_enabled := false

var target_depth_m := 20.0
var target_heading_rad := 0.0

# Контур глубины -> скорость (м/с на метр ошибки) и её предел.
var depth_rate_gain := 0.06
var max_climb_rate_mps := 1.0
# Контур скорости -> дифферент (градусы на 1 м/с ошибки) и его предел.
var pitch_gain_deg := 15.0
var max_pitch_deg := 12.0
# Контур дифферента -> рули.
var pitch_kp := 0.16
var pitch_kd := 0.05
# Контур курса -> вертикальный руль.
var heading_kp := 1.6
var heading_kd := 2.0


func setup(spec: SubmarineSpec) -> void:
	depth_rate_gain = spec.depth_rate_gain
	max_climb_rate_mps = spec.max_climb_rate_mps
	pitch_gain_deg = spec.pitch_gain_deg
	max_pitch_deg = spec.max_pitch_deg
	pitch_kp = spec.pitch_kp
	pitch_kd = spec.pitch_kd
	heading_kp = spec.heading_kp
	heading_kd = spec.heading_kd


func toggle_depth() -> void:
	depth_enabled = not depth_enabled


func toggle_course() -> void:
	course_enabled = not course_enabled


func update(
	depth_m: float,
	vertical_speed_mps: float,
	pitch_deg: float,
	pitch_rate_deg_s: float,
	heading_rad: float,
	yaw_rate_y: float,
	speed_mps: float
) -> Dictionary:
	var planes := 0.0
	var rudder := 0.0
	if depth_enabled:
		var error := target_depth_m - depth_m
		var want_rate := clampf(error * depth_rate_gain, -max_climb_rate_mps, max_climb_rate_mps)
		# На малом ходу рули почти не работают — не требуем от них невозможного.
		var authority := clampf(speed_mps / 4.0, 0.2, 1.0)
		var want_pitch := clampf(
			(want_rate - vertical_speed_mps) * pitch_gain_deg * authority,
			-max_pitch_deg,
			max_pitch_deg)
		# Положительная команда рулей = сила вверх на корме = дифферент на нос.
		planes = clampf((pitch_deg - want_pitch) * pitch_kp + pitch_rate_deg_s * pitch_kd, -1.0, 1.0)
	if course_enabled:
		var heading_error := wrapf(target_heading_rad - heading_rad, -PI, PI)
		rudder = clampf(heading_kp * heading_error + heading_kd * yaw_rate_y, -1.0, 1.0)
	return {"planes": planes, "rudder": rudder}

