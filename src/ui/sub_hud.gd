class_name SubHud
extends CanvasLayer
## Отладочный HUD прототипа. Рисуется в 320x180 вместе с миром (пиксельная эстетика),
## поэтому шрифт маленький. Настоящий пиксельный шрифт с кириллицей — следующий шаг.
##
## Верхняя строка — текущий приказ (телеграф, руль, глубина), как журнал команд в SH3.

const FONT_SIZE := 8

var sub: Submarine
var orders: BoatOrders
var _stats: Label
var _help: Label
var _help_visible := true


func _ready() -> void:
	layer = 10
	_stats = _make_label(Vector2(4, 3))
	_help = _make_label(Vector2(4, 136))


func bind(submarine: Submarine, boat_orders: BoatOrders = null) -> void:
	sub = submarine
	orders = boat_orders


func _make_label(pos: Vector2) -> Label:
	var label := Label.new()
	label.position = pos
	label.add_theme_font_size_override("font_size", FONT_SIZE)
	label.add_theme_color_override("font_color", Color(0.72, 0.96, 0.82))
	label.add_theme_color_override("font_shadow_color", Color(0.0, 0.0, 0.0, 0.85))
	label.add_theme_constant_override("shadow_offset_x", 1)
	label.add_theme_constant_override("shadow_offset_y", 1)
	add_child(label)
	return label


func toggle_help() -> void:
	_help_visible = not _help_visible
	_help.visible = _help_visible


func _process(_delta: float) -> void:
	if sub == null:
		return
	var leak := "нет"
	if sub.flood.is_breached():
		leak = "ТЕЧЬ в отсеке!"
	_stats.text = "\n".join([
		"%s" % sub.spec.display_name,
		"приказ: %s" % (orders.status_line() if orders != null else "—"),
		"глуб %5.1f м   цель %5.1f" % [sub.depth_m(), sub.autopilot.target_depth_m],
		"ход  %5.1f уз  тяга %3d%%" % [sub.speed_knots(), int(round(sub.throttle * 100.0))],
		"дифф %5.1f°   крен %4.1f°" % [sub.pitch_deg(), sub.roll_deg()],
		"курс %5.1f°" % sub.heading_deg(),
		"балласт %3d%%  воздух %3d%%" % [int(round(sub.ballast.fill_fraction() * 100.0)), int(round(sub.ballast.air_fraction() * 100.0))],
		"трюм %5.1f м³  %s" % [sub.flood.water_volume_m3(), leak],
		"АП: глубина %s, курс %s" % [_on_off(sub.autopilot.depth_enabled), _on_off(sub.autopilot.course_enabled)],
	])
	_help.text = "1-6 телеграф  A/D руль  X прямо\nQ/E рули глубины  P/O/L 12/40/80 м\nПРОБЕЛ срочное погр.  G продуть  F цистерны\nT помпа  B пробоина  V камера  F1 справка"


func _on_off(value: bool) -> String:
	return "ВКЛ" if value else "выкл"
