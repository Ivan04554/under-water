class_name BoatOrders
extends RefCounted
## Приказы в духе Silent Hunter 3: игрок не «крутит ручку тяги», а отдаёт команду.
##
## Телеграф — шесть положений, руль перекладывается ступенями по 15° (до 35° «на борт»),
## рули глубины работают вручную либо через приказ «держать глубину».
## Приказы хранят желаемое состояние, tick() применяет его к лодке — поэтому
## один и тот же код обслуживает клавиатуру и будущий клик по прибору в рубке.

const TELEGRAPH: Array[Dictionary] = [
	{"name": "Полный назад", "short": "ПОЛН.НАЗ", "throttle": -1.0},
	{"name": "Малый назад", "short": "МАЛ.НАЗ", "throttle": -0.45},
	{"name": "Стоп машина", "short": "СТОП", "throttle": 0.0},
	{"name": "Малый вперёд", "short": "МАЛ.", "throttle": 0.33},
	{"name": "Средний вперёд", "short": "СРЕДН.", "throttle": 0.66},
	{"name": "Полный вперёд", "short": "ПОЛН.", "throttle": 1.0},
]

const RUDDER_STEP_DEG := 15.0
const RUDDER_LIMIT_DEG := 35.0

var telegraph := 2
var rudder_deg := 0.0
var planes := 0.0
var depth_order := -1.0
var depth_name := ""


func set_telegraph(sub: Submarine, index: int) -> void:
	telegraph = clampi(index, 0, TELEGRAPH.size() - 1)
	sub.set_throttle(float(TELEGRAPH[telegraph]["throttle"]))


func telegraph_name() -> String:
	return str(TELEGRAPH[telegraph]["name"])


func telegraph_short() -> String:
	return str(TELEGRAPH[telegraph]["short"])


## Руль: каждая команда перекладывает его на 15°, «на борт» упирается в 35°.
func rudder_step(sub: Submarine, direction: float) -> void:
	rudder_deg = clampf(rudder_deg + direction * RUDDER_STEP_DEG, -RUDDER_LIMIT_DEG, RUDDER_LIMIT_DEG)
	sub.set_rudder(rudder_deg / RUDDER_LIMIT_DEG)


func rudder_amidships(sub: Submarine) -> void:
	rudder_deg = 0.0
	sub.set_rudder(0.0)


func rudder_name() -> String:
	if absf(rudder_deg) < 1.0:
		return "Руль прямо"
	var side := "Лево" if rudder_deg < 0.0 else "Право"
	if absf(rudder_deg) >= RUDDER_LIMIT_DEG - 0.01:
		return "%s на борт" % side
	return "%s %d°" % [side, int(round(absf(rudder_deg)))]


## Ручные рули глубины: +1 — на всплытие, -1 — на погружение.
func set_planes(sub: Submarine, value: float) -> void:
	planes = clampf(value, -1.0, 1.0)
	sub.autopilot.depth_enabled = false
	depth_order = -1.0
	depth_name = ""
	sub.set_planes(planes)


func planes_name() -> String:
	if planes > 0.1:
		return "Рули на всплытие"
	if planes < -0.1:
		return "Рули на погружение"
	return "Рули 0°"


## Приказ «держать глубину»: автопилот глубины получает цель.
func order_depth(sub: Submarine, meters: float, label: String) -> void:
	depth_order = clampf(meters, 2.0, 170.0)
	depth_name = label
	planes = 0.0
	sub.autopilot.target_depth_m = depth_order
	sub.autopilot.depth_enabled = true


## Срочное погружение: цистерны заполнены, полный вперёд, держим 60 м.
func crash_dive(sub: Submarine) -> void:
	sub.flood_main_ballast()
	set_telegraph(sub, TELEGRAPH.size() - 1)
	order_depth(sub, 60.0, "Срочное погружение")


## Всплытие: продуть цистерны, приказ по глубине снят.
func surface(sub: Submarine) -> void:
	depth_order = -1.0
	depth_name = "Всплытие"
	planes = 0.0
	sub.autopilot.depth_enabled = false
	sub.emergency_blow()


## Каждый физический шаг: доводим руль до приказа (если курс не держит автопилот).
func tick(sub: Submarine) -> void:
	if not sub.autopilot.course_enabled:
		sub.set_rudder(rudder_deg / RUDDER_LIMIT_DEG)


func status_line() -> String:
	var parts: Array[String] = [telegraph_name(), rudder_name()]
	if depth_order > 0.0:
		parts.append("%s: %d м" % [depth_name, int(round(depth_order))])
	elif absf(planes) > 0.1:
		parts.append(planes_name())
	return " | ".join(parts)
