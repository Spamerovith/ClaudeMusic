# ClaudeMusic — музыкальный плеер для Android

Скачать APK: [последний релиз](https://github.com/Spamerovith/ClaudeMusic/releases/latest) (Android 8+, arm64).

Интерфейс (egui + OpenGL ES) и вся логика написаны на Rust (`core/`).
Тонкий слой на Java (`android/`) отвечает только за системное: доступ к файлам,
MediaPlayer, фоновую службу с уведомлением, клавиатуру и обложки.

| Где | Что |
|---|---|
| `core/src/model.rs` | фонотека, поиск, фильтры, сортировка, сохранение |
| `core/src/app.rs` | состояние, очередь, перемешивание, повтор |
| `core/src/ui/` | экраны, нижние панели, значки, анимации |
| `core/src/android.rs` | JNI-мост |
| `android/java/.../Updater.java` | обновления из релизов GitHub |

## Возможности

Поиск, фильтры и сортировка, альбомы, исполнители, избранное, плейлисты, очередь,
таймер сна, скорость, фоновое воспроизведение. Свайп влево и вправо листает разделы,
на обложке переключает трек. Панели из «жидкого стекла» (`core/src/ui/glass.rs`),
плавные переходы и анимация системного жеста «назад».

## Новая версия

1. Поднять `version` в `core/Cargo.toml`.
2. Собрать APK и выпустить релиз с тегом `vX.Y.Z`, приложив APK:
   `gh release create vX.Y.Z ClaudeMusic.apk --notes "Что нового"`

Приложение само увидит релиз и предложит обновиться. APK должен быть подписан тем же ключом.

## Сборка

    powershell -ExecutionPolicy Bypass -File build.ps1 -Out E:\путь\ClaudeMusic.apk

Нужны Rust с целью `aarch64-linux-android`, Android NDK 27, SDK (build-tools 34) и JDK 17.
Папку с `android-sdk` и `jdk` задаёт переменная `CLAUDEMUSIC_TOOLS`, путь к NDK — `ANDROID_NDK_ROOT`.
Ключ подписи создаётся в `<tools>\keys` и в репозиторий не входит.

## Проверка на ПК

    cd core
    cargo test
    cargo run --release --example preview            # окно с демо-фонотекой
    cargo run --release --example preview -- папка   # сохранить снимки экранов
