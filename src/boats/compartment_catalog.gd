class_name CompartmentCatalog
extends RefCounted
## Каталог отсеков подводной лодки: что реально было внутри лодок до 1940.
##
## Отсек в JSON ссылается на тип (`kind`). Тип задаёт: название, группу, типовые
## объём/длину/ярус/экипаж и подсказку о начинке. Начинку строит HullBuilder
## по `kind`, поэтому новый тип = одна запись здесь + один case в _props().
##
## Объём отсека участвует в физике затопления (FloodModel), центр — в моменте,
## поэтому числа здесь не «для красоты»: это компоновка лодки.

const KINDS: Array[Dictionary] = [
	{
		"kind": "torpedo_bow",
		"title": "Носовой торпедный отсек",
		"group": "оружие",
		"volume_m3": 55.0, "length_m": 7.0, "level": 0, "crew": 6,
		"hint": "4 торпедных аппарата, стеллажи запасных торпед, гидравлика",
	},
	{
		"kind": "torpedo_stern",
		"title": "Кормовой торпедный отсек",
		"group": "оружие",
		"volume_m3": 40.0, "length_m": 5.5, "level": 0, "crew": 4,
		"hint": "2 кормовых аппарата, запасные торпеды, ручной привод клапанов",
	},
	{
		"kind": "torpedo_storage",
		"title": "Погреб боезапаса",
		"group": "оружие",
		"volume_m3": 18.0, "length_m": 3.0, "level": 0, "crew": 0,
		"hint": "стеллажи торпед и снарядов, погрузочный люк",
	},
	{
		"kind": "control_room",
		"title": "Центральный пост",
		"group": "управление",
		"volume_m3": 45.0, "length_m": 6.0, "level": 0, "crew": 6,
		"hint": "перископ, штурманский стол, маховики, клапанная колонка",
	},
	{
		"kind": "conning_tower",
		"title": "Боевая рубка",
		"group": "управление",
		"volume_m3": 18.0, "length_m": 3.0, "level": 1, "crew": 4,
		"hint": "перископы, машинный телеграф, глубомер, переговорная труба",
	},
	{
		"kind": "radio_room",
		"title": "Радиорубка",
		"group": "управление",
		"volume_m3": 14.0, "length_m": 2.5, "level": 0, "crew": 2,
		"hint": "передатчик, приёмник, шифровальный стол, антенный ввод",
	},
	{
		"kind": "sonar_room",
		"title": "Гидроакустика",
		"group": "управление",
		"volume_m3": 12.0, "length_m": 2.2, "level": 0, "crew": 1,
		"hint": "гидрофон, эхолот, шумопеленгатор",
	},
	{
		"kind": "captain_cabin",
		"title": "Каюта командира",
		"group": "быт",
		"volume_m3": 10.0, "length_m": 2.2, "level": 0, "crew": 1,
		"hint": "койка, откидной стол, сейф с картами",
	},
	{
		"kind": "officer_cabin",
		"title": "Каюты офицеров",
		"group": "быт",
		"volume_m3": 16.0, "length_m": 3.0, "level": 0, "crew": 4,
		"hint": "две койки, стол, рундуки",
	},
	{
		"kind": "crew_berth",
		"title": "Кубрик команды",
		"group": "быт",
		"volume_m3": 24.0, "length_m": 4.2, "level": 0, "crew": 12,
		"hint": "подвесные койки, стол, рундуки, запас торпед под палубой",
	},
	{
		"kind": "galley",
		"title": "Камбуз",
		"group": "быт",
		"volume_m3": 8.0, "length_m": 1.8, "level": 0, "crew": 1,
		"hint": "электроплита, баки, мойка",
	},
	{
		"kind": "head",
		"title": "Гальюн",
		"group": "быт",
		"volume_m3": 5.0, "length_m": 1.2, "level": 0, "crew": 0,
		"hint": "гальюн, умывальник, шкафчик",
	},
	{
		"kind": "provision",
		"title": "Провизионка",
		"group": "быт",
		"volume_m3": 8.0, "length_m": 1.8, "level": 0, "crew": 0,
		"hint": "стеллажи с провизией, холодильная камера",
	},
	{
		"kind": "battery_room",
		"title": "Аккумуляторная яма",
		"group": "энергетика",
		"volume_m3": 30.0, "length_m": 4.0, "level": 0, "crew": 0,
		"hint": "ряды аккумуляторных элементов, вентиляция, газоанализатор",
	},
	{
		"kind": "engine_room",
		"title": "Дизельное отделение",
		"group": "энергетика",
		"volume_m3": 55.0, "length_m": 7.0, "level": 0, "crew": 5,
		"hint": "два дизеля, генераторы, топливные клапаны, выхлоп",
	},
	{
		"kind": "motor_room",
		"title": "Электромоторное отделение",
		"group": "энергетика",
		"volume_m3": 35.0, "length_m": 5.0, "level": 0, "crew": 3,
		"hint": "гребные электромоторы, распределительный щит, муфты",
	},
	{
		"kind": "pump_room",
		"title": "Трюмные насосы",
		"group": "энергетика",
		"volume_m3": 14.0, "length_m": 2.2, "level": 0, "crew": 2,
		"hint": "трюмные помпы, компрессор воздуха высокого давления",
	},
	{
		"kind": "maneuver_room",
		"title": "Румпельное отделение",
		"group": "энергетика",
		"volume_m3": 12.0, "length_m": 2.0, "level": 0, "crew": 1,
		"hint": "рулевая машина, приводы кормовых рулей",
	},
	{
		"kind": "air_lock",
		"title": "Шлюзовая камера",
		"group": "прочее",
		"volume_m3": 10.0, "length_m": 1.8, "level": 0, "crew": 0,
		"hint": "камера для выхода водолазов, баллоны",
	},
	{
		"kind": "stores",
		"title": "Кладовая",
		"group": "прочее",
		"volume_m3": 10.0, "length_m": 2.0, "level": 0, "crew": 0,
		"hint": "запчасти, инструмент, запасные торпеды",
	},
	{
		"kind": "workshop",
		"title": "Мастерская",
		"group": "прочее",
		"volume_m3": 22.0, "length_m": 3.0, "level": 0, "crew": 2,
		"hint": "верстаки, станок, инструмент, запасные части",
	},
	{
		"kind": "radar_room",
		"title": "Радиолокационный пост",
		"group": "управление",
		"volume_m3": 10.0, "length_m": 2.2, "level": 0, "crew": 2,
		"hint": "радар, индикатор, планшет, антенный ввод",
	},
	{
		"kind": "mess_room",
		"title": "Кают-компания",
		"group": "быт",
		"volume_m3": 24.0, "length_m": 3.4, "level": 0, "crew": 8,
		"hint": "длинный стол, скамьи, буфет, подвесные койки",
	},
	{
		"kind": "cargo_hold",
		"title": "Грузовой трюм",
		"group": "прочее",
		"volume_m3": 240.0, "length_m": 14.0, "level": 0, "crew": 2,
		"hint": "герметичный трюм, крепления, грузовые люки, кран",
	},
	{
		"kind": "hangar",
		"title": "Ангар",
		"group": "прочее",
		"volume_m3": 260.0, "length_m": 14.0, "level": 0, "crew": 6,
		"hint": "самолёт или катер, катапульта, подъёмник, стеллажи",
	},
]


static func all() -> Array[Dictionary]:
	return KINDS


static func kinds() -> PackedStringArray:
	var out := PackedStringArray()
	for entry: Dictionary in KINDS:
		out.append(str(entry["kind"]))
	return out


static func by_kind(kind: String) -> Dictionary:
	for entry: Dictionary in KINDS:
		if str(entry["kind"]) == kind:
			return entry
	return {}


static func title_of(kind: String) -> String:
	var entry := by_kind(kind)
	return str(entry.get("title", kind))


static func hint_of(kind: String) -> String:
	var entry := by_kind(kind)
	return str(entry.get("hint", ""))


static func group_of(kind: String) -> String:
	var entry := by_kind(kind)
	return str(entry.get("group", ""))


## Готовая запись отсека для JSON: значения — по типовым из каталога.
static func make_entry(kind: String, z: float, index: int) -> Dictionary:
	var entry := by_kind(kind)
	var id := kind if index == 0 else "%s_%d" % [kind, index + 1]
	return {
		"id": id,
		"kind": kind,
		"name": str(entry.get("title", kind)),
		"volume_m3": float(entry.get("volume_m3", 20.0)),
		"length_m": float(entry.get("length_m", 3.0)),
		"level": int(entry.get("level", 0)),
		"center": [0.0, -0.5, z],
	}


## z центра отсека: в JSON это массив, в спеке — Vector3.
static func center_z(comp: Dictionary) -> float:
	var value: Variant = comp.get("center", null)
	if value is Array and (value as Array).size() >= 3:
		return float((value as Array)[2])
	if value is Vector3:
		return (value as Vector3).z
	return 0.0


static func total_volume(comps: Array) -> float:
	var total := 0.0
	for comp: Variant in comps:
		if comp is Dictionary:
			total += float((comp as Dictionary).get("volume_m3", 0.0))
	return total


static func total_length(comps: Array) -> float:
	var total := 0.0
	for comp: Variant in comps:
		if comp is Dictionary:
			var d: Dictionary = comp
			var length := float(d.get("length_m", 0.0))
			if length <= 0.0:
				length = 3.0
			total += length
	return total


static func total_crew(comps: Array) -> int:
	var total := 0
	for comp: Variant in comps:
		if comp is Dictionary:
			var d: Dictionary = comp
			total += int(by_kind(str(d.get("kind", ""))).get("crew", 0))
	return total
