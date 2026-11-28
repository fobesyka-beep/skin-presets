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

## Применение к аккаунту

По умолчанию «Применить на Minecraft.net» подготавливает PNG и показывает настройки модели и плаща. Кнопка открытия сайта копирует путь к PNG. Вставьте его в диалог загрузки скина на сайте, выберите модель и наденьте плащ из своего аккаунта.

Для применения прямо из приложения нужен собственный **Microsoft Application (client) ID**, одобренный Mojang для Minecraft Java Game Service API. В регистрации Microsoft Entra выберите поддержку личных аккаунтов и платформу **Mobile and desktop applications** с redirect URI `http://localhost`. Укажите ID в настройках Skin Presets и выполните вход в браузере. Приложение загрузит список плащей, доступных профилю, и позволит применить пресет или поменять плащ отдельно.

- [Запросить доступ к API Minecraft Java](https://aka.ms/mce-reviewappid)
- [Документация Microsoft по настройке redirect URI](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url)

Пресеты и копии PNG хранятся в `%LOCALAPPDATA%\Skin Presets`. В настройках отображается точный путь. Сеанс Microsoft хранится в памяти до выхода из программы.

## Сборка из исходников

Для сборки нужны Rust с MSVC, инструменты Visual C++ и Windows SDK.

```powershell
cargo test --locked
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked
```

Готовый файл появится в `target\release\skin-presets.exe`. Чтобы включить свой одобренный Client ID в сборку, задайте `SKIN_PRESETS_CLIENT_ID` до запуска Cargo.
