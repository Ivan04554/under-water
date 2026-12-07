# Заметки по окружению и API

Факты, добытые практикой. Часть из них — то, на чём легко потерять полдня.

## Машина

* CPU: 16 потоков, 30 ГБ RAM, 357 ГБ свободно.
* GPU: Intel Raptor Lake-P [UHD Graphics]; Vulkan через Mesa ANV 1.4.341.
* **`sudo` недоступен** (требует пароль). Значит `apt install` — нельзя.
  Следствия: нет `vulkaninfo`, нет `glxinfo`, `git-lfs` ставится только
  статическим бинарником в `~/.local/bin`.
  Проверка Vulkan — не через `vulkaninfo`, а по логу самой игры:
  `RUST_LOG=info cargo run -p app` печатает `GPU: RenderAdapterInfo(...)`.
* Шрифты с кириллицей: DejaVu Sans, Lato, C059. В `assets/fonts/` скопированы
  `DejaVuSans.ttf` и `DejaVuSans-Bold.ttf`.

## Сеть

Доступны: crates.io, static.rust-lang.org, github.com, Wikimedia, uboat.net,
sketchfab.com, blender.org. Недоступны: **unity.com**, **unrealengine.com (403)**.
Это дополнительно закрывает вопрос о движке: Unity/Unreal тут не поставить.

## Версии (проверено, не «примерно»)

| Что | Версия |
|---|---|
| rustc / cargo | 1.100.1 (rustup, stable) |
| Bevy | 0.20.1 |
| glam (у Bevy) | **0.33.12** — поэтому и в `sim` 0.33, иначе типы несовместимы |
| ron | 0.12 |
| Blender | 5.0.1 |

Bevy 0.20 сильно отличается от того, что помнит большинство туториалов.
Что важно знать:

* **События переименованы в сообщения**: `MessageWriter<AppExit>` + `.write(..)`,
  не `EventWriter`.
* **Текст**: `Text::new("…")` + `TextFont { font: handle.into(), font_size: FontSize::Px(20.0), .. }`
  + `TextColor`. `FontSource` умеет `Handle`, семейство шрифта и CSS-список.
* **Камеры**: `Camera3d::default()` / `Camera2d` — обычные компоненты, без бандлов.
* **Рендер в текстуру**: `Image::new_target_texture(w, h, TextureFormat::Rgba8Unorm, Some(Rgba8UnormSrgb))`,
  затем `RenderTarget::Image(handle.into())` из `bevy::camera`.
* **Скриншот**: `Screenshot::primary_window()` + `observe(save_to_disk(path))` из
  `bevy::render::view::screenshot`.
* **`Query::single()`** возвращает `Result`, не паникует.
* UI-камера: `(Camera2d, IsDefaultUiCamera, Camera { order: 1, .. })`.
* `px()`, `percent()` — хелперы для `Node`.

## Репозиторий

* `.git` лежит в корне проекта (`under-water/`), а не во вложенной папке.
* Ветка `archive/prototype-v0` (`cfa6c41`) — старый Godot-прототип: только как
  история, в сборку не входит.
* `reference/` — выжимка из прототипа: старые JSON-спеки (`reference/subs/*.json`)
  и каталог лодок (`reference/docs/BOATS.md`, `DESIGN.md`). Формат JSON не
  совпадает с новым RON — это источник чисел, а не данные для загрузки.
* `docs/PLAN.md` — вехи и приёмка; `docs/DESIGN.md` — устройство;
  `docs/PIPELINE.md` — Blender и проверки.

## Команды

```bash
export PATH=$HOME/.cargo/bin:$PATH   # rustup в ~/.cargo

cargo test                           # вся физика и данные, без GPU
cargo test -p sim                    # только физика, самая быстрая проверка
cargo run -p app -- --shot=shots/m0.png   # кадр в PNG и выход
cargo run -p app -- --probe=gpu      # печать адаптера
cargo run -p tools_hull -- check <lодка.ron>

RUST_LOG=info cargo run -p app       # логи, в т.ч. строка GPU
```

Быстрая итерация: `cargo run -p app --features dev` (динамическая линковка Bevy,
пересборка кода игры — секунды вместо минут; первый запуск всё равно долгий).

## Грабли Bevy 0.20, на которые мы уже наступили

Дополнение к списку выше — то, что вылезло при первой сборке:

* `WindowResolution` строится из `(u32, u32)`, не из `(f32, f32)`.
* `AmbientLight` — **компонент камеры**, а не ресурс. `insert_resource(AmbientLight{..})`
  не компилируется.
* У `DirectionalLight` поле называется `shadow_maps_enabled`, не `shadows_enabled`.
* `RenderAdapterInfo` реализует `Deref<Target = wgpu::AdapterInfo>` (поля `name`,
  `backend`, `device_type`, `driver`), но **не** `Debug`.
* `AssetPlugin { file_path }` склеивается с базовым путём (`CARGO_MANIFEST_DIR`),
  поэтому относительный `"assets"` ведёт в `crates/app/assets`. Лечится
  абсолютным путём: `dev::assets_dir()` находит каталог и канонизирует его.
* Пиксельный апскейл — это **два** условия: `ImageSampler::nearest()` на текстуре
  **и** `Msaa::Off` на 3D-камере. Без второго сглаживание размывает края внутри
  640×360, и nearest растягивает размытость в крупные пятна.

## Снимок M0

`docs/screenshots/m0.png` — кадр, снятый командой

```bash
cargo run -p app -- --shot=shots/m0.png --shot-frame=40
```

На нём проверяется сразу несколько вещей: Vulkan-рендер, целочисленный апскейл
640×360 → 1280×720 без мыла, кириллица в нативном разрешении, масштаб сцены
(лодка 67,1 × 6,2 м, человек 1,8 м, рейка 10 м). Лог подтверждает адаптер:
`Intel(R) Graphics (RPL-P)`, backend `Vulkan`, драйвер Mesa.

## Что надо перепроверить позже

* Водоизмещение SM U-1 из старых данных (в `reference/`) помечено как
  сомнительное — сверить с первоисточником перед M2.
* Существующие JSON-спеки содержат поля, которых нет в новом `BoatSpec`
  (`hull.thickness`, `compartments` и т. п.). При переносе лодки в RON —
  переносить только то, что имеет источник, остальное выбрасывать.
* `git-lfs` не установлен: включать `filter=lfs` в `.gitattributes` только
  после установки, иначе git будет ругаться на каждый ассет.
