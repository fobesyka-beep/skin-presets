#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod icon;
mod library;
mod preview;
mod session;
mod ui;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};

use account::{Account, AccountError, CapeChange, Profile};
use eframe::egui;
use image::RgbaImage;
use library::{ArmModel, CapeChoice, Language, Library, LibraryError, Preset};
use preview::SkinPreview;
use sha2::{Digest, Sha256};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1152.0, 780.0])
            .with_min_inner_size([850.0, 640.0])
            .with_icon(ui::app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Skin Presets — Minecraft",
        options,
        Box::new(|context| Ok(Box::new(App::new(&context.egui_ctx)))),
    )
}

#[derive(Clone, Copy)]
struct Text(bool);

impl Text {
    fn get<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        if self.0 { ru } else { en }
    }

    fn model(self, model: ArmModel) -> &'static str {
        match model {
            ArmModel::Classic => self.get("Steve / Wide", "Стив / широкие руки"),
            ArmModel::Slim => self.get("Alex / Slim", "Алекс / тонкие руки"),
        }
    }

    fn cape(self, cape: &CapeChoice) -> &str {
        match cape {
            CapeChoice::Hide => self.get("No cape", "Без плаща"),
            CapeChoice::Owned { label, .. } => label,
            CapeChoice::Keep | CapeChoice::Named { .. } => self.choose_cape(),
        }
    }

    fn choose_cape(self) -> &'static str {
        self.get("Choose a cape", "Выберите плащ")
    }

    fn library_error(self, error: LibraryError) -> String {
        match error {
            LibraryError::NoDataDirectory => self
                .get(
                    "Windows did not provide a data folder.",
                    "Windows не указала папку для данных.",
                )
                .into(),
            LibraryError::InvalidSkin => self
                .get(
                    "Choose a valid PNG skin.",
                    "Выберите корректный скин в формате PNG.",
                )
                .into(),
            LibraryError::UnsupportedSize { width, height } => {
                let message = self.get(
                    "PNG skins must be 64 × 64 or 64 × 32 pixels.",
                    "Размер PNG должен быть 64 × 64 или 64 × 32 пикселя.",
                );
                format!("{message} ({width} × {height})")
            }
            LibraryError::SkinTooLarge => self
                .get("The PNG file is too large.", "Файл PNG слишком большой.")
                .into(),
            LibraryError::EmptyName => self
                .get("Enter a preset name.", "Введите название пресета.")
                .into(),
            LibraryError::InvalidCape => self
                .get("Check the cape name.", "Проверьте название плаща.")
                .into(),
            LibraryError::MissingPreset => self
                .get("This preset could not be found.", "Пресет не найден.")
                .into(),
            LibraryError::InvalidLibrary => self
                .get(
                    "The saved library is invalid.",
                    "Файл библиотеки повреждён.",
                )
                .into(),
            LibraryError::InUse => self
                .get(
                    "Close the other Skin Presets window and try again.",
                    "Закройте другое окно Skin Presets и повторите.",
                )
                .into(),
            error => {
                let message = self.get(
                    "Could not access the preset library.",
                    "Не удалось открыть библиотеку пресетов.",
                );
                format!("{message} {error}")
            }
        }
    }
}

struct SkinFile {
    bytes: Vec<u8>,
    image: RgbaImage,
    name: String,
}

impl SkinFile {
    fn from_bytes(bytes: Vec<u8>, name: String) -> Result<Self, LibraryError> {
        let image = library::validate_skin(&bytes)?;
        Ok(Self { bytes, image, name })
    }
}

struct Draft {
    id: Option<String>,
    name: String,
    skin: Option<SkinFile>,
    model: ArmModel,
    cape: CapeChoice,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            id: None,
            name: String::new(),
            skin: None,
            model: ArmModel::Classic,
            cape: CapeChoice::Hide,
        }
    }
}

enum WorkResult {
    SignIn(Box<Result<(Account, Profile), AccountError>>),
    Update(Result<Profile, AccountError>, UpdateKind),
    Import(Result<SkinFile, String>, ArmModel),
}

#[derive(Clone, Copy)]
enum UpdateKind {
    Preset,
    Cape,
    Refresh,
}

enum Notice {
    Success(String),
    Error(String),
}

#[derive(PartialEq, Eq)]
enum SavedSession {
    Missing,
    Stored([u8; 32]),
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CapeTarget {
    Preset,
    Account,
}

struct CapeDialog {
    target: CapeTarget,
    choice: CapeChoice,
}

struct App {
    text: Text,
    system_russian: bool,
    library: Option<Library>,
    draft: Draft,
    editor_open: bool,
    draft_dirty: bool,
    discard_draft: bool,
    skin_thumbnails: HashMap<String, Option<RgbaImage>>,
    preview: SkinPreview,
    account: Option<Arc<Account>>,
    profile: Option<Profile>,
    pending: Option<Receiver<WorkResult>>,
    cancel_login: Option<Arc<AtomicBool>>,
    restoring_session: bool,
    saved_session: SavedSession,
    profile_textures: HashMap<String, Option<RgbaImage>>,
    texture_tx: mpsc::Sender<(String, Option<RgbaImage>)>,
    texture_rx: mpsc::Receiver<(String, Option<RgbaImage>)>,
    settings: bool,
    cape_dialog: Option<CapeDialog>,
    website: Option<WebsiteGuide>,
    delete: bool,
    notice: Option<Notice>,
}

struct WebsiteGuide {
    skin_path: Option<String>,
    model: ArmModel,
    cape: CapeChoice,
}

impl App {
    fn new(context: &egui::Context) -> Self {
        ui::set_style(context);
        let system_russian = sys_locale::get_locale().is_some_and(|locale| {
            locale.eq_ignore_ascii_case("ru") || locale.to_lowercase().starts_with("ru-")
        });
        let text = Text(system_russian);
        let local_library = match std::env::var_os("SKIN_PRESETS_DATA_DIR") {
            Some(path) if !path.is_empty() => Library::load_at(path.into()),
            _ => Library::load(),
        };
        let (library, notice) = match local_library {
            Ok(library) => (Some(library), None),
            Err(error) => (None, Some(Notice::Error(text.library_error(error)))),
        };
        let (texture_tx, texture_rx) = mpsc::channel();
        let mut app = Self {
            text,
            system_russian,
            library,
            draft: Draft::default(),
            editor_open: false,
            draft_dirty: false,
            discard_draft: false,
            skin_thumbnails: HashMap::new(),
            preview: SkinPreview::default(),
            account: None,
            profile: None,
            pending: None,
            cancel_login: None,
            restoring_session: false,
            saved_session: SavedSession::Missing,
            profile_textures: HashMap::new(),
            texture_tx,
            texture_rx,
            settings: false,
            cape_dialog: None,
            website: None,
            delete: false,
            notice,
        };
        app.update_language();
        if let Some(preset) = app
            .library
            .as_ref()
            .and_then(|library| library.data.presets.first())
            .cloned()
        {
            app.select_preset(preset);
        }
        app.restore_session(context);
        app
    }

    fn update_language(&mut self) {
        let language = self
            .library
            .as_ref()
            .map_or(Language::System, |library| library.data.language);
        self.text = Text(match language {
            Language::System => self.system_russian,
            Language::Russian => true,
            Language::English => false,
        });
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.notice = Some(Notice::Error(message.into()));
    }

    fn success(&mut self, message: impl Into<String>) {
        self.notice = Some(Notice::Success(message.into()));
    }

    fn select_preset(&mut self, preset: Preset) {
        let skin = self
            .library
            .as_ref()
            .map(|library| library.read_skin(&preset));
        let skin = match skin {
            Some(Ok(bytes)) => SkinFile::from_bytes(bytes, "PNG".into()),
            Some(Err(error)) => Err(error),
            None => return,
        };
        let skin = match skin {
            Ok(skin) => Some(skin),
            Err(error) => {
                self.fail(self.text.library_error(error));
                None
            }
        };
        self.skin_thumbnails.insert(
            preset.skin_file,
            skin.as_ref().map(|skin| skin.image.clone()),
        );
        self.draft = Draft {
            id: Some(preset.id),
            name: preset.name,
            skin,
            model: preset.model,
            cape: preset.cape,
        };
        self.draft_dirty = false;
        self.preview.reset();
    }

    fn begin_new_preset(&mut self) {
        self.draft = Draft::default();
        self.editor_open = true;
        self.draft_dirty = false;
        self.preview.reset();
        self.notice = None;
    }

    fn return_to_gallery(&mut self) {
        self.editor_open = false;
        self.discard_draft = false;
        if !self.draft_dirty && self.draft.id.is_some() {
            return;
        }
        let saved_preset = self
            .library
            .as_ref()
            .and_then(|library| {
                let presets = &library.data.presets;
                presets
                    .iter()
                    .find(|preset| self.draft.id.as_deref() == Some(preset.id.as_str()))
                    .or_else(|| presets.first())
            })
            .cloned();
        if let Some(preset) = saved_preset {
            self.select_preset(preset);
        } else {
            self.draft = Draft::default();
            self.draft_dirty = false;
            self.preview.reset();
        }
    }

    fn thumbnail(&mut self, preset: &Preset) -> Option<&RgbaImage> {
        let library = self.library.as_ref()?;
        self.skin_thumbnails
            .entry(preset.skin_file.clone())
            .or_insert_with(|| {
                let bytes = library.read_skin(preset).ok()?;
                library::validate_skin(&bytes).ok()
            })
            .as_ref()
    }

    fn prune_thumbnails(&mut self) {
        if let Some(library) = &self.library {
            self.skin_thumbnails.retain(|file, _| {
                library
                    .data
                    .presets
                    .iter()
                    .any(|preset| &preset.skin_file == file)
            });
        }
    }

    fn import_file(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map_or_else(|| "PNG".into(), |name| name.to_string_lossy().into_owned());
        let skin =
            library::read_skin_file(path).and_then(|bytes| SkinFile::from_bytes(bytes, name));
        match skin {
            Ok(skin) => {
                if !self.editor_open {
                    self.begin_new_preset();
                }
                if self.draft.name.trim().is_empty() {
                    self.draft.name = path
                        .file_stem()
                        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
                }
                self.draft.skin = Some(skin);
                self.draft_dirty = true;
                self.notice = None;
            }
            Err(error) => self.fail(self.text.library_error(error)),
        }
    }

    fn save_preset(&mut self) -> Option<Preset> {
        if !self.draft.cape.is_explicit() {
            self.fail(self.text.choose_cape());
            return None;
        }
        let Some(skin) = &self.draft.skin else {
            self.fail(self.text.get(
                "Choose a PNG skin first.",
                "Сначала выберите скин в формате PNG.",
            ));
            return None;
        };
        let Some(library) = self.library.as_mut() else {
            self.fail(self.text.get(
                "The preset library is unavailable.",
                "Библиотека пресетов недоступна.",
            ));
            return None;
        };
        match library.upsert(
            self.draft.id.as_deref(),
            &self.draft.name,
            &skin.bytes,
            self.draft.model,
            self.draft.cape.clone(),
        ) {
            Ok(preset) => {
                self.draft.id = Some(preset.id.clone());
                self.draft.name = preset.name.clone();
                self.draft_dirty = false;
                self.skin_thumbnails
                    .insert(preset.skin_file.clone(), Some(skin.image.clone()));
                self.prune_thumbnails();
                self.success(self.text.get("Preset saved.", "Пресет сохранён."));
                Some(preset)
            }
            Err(error) => {
                self.fail(self.text.library_error(error));
                None
            }
        }
    }

    fn remove_preset(&mut self) {
        if let Some((library, id)) = self.library.as_mut().zip(self.draft.id.as_deref()) {
            match library.remove(id) {
                Ok(()) => {
                    self.draft = Draft::default();
                    self.prune_thumbnails();
                    self.return_to_gallery();
                    self.success(self.text.get("Preset deleted.", "Пресет удалён."));
                }
                Err(error) => self.fail(self.text.library_error(error)),
            }
        }
    }

    fn work(
        &mut self,
        context: &egui::Context,
        task: impl FnOnce() -> WorkResult + Send + 'static,
    ) {
        let (send, receive) = mpsc::channel();
        let context = context.clone();
        self.pending = Some(receive);
        self.notice = None;
        std::thread::spawn(move || {
            let _ = send.send(task());
            context.request_repaint();
        });
    }

    fn sign_in(&mut self, context: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        if matches!(self.saved_session, SavedSession::Stored(_)) {
            self.restore_session(context);
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_login = Some(cancel.clone());
        let russian = self.text.0;
        self.work(context, move || {
            WorkResult::SignIn(Box::new(Account::sign_in(&cancel, russian)))
        });
    }

    fn account_button_label(&self) -> &'static str {
        if matches!(self.saved_session, SavedSession::Stored(_)) {
            self.text.get("Reconnect", "Восстановить вход")
        } else {
            self.text
                .get("Sign in with Microsoft", "Войти через Microsoft")
        }
    }

    fn can_edit_library(&self) -> bool {
        self.pending.is_none() || self.restoring_session
    }

    fn restore_session(&mut self, context: &egui::Context) {
        let Some(library) = &self.library else {
            return;
        };
        match session::load(library.root()) {
            Ok(Some(token)) => {
                self.saved_session = SavedSession::Stored(Sha256::digest(&token).into());
                self.restoring_session = true;
                self.work(context, move || {
                    WorkResult::SignIn(Box::new(Account::restore(token)))
                });
            }
            Ok(None) => self.saved_session = SavedSession::Missing,
            Err(_) => {
                self.saved_session = SavedSession::Unavailable;
                self.fail(self.text.get(
                    "Could not read the saved Microsoft sign-in.",
                    "Не удалось восстановить сохранённый вход Microsoft.",
                ));
            }
        }
    }

    fn remember_session(&mut self, token: &str) {
        if !cfg!(windows) {
            return;
        }
        let saved = SavedSession::Stored(Sha256::digest(token).into());
        if self.saved_session == saved {
            return;
        }
        if let Some(library) = &self.library
            && session::save(library.root(), token).is_ok()
        {
            self.saved_session = saved;
        } else {
            self.fail(self.text.get(
                "Could not save your Microsoft sign-in on this PC.",
                "Не удалось сохранить вход Microsoft на этом компьютере.",
            ));
        }
    }

    fn sign_out(&mut self) {
        self.profile = None;
        self.account = None;
        self.profile_textures.clear();
        if let Some(library) = &self.library
            && session::clear(library.root()).is_err()
        {
            self.saved_session = SavedSession::Unavailable;
            self.fail(self.text.get(
                "Could not remove the saved Microsoft sign-in. Try again.",
                "Не удалось удалить сохранённый вход Microsoft. Попробуйте ещё раз.",
            ));
        } else {
            self.saved_session = SavedSession::Missing;
        }
    }

    fn account_failed(&mut self, error: AccountError) {
        self.fail(error.message(self.text.0));
        if error.requires_sign_in() {
            self.sign_out();
        } else if let Some(token) = error.rotated_refresh_token() {
            self.remember_session(token);
        }
    }

    fn poll_work(&mut self) {
        while let Ok((url, image)) = self.texture_rx.try_recv() {
            if let Some(slot @ None) = self.profile_textures.get_mut(&url) {
                *slot = image;
            }
        }
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                self.cancel_login = None;
                self.restoring_session = false;
                self.fail(self.text.get(
                    "The account request stopped. Try again.",
                    "Запрос к аккаунту прервался. Повторите попытку.",
                ));
                return;
            }
        };
        self.pending = None;
        let restoring = std::mem::take(&mut self.restoring_session);
        let cancelled = self
            .cancel_login
            .take()
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed));
        match result {
            WorkResult::SignIn(_) if cancelled => {}
            WorkResult::SignIn(result) => match *result {
                Ok((account, profile)) => {
                    let can_remember = account.refresh_token().is_some();
                    self.account = Some(Arc::new(account));
                    self.profile = Some(profile);
                    if cfg!(windows) && !can_remember {
                        self.fail(self.text.get(
                            "Signed in, but Microsoft did not provide a session that can be saved.",
                            "Вход выполнен, но Microsoft не разрешила сохранить сеанс.",
                        ));
                    } else if !restoring {
                        self.success(
                            self.text
                                .get("Signed in to Minecraft.", "Выполнен вход в Minecraft."),
                        );
                    }
                }
                Err(error) => self.account_failed(error),
            },
            WorkResult::Update(Ok(profile), kind) => {
                self.profile = Some(profile);
                if matches!(kind, UpdateKind::Refresh) {
                    self.profile_textures.retain(|_, image| image.is_some());
                }
                self.success(match kind {
                    UpdateKind::Preset => self.text.get(
                        "Preset applied to your Minecraft profile.",
                        "Пресет применён к профилю Minecraft.",
                    ),
                    UpdateKind::Cape => self.text.get(
                        "Cape updated in your Minecraft profile.",
                        "Плащ в профиле Minecraft обновлён.",
                    ),
                    UpdateKind::Refresh => self.text.get(
                        "Minecraft profile refreshed.",
                        "Профиль Minecraft обновлён.",
                    ),
                });
            }
            WorkResult::Update(Err(error), _) => self.account_failed(error),
            WorkResult::Import(result, model) => match result {
                Ok(skin) => {
                    if self.draft.name.trim().is_empty() {
                        self.draft.name = self.text.get("Current skin", "Текущий скин").into();
                    }
                    self.draft.skin = Some(skin);
                    self.draft.model = model;
                    self.draft_dirty = true;
                }
                Err(error) => self.fail(error),
            },
        }
        if let Some(token) = self
            .account
            .as_ref()
            .and_then(|account| account.refresh_token())
        {
            self.remember_session(&token);
        }
    }

    fn import_active_skin(&mut self, context: &egui::Context) {
        let Some(account) = self.account.clone() else {
            return;
        };
        let Some(skin) = self.active_profile_skin() else {
            self.fail(self.text.get(
                "Choose a local PNG for this profile.",
                "Выберите локальный PNG для этого профиля.",
            ));
            return;
        };
        let url = skin.url.clone();
        let model = if skin.variant.eq_ignore_ascii_case("slim") {
            ArmModel::Slim
        } else {
            ArmModel::Classic
        };
        let text = self.text;
        self.work(context, move || {
            let name = text
                .get("Current account skin", "Скин из аккаунта")
                .to_owned();
            let result = account
                .texture(&url)
                .map_err(|error| error.message(text.0))
                .and_then(|png| {
                    SkinFile::from_bytes(png, name).map_err(|error| text.library_error(error))
                });
            WorkResult::Import(result, model)
        });
    }

    fn cape_id(&self, cape: &CapeChoice) -> Result<Option<&str>, &'static str> {
        match cape {
            CapeChoice::Hide => Ok(None),
            CapeChoice::Owned { id, .. } => self.account_capes()
                .iter()
                .find(|cape| cape.id.eq_ignore_ascii_case(id))
                .map(|cape| Some(cape.id.as_str()))
                .ok_or(self.text.get(
                    "This cape is unavailable on the current Minecraft account. Choose another cape.",
                    "Этого плаща нет в текущем аккаунте Minecraft. Выберите другой плащ.",
                )),
            CapeChoice::Keep | CapeChoice::Named { .. } => Err(self.text.choose_cape()),
        }
    }

    fn account_capes(&self) -> &[account::Cape] {
        self.profile.as_ref().map_or(&[], |profile| &profile.capes)
    }

    fn active_profile_skin(&self) -> Option<&account::Skin> {
        self.profile
            .as_ref()?
            .skins
            .iter()
            .find(|skin| skin.state.eq_ignore_ascii_case("active"))
    }

    fn header_skin(&mut self, context: &egui::Context) -> Option<&RgbaImage> {
        if let Some(url) = self.active_profile_skin().map(|skin| skin.url.clone()) {
            self.schedule_texture(context, &url);
            if let Some(Some(skin)) = self.profile_textures.get(&url)
                && matches!(skin.dimensions(), (64, 64) | (64, 32))
            {
                return Some(skin);
            }
        }
        self.draft.skin.as_ref().map(|skin| &skin.image)
    }

    fn cape_url(&self, choice: &CapeChoice) -> Option<String> {
        let id = self.cape_id(choice).ok().flatten()?;
        self.account_capes()
            .iter()
            .find(|cape| cape.id == id)
            .map(|cape| cape.url.clone())
    }

    fn schedule_texture(&mut self, context: &egui::Context, url: &str) {
        let Some(account) = self.account.clone() else {
            return;
        };
        if self.profile_textures.contains_key(url) {
            return;
        }
        let url = url.to_owned();
        self.profile_textures.insert(url.clone(), None);
        let send = self.texture_tx.clone();
        let context = context.clone();
        std::thread::spawn(move || {
            let decoded = account.texture(&url).ok().and_then(|bytes| {
                use image::ImageDecoder as _;
                let decoder =
                    image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).ok()?;
                let (width, height) = decoder.dimensions();
                if width > 256 || height > 256 {
                    return None;
                }
                image::DynamicImage::from_decoder(decoder)
                    .ok()
                    .map(|image| image.to_rgba8())
            });
            let _ = send.send((url, decoded));
            context.request_repaint();
        });
    }

    fn apply_preset(&mut self, context: &egui::Context) {
        let Some(preset) = self.save_preset() else {
            return;
        };
        let Some(account) = self.account.clone() else {
            self.guide_for_preset(&preset);
            return;
        };
        let id = match self.cape_id(&preset.cape) {
            Ok(id) => id.map(str::to_owned),
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        let Some(skin) = self.draft.skin.as_ref() else {
            return;
        };
        let png = skin.bytes.clone();
        self.work(context, move || {
            let cape = id.as_deref().map_or(CapeChange::Hide, CapeChange::Equip);
            WorkResult::Update(
                account.apply_preset(png, preset.model == ArmModel::Slim, cape),
                UpdateKind::Preset,
            )
        });
    }

    fn guide_for_preset(&mut self, preset: &Preset) {
        if let Some(library) = &self.library {
            match library.skin_path(preset) {
                Ok(path) => {
                    self.website = Some(WebsiteGuide {
                        skin_path: Some(path.to_string_lossy().into_owned()),
                        model: preset.model,
                        cape: preset.cape.clone(),
                    })
                }
                Err(error) => self.fail(self.text.library_error(error)),
            }
        }
    }

    fn apply_cape_only(&mut self, context: &egui::Context, choice: CapeChoice) {
        let cape = match self.cape_id(&choice) {
            Ok(cape) => cape.map(str::to_owned),
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        let Some(account) = self.account.clone() else {
            self.website = Some(WebsiteGuide {
                skin_path: None,
                model: ArmModel::Classic,
                cape: choice,
            });
            return;
        };
        self.work(context, move || {
            WorkResult::Update(account.set_cape(cape.as_deref()), UpdateKind::Cape)
        });
    }

    fn save_settings(&mut self) {
        if let Some(library) = &self.library {
            if let Err(error) = library.save() {
                self.fail(self.text.library_error(error));
            }
        }
        self.update_language();
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_work();
        if self.can_edit_library()
            && !self.settings
            && self.cape_dialog.is_none()
            && self.website.is_none()
            && !self.delete
            && !self.discard_draft
        {
            let path = context.input(|input| {
                input
                    .raw
                    .dropped_files
                    .first()
                    .and_then(|file| file.path.clone())
            });
            if let Some(path) = path {
                self.import_file(&path);
            }
        }
        self.draw(context);
    }
}
