# Skin Presets

[Скачать Skin Presets для Windows x64](https://github.com/fobesyka-beep/skin-presets/releases/latest)

Приложение для Windows 10/11 x64 и Minecraft Java Edition. Запустите **Skin Presets.exe**. В настройках доступны системный язык, русский и английский.

## Пресеты

В библиотеке видны миниатюры сохранённых скинов. Нажмите на карточку для большого предпросмотра или дважды нажмите, чтобы открыть редактор.

1. Нажмите «Новый пресет» и выберите или перетащите PNG размером 64 × 64 или 64 × 32.
2. Выберите модель «Стив / широкие руки» или «Алекс / тонкие руки». Модель в предпросмотре можно вращать мышью.
3. Нажмите «Выберите плащ». В окне доступны «Без плаща» и плащи из вашего профиля Minecraft Java после входа через Microsoft.
4. Нажмите «Сохранить пресет». Пункт «Сменить только плащ» в боковой панели работает независимо от пресета.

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
