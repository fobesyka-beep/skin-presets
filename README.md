# Skin Presets

[Скачать / Download · Windows x64](https://github.com/fobesyka-beep/skin-presets/releases/latest)

## Русский

Пресеты скинов и плащей для Minecraft Java Edition на Windows 10/11 x64. Интерфейс доступен на русском и английском.

- **Просмотр.** Клик по карточке показывает скин в 3D. Вращайте модель мышью или откройте редактор двойным кликом.
- **Пресет.** Добавьте PNG 64×64 или 64×32, выберите модель Стива или Алекс и сохраните. Выберите «Без плаща» или плащ из профиля после входа через Microsoft. Плащ можно менять отдельно.

## English

Skin and cape presets for Minecraft Java Edition on Windows 10/11 x64. The interface is available in English and Russian.

- **Preview.** Click a card to see the skin in 3D. Drag to rotate the model or double-click to open the editor.
- **Presets.** Add a 64×64 or 64×32 PNG, choose the Steve or Alex model, and save. Choose **No cape** or a cape from your profile after signing in with Microsoft. You can also change the cape separately.
- **Account.** Microsoft sign-in is restored after restarting the app. Use **Sign out** in Settings to remove the saved sign-in.

## Скриншоты / Screenshots

![Библиотека скинов с 3D-предпросмотром / Skin library with a 3D preview](docs/screenshots/skin-library.png)

![Редактор пресета / Preset editor](docs/screenshots/preset-editor.png)

## Применение к аккаунту

По умолчанию «Применить на Minecraft.net» подготавливает PNG и показывает настройки модели и плаща. Кнопка открытия сайта копирует путь к PNG. Вставьте его в диалог загрузки скина на сайте, выберите модель и наденьте плащ из своего аккаунта.

Для применения прямо из приложения нажмите «Войти через Microsoft» и выберите аккаунт с Minecraft Java Edition. Одобренный Mojang App ID уже встроен. После входа доступны плащи аккаунта, применение пресета и отдельная смена плаща.

Пресеты и копии PNG хранятся в `%LOCALAPPDATA%\Skin Presets`. В настройках отображается точный путь. Windows шифрует данные для восстановления входа Microsoft. Кнопка «Выйти» в настройках удаляет сохранённый вход.

## Сборка из исходников

Для сборки нужны Rust с MSVC, инструменты Visual C++ и Windows SDK.

```powershell
cargo test --locked
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked
```

Готовый файл появится в `target\release\skin-presets.exe`.
