use super::*;
use egui::{
    Align, Button, Color32, ComboBox, CornerRadius, Frame, IconData, Layout, Margin, Modal,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2, vec2,
};

const BACK: Color32 = Color32::from_rgb(23, 28, 32);
const RAIL: Color32 = Color32::from_rgb(28, 35, 40);
const SURFACE: Color32 = Color32::from_rgb(34, 42, 47);
const HOVER: Color32 = Color32::from_rgb(45, 55, 61);
const BORDER: Color32 = Color32::from_rgb(55, 66, 72);
const TEXT: Color32 = Color32::from_rgb(233, 241, 237);
const MUTED: Color32 = Color32::from_rgb(156, 174, 176);
const GREEN: Color32 = Color32::from_rgb(188, 234, 171);
const DARK_GREEN: Color32 = Color32::from_rgb(40, 64, 48);
const ERROR: Color32 = Color32::from_rgb(255, 169, 150);
const TILE_STAGE: Color32 = Color32::from_rgb(25, 32, 36);
const CARD_HEIGHT: f32 = 182.0;

struct PresetDrag(String);

pub fn app_icon() -> IconData {
    let size = 32;
    IconData {
        rgba: icon::rgba(size),
        width: size,
        height: size,
    }
}

pub fn set_style(context: &egui::Context) {
    context.set_theme(egui::Theme::Dark);
    let mut style = (*context.style()).clone();
    style.spacing.item_spacing = vec2(9.0, 9.0);
    style.spacing.button_padding = vec2(11.0, 7.0);
    style.spacing.interact_size = vec2(38.0, 32.0);
    style.visuals = egui::Visuals::dark();
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.panel_fill = BACK;
    style.visuals.window_fill = RAIL;
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.extreme_bg_color = BACK;
    style.visuals.selection.bg_fill = DARK_GREEN;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, GREEN);
    style.visuals.hyperlink_color = GREEN;
    for (widget, fill, line) in [
        (&mut style.visuals.widgets.inactive, SURFACE, BORDER),
        (&mut style.visuals.widgets.hovered, HOVER, MUTED),
        (&mut style.visuals.widgets.active, DARK_GREEN, GREEN),
        (&mut style.visuals.widgets.open, HOVER, MUTED),
        (&mut style.visuals.widgets.noninteractive, RAIL, BORDER),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, line);
        widget.fg_stroke = Stroke::new(1.0_f32, TEXT);
        widget.corner_radius = CornerRadius::same(7);
    }
    context.set_style(style);
}

fn heading(ui: &mut Ui, label: &str, size: f32) {
    ui.label(RichText::new(label).size(size).strong());
}

fn hint(ui: &mut Ui, label: impl Into<String>) {
    ui.label(RichText::new(label.into()).size(13.0).color(MUTED));
}

fn primary(label: &str) -> Button<'_> {
    Button::new(
        RichText::new(label)
            .color(Color32::from_rgb(23, 42, 27))
            .strong(),
    )
    .fill(GREEN)
    .stroke(Stroke::new(1.0_f32, GREEN))
    .min_size(vec2(0.0, 34.0))
}

fn container() -> Frame {
    Frame::new()
        .fill(RAIL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10)
        .inner_margin(Margin::same(14))
}

fn header_icon(ui: &mut Ui, skin: Option<&RgbaImage>) {
    let (area, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
    if let Some(skin) = skin {
        preview::paint_head(ui.painter(), area, Some(skin));
        return;
    }

    ui.painter().rect_filled(area, 8, DARK_GREEN);
    let p = area.min + vec2(6.0, 6.0);
    let dims = 4.0;
    for (y, row) in [" .##. ", ".####.", "##..##", "##..##", ".####.", " ## ##"]
        .iter()
        .enumerate()
    {
        for (x, cell) in row.bytes().enumerate() {
            if cell == b'#' {
                let at = p + vec2(x as f32 * dims, y as f32 * dims);
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(at, Vec2::splat(dims)),
                    0,
                    GREEN,
                );
            }
        }
    }
}

impl App {
    pub(super) fn draw(&mut self, context: &egui::Context) {
        let t = self.text;
        egui::TopBottomPanel::top("header")
            .frame(
                Frame::new()
                    .fill(BACK)
                    .inner_margin(Margin::symmetric(20, 11)),
            )
            .show(context, |ui| {
                ui.horizontal(|ui| {
                    header_icon(ui, self.header_skin(context));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        heading(ui, "Skin Presets", 21.0);
                        hint(ui, "Minecraft");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t.get("Settings", "Настройки")).clicked() {
                            self.settings = true;
                        }
                        if self.cancel_login.is_some() {
                            if ui
                                .button(t.get("Cancel sign-in", "Отменить вход"))
                                .clicked()
                            {
                                if let Some(cancel) = &self.cancel_login {
                                    cancel.store(true, Ordering::Relaxed);
                                }
                            }
                        } else if let Some(profile) = &self.profile {
                            if ui
                                .button(RichText::new(&profile.name).color(GREEN))
                                .on_hover_text(t.get("Account", "Аккаунт"))
                                .clicked()
                            {
                                self.settings = true;
                            }
                        } else if ui
                            .add_enabled(
                                self.pending.is_none(),
                                Button::new(self.account_button_label()),
                            )
                            .clicked()
                        {
                            self.sign_in(context);
                        }
                    });
                });
            });
        if self.pending.is_some() || self.notice.is_some() {
            egui::TopBottomPanel::bottom("status")
                .frame(
                    Frame::new()
                        .fill(RAIL)
                        .inner_margin(Margin::symmetric(19, 7)),
                )
                .show(context, |ui| {
                    ui.horizontal(|ui| {
                        if self.pending.is_some() {
                            ui.spinner();
                            hint(
                                ui,
                                if self.cancel_login.is_some() {
                                    t.get(
                                        "Complete sign-in in your browser.",
                                        "Завершите вход в браузере.",
                                    )
                                } else if self.restoring_session {
                                    t.get(
                                        "Restoring Microsoft sign-in…",
                                        "Восстанавливаем вход Microsoft…",
                                    )
                                } else {
                                    t.get(
                                        "Contacting Minecraft services…",
                                        "Подключение к сервисам Minecraft…",
                                    )
                                },
                            );
                        } else if let Some(notice) = &self.notice {
                            let (message, color) = match notice {
                                Notice::Success(text) => (text, GREEN),
                                Notice::Error(text) => (text, ERROR),
                            };
                            ui.label(RichText::new(message).color(color));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(t.get("Dismiss", "Закрыть")).clicked() {
                                    self.notice = None;
                                }
                            });
                        }
                    });
                });
        }
        let preview_width = (context.screen_rect().width() * 0.31).clamp(258.0, 374.0);
        egui::SidePanel::left("skin preview")
            .exact_width(preview_width)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(RAIL)
                    .inner_margin(Margin::same(17))
                    .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .show(context, |ui| self.draw_preview(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BACK).inner_margin(Margin::same(22)))
            .show(context, |ui| {
                if self.editor_open {
                    ScrollArea::vertical()
                        .id_salt("preset editor")
                        .show(ui, |ui| self.draw_editor(ui));
                } else {
                    self.draw_library(ui);
                }
            });
        self.draw_modals(context);
    }

    fn draw_library(&mut self, ui: &mut Ui) {
        let t = self.text;
        let ready = self.can_edit_library();
        let presets = self
            .library
            .as_ref()
            .map(|lib| lib.data.presets.clone())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            heading(ui, t.get("Skin library", "Библиотека скинов"), 28.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(ready, primary(t.get("+ New preset", "+ Новый пресет")))
                    .clicked()
                {
                    self.begin_new_preset();
                }
            });
        });
        ui.add_space(10.0);
        if presets.is_empty() {
            container().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(12.0);
                heading(
                    ui,
                    t.get("Add your first skin", "Добавьте первый скин"),
                    20.0,
                );
                hint(
                    ui,
                    t.get(
                        "Drop a PNG here or create a preset.",
                        "Перетащите сюда PNG или создайте пресет.",
                    ),
                );
                ui.add_space(12.0);
            });
            return;
        }

        let spacing = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - 14.0).max(1.0);
        let columns = (((width + spacing) / (131.0 + spacing)).floor() as usize).clamp(2, 6);
        let card_width = (width - spacing * (columns - 1) as f32) / columns as f32;
        let rows = presets.len().div_ceil(columns);
        let mut chosen = None;
        let mut reorder = None;
        let grid_height = (ui.available_height() - 61.0).max(92.0);
        ScrollArea::vertical()
            .id_salt("preset cards")
            .drag_to_scroll(false)
            .auto_shrink([false, false])
            .max_height(grid_height)
            .show_rows(ui, CARD_HEIGHT, rows, |ui, visible_rows| {
                for row in visible_rows {
                    let start = row * columns;
                    let end = (start + columns).min(presets.len());
                    ui.horizontal_top(|ui| {
                        for preset in &presets[start..end] {
                            let selected = self.draft.id.as_deref() == Some(preset.id.as_str());
                            let image = self.thumbnail(preset);
                            let response = ui
                                .push_id(&preset.id, |ui| {
                                    ui.add_enabled_ui(ready, |ui| {
                                        preset_card(ui, t, preset, image, card_width, selected)
                                    })
                                    .inner
                                })
                                .inner;
                            if ready && let Some(drop) = preset_drop(ui, &response, &preset.id) {
                                reorder = Some(drop);
                            }
                            if response.double_clicked() || response.clicked() {
                                chosen = Some((preset.clone(), response.double_clicked()));
                            }
                        }
                    });
                }
            });
        if let Some((source, target, after)) = reorder
            && let Some(library) = &mut self.library
            && let Err(error) = library.move_preset(&source, &target, after)
        {
            self.fail(t.library_error(error));
        }
        if let Some((preset, edit)) = chosen {
            if self.draft.id.as_deref() != Some(preset.id.as_str()) {
                self.notice = None;
                self.select_preset(preset);
            }
            self.editor_open = edit;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    ready && self.draft.id.is_some(),
                    Button::new(t.get("Edit preset", "Изменить пресет")).min_size(vec2(0.0, 34.0)),
                )
                .clicked()
            {
                self.editor_open = true;
            }
            if ui
                .add_enabled(
                    self.pending.is_none() && self.can_save_preset(),
                    primary(self.apply_label()),
                )
                .clicked()
            {
                self.apply_preset(ui.ctx());
            }
        });
    }

    fn can_save_preset(&self) -> bool {
        self.can_edit_library()
            && self.library.is_some()
            && self.draft.skin.is_some()
            && self.draft.cape.is_explicit()
            && !self.draft.name.trim().is_empty()
    }

    fn apply_label(&self) -> &'static str {
        if self.account.is_some() {
            self.text.get("Apply to Minecraft", "Применить в Minecraft")
        } else {
            self.text
                .get("Apply on Minecraft.net", "Применить на Minecraft.net")
        }
    }

    fn draw_editor(&mut self, ui: &mut Ui) {
        let t = self.text;
        let new = self.draft.id.is_none();
        if ui
            .add_enabled(
                self.can_edit_library(),
                Button::new(t.get("‹ Skin library", "‹ Библиотека скинов")),
            )
            .clicked()
        {
            if self.draft_dirty {
                self.discard_draft = true;
            } else {
                self.return_to_gallery();
                return;
            }
        }
        ui.add_space(4.0);
        heading(
            ui,
            if new {
                t.get("New preset", "Новый пресет")
            } else {
                t.get("Edit preset", "Редактирование пресета")
            },
            30.0,
        );
        ui.add_space(9.0);
        self.draw_fields(ui);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let enabled = self.can_save_preset();
            if ui
                .add_enabled(enabled, primary(t.get("Save preset", "Сохранить пресет")))
                .clicked()
            {
                if self.save_preset().is_some() {
                    self.return_to_gallery();
                }
            }
            if ui
                .add_enabled(
                    enabled && self.pending.is_none(),
                    Button::new(self.apply_label()).min_size(vec2(0.0, 34.0)),
                )
                .clicked()
            {
                self.apply_preset(ui.ctx());
            }
            if !new
                && ui
                    .add_enabled(
                        self.can_edit_library(),
                        Button::new(RichText::new(t.get("Delete", "Удалить")).color(ERROR)),
                    )
                    .clicked()
            {
                self.delete = true;
            }
        });
    }

    fn draw_preview(&mut self, ui: &mut Ui) {
        let t = self.text;
        let url = self.cape_url(&self.draft.cape);
        if let Some(url) = &url {
            self.schedule_texture(ui.ctx(), url);
        }
        let cape = url
            .as_ref()
            .and_then(|url| self.profile_textures.get(url))
            .and_then(Option::as_ref);
        let skin = self.draft.skin.as_ref().map(|skin| &skin.image);
        let height = (ui.available_height() - 231.0).clamp(190.0, 538.0);
        heading(ui, t.get("Preview", "Предпросмотр"), 17.0);
        ui.add_space(2.0);
        if skin.is_some() {
            self.preview
                .show(ui, height, skin, cape, self.draft.model == ArmModel::Slim);
            ui.horizontal(|ui| {
                hint(ui, t.get("Drag to rotate", "Потяните для вращения"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(t.get("Turn", "Повернуть")).clicked() {
                        self.preview.turn();
                    }
                });
            });
            ui.add_space(7.0);
            let name = if self.draft.name.trim().is_empty() {
                t.get("Untitled skin", "Скин без имени")
            } else {
                self.draft.name.as_str()
            };
            ui.add(egui::Label::new(RichText::new(name).size(19.0).strong()).truncate());
            hint(ui, t.cape(&self.draft.cape));
        } else {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            ui.painter().rect_filled(rect, 9, TILE_STAGE);
            let message = if self.draft.id.is_some() {
                t.get("Skin PNG unavailable", "PNG скина недоступен")
            } else {
                t.get("Select or import a skin", "Выберите или загрузите скин")
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                message,
                egui::FontId::proportional(14.0),
                MUTED,
            );
        }
        ui.add_space(4.0);
        ui.separator();
        if ui
            .add_enabled(
                self.pending.is_none(),
                Button::new(t.get("Change cape only", "Сменить только плащ"))
                    .min_size(vec2(ui.available_width(), 34.0)),
            )
            .clicked()
        {
            let choice = self
                .account_capes()
                .iter()
                .find(|cape| cape.state.eq_ignore_ascii_case("active"))
                .map_or(CapeChoice::Hide, owned_choice);
            self.cape_dialog = Some(CapeDialog {
                target: CapeTarget::Account,
                choice,
            });
        }
    }

    fn draw_fields(&mut self, ui: &mut Ui) {
        let t = self.text;
        let enabled = self.can_edit_library();
        container().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_enabled_ui(enabled, |ui| {
                heading(ui, t.get("Preset name", "Название пресета"), 15.0);
                self.draft_dirty |= ui
                    .add_sized(
                        [ui.available_width(), 32.0],
                        TextEdit::singleline(&mut self.draft.name)
                            .hint_text(t.get("e.g. Survival", "Например, Выживание"))
                            .char_limit(80),
                    )
                    .changed();
                ui.add_space(5.0);
                heading(ui, t.get("Skin", "Скин"), 15.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    preview::paint_head(
                        ui.painter(),
                        rect,
                        self.draft.skin.as_ref().map(|skin| &skin.image),
                    );
                    ui.vertical(|ui| {
                        if let Some(skin) = &self.draft.skin {
                            ui.add(egui::Label::new(RichText::new(&skin.name).strong()).truncate());
                            hint(
                                ui,
                                format!("{} × {} px", skin.image.width(), skin.image.height()),
                            );
                        } else {
                            ui.label(t.get("Choose or drop a PNG", "Выберите или перетащите PNG"));
                            hint(ui, "64 × 64 / 64 × 32 px");
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button(t.get("Choose PNG", "Выбрать PNG")).clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("PNG", &["png"])
                            .pick_file()
                        {
                            self.import_file(&file);
                        }
                    }
                    if self.account.is_some()
                        && ui
                            .button(t.get("Use profile skin", "Скин из профиля"))
                            .clicked()
                    {
                        self.import_active_skin(ui.ctx());
                    }
                });
                ui.add_space(5.0);
                heading(ui, t.get("Arm model", "Модель рук"), 15.0);
                let previous_model = self.draft.model;
                ComboBox::from_id_salt("model")
                    .width((ui.available_width() - 18.0).max(160.0))
                    .selected_text(t.model(self.draft.model))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.draft.model,
                            ArmModel::Classic,
                            t.model(ArmModel::Classic),
                        );
                        ui.selectable_value(
                            &mut self.draft.model,
                            ArmModel::Slim,
                            t.model(ArmModel::Slim),
                        );
                    });
                self.draft_dirty |= self.draft.model != previous_model;
                ui.add_space(5.0);
                heading(ui, t.get("Cape", "Плащ"), 15.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(t.choose_cape()).clicked() {
                        self.cape_dialog = Some(CapeDialog {
                            target: CapeTarget::Preset,
                            choice: self.draft.cape.clone(),
                        });
                    }
                    if self.draft.cape.is_explicit() {
                        hint(ui, t.cape(&self.draft.cape));
                    }
                });
            });
        });
    }

    fn draw_modals(&mut self, context: &egui::Context) {
        if self.settings {
            self.draw_settings(context);
        } else if self.cape_dialog.is_some() {
            self.draw_cape_dialog(context);
        }
        if self.website.is_some() {
            self.draw_website_guide(context);
        }
        if self.discard_draft {
            let t = self.text;
            let response = Modal::new(egui::Id::new("discard preset edits")).show(context, |ui| {
                heading(
                    ui,
                    t.get("Discard unsaved changes?", "Выйти без сохранения?"),
                    21.0,
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(primary(t.get("Keep editing", "Продолжить редактирование")))
                        .clicked()
                    {
                        self.discard_draft = false;
                    }
                    if ui
                        .button(t.get("Discard changes", "Выйти без сохранения"))
                        .clicked()
                    {
                        self.return_to_gallery();
                    }
                });
            });
            if response.should_close() {
                self.discard_draft = false;
            }
        }
        if self.delete {
            let t = self.text;
            let response = Modal::new(egui::Id::new("delete")).show(context, |ui| {
                heading(ui, t.get("Delete this preset?", "Удалить пресет?"), 21.0);
                ui.label(&self.draft.name);
                ui.horizontal(|ui| {
                    if ui.button(t.get("Cancel", "Отмена")).clicked() {
                        self.delete = false;
                    }
                    if ui
                        .button(RichText::new(t.get("Delete", "Удалить")).color(ERROR))
                        .clicked()
                    {
                        self.delete = false;
                        self.remove_preset();
                    }
                });
            });
            if response.should_close() {
                self.delete = false;
            }
        }
    }

    fn draw_settings(&mut self, context: &egui::Context) {
        let t = self.text;
        let response = Modal::new(egui::Id::new("settings")).show(context, |ui| {
            ui.set_width(420.0);
            heading(ui, t.get("Settings", "Настройки"), 23.0);
            ui.add_space(2.0);
            heading(ui, t.get("Language", "Язык"), 16.0);
            if let Some(library) = &mut self.library {
                let before = library.data.language;
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut library.data.language,
                        Language::System,
                        t.get("System", "Системный"),
                    );
                    ui.selectable_value(&mut library.data.language, Language::Russian, "Русский");
                    ui.selectable_value(&mut library.data.language, Language::English, "English");
                });
                if library.data.language != before {
                    self.notice = None;
                    self.save_settings();
                }
            }
            ui.separator();
            heading(ui, t.get("Minecraft account", "Аккаунт Minecraft"), 16.0);
            if let Some(profile) = &self.profile {
                ui.label(RichText::new(&profile.name).color(GREEN).strong());
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(account) = self.account.clone() {
                    if ui
                        .add_enabled(
                            self.pending.is_none(),
                            Button::new(t.get("Refresh profile", "Обновить профиль")),
                        )
                        .clicked()
                    {
                        self.settings = false;
                        self.work(context, move || {
                            WorkResult::Update(account.profile(), UpdateKind::Refresh)
                        });
                    }
                } else if ui
                    .add_enabled(self.pending.is_none(), primary(self.account_button_label()))
                    .clicked()
                {
                    self.settings = false;
                    self.sign_in(context);
                }
                if (self.account.is_some() || self.saved_session != SavedSession::Missing)
                    && ui
                        .add_enabled(
                            self.pending.is_none(),
                            Button::new(t.get("Sign out", "Выйти")),
                        )
                        .clicked()
                {
                    self.notice = None;
                    self.sign_out();
                }
            });
            if let Some(library) = &self.library {
                ui.separator();
                hint(ui, t.get("Local data folder", "Папка локальных данных"));
                ui.label(RichText::new(library.root().display().to_string()).size(12.0));
            }
            if ui.button(t.get("Done", "Готово")).clicked() {
                self.settings = false;
                self.save_settings();
            }
        });
        if response.should_close() {
            self.settings = false;
            self.save_settings();
        }
    }

    fn draw_cape_dialog(&mut self, context: &egui::Context) {
        let Some(mut dialog) = self.cape_dialog.take() else {
            return;
        };
        let t = self.text;
        let mut confirm = false;
        let mut cancel = false;
        let mut visible_textures = Vec::new();
        let response = Modal::new(egui::Id::new("cape gallery")).show(context, |ui| {
            ui.set_width(488.0);
            let title = match dialog.target {
                CapeTarget::Preset => t.choose_cape(),
                CapeTarget::Account => t.get("Change cape only", "Сменить только плащ"),
            };
            heading(ui, title, 23.0);
            if let Some(profile) = &self.profile {
                hint(ui, &profile.name);
                if profile.capes.is_empty() {
                    hint(
                        ui,
                        t.get(
                            "This profile has no capes.",
                            "У этого профиля пока нет плащей.",
                        ),
                    );
                }
            } else if let Some(stop_login) = &self.cancel_login {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    hint(
                        ui,
                        t.get(
                            "Complete sign-in in your browser.",
                            "Завершите вход в браузере.",
                        ),
                    );
                    if ui
                        .button(t.get("Cancel sign-in", "Отменить вход"))
                        .clicked()
                    {
                        stop_login.store(true, Ordering::Relaxed);
                    }
                });
            } else {
                hint(
                    ui,
                    if matches!(self.saved_session, SavedSession::Stored(_)) {
                        t.get(
                            "Reconnect to load your capes.",
                            "Восстановите вход, чтобы загрузить свои плащи.",
                        )
                    } else {
                        t.get(
                            "Sign in with Microsoft to see your capes.",
                            "Войдите через Microsoft, чтобы увидеть свои плащи.",
                        )
                    },
                );
                if ui
                    .add_enabled(
                        self.pending.is_none(),
                        Button::new(self.account_button_label()),
                    )
                    .clicked()
                {
                    self.sign_in(context);
                }
                if let Some(Notice::Error(message)) = &self.notice {
                    ui.label(RichText::new(message).color(ERROR));
                }
            }
            ui.add_space(3.0);
            let grid_height = (context.screen_rect().height() - 260.0).clamp(165.0, 350.0);
            ScrollArea::vertical()
                .max_height(grid_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    visible_textures = cape_grid(
                        ui,
                        t,
                        self.account_capes(),
                        &mut dialog.choice,
                        &self.profile_textures,
                    );
                });
            ui.separator();
            let action = match (dialog.target, self.account.is_some()) {
                (CapeTarget::Preset, _) => t.get("Select", "Выбрать"),
                (CapeTarget::Account, true) => t.get("Apply cape", "Применить плащ"),
                (CapeTarget::Account, false) => {
                    t.get("Continue on Minecraft.net", "Перейти на Minecraft.net")
                }
            };
            ui.horizontal(|ui| {
                confirm = ui
                    .add_enabled(
                        self.pending.is_none() && self.cape_id(&dialog.choice).is_ok(),
                        primary(action),
                    )
                    .clicked();
                cancel = ui.button(t.get("Cancel", "Отмена")).clicked();
            });
        });
        for url in visible_textures {
            self.schedule_texture(context, &url);
        }
        if confirm {
            match dialog.target {
                CapeTarget::Preset => {
                    self.draft_dirty |= self.draft.cape != dialog.choice;
                    self.draft.cape = dialog.choice;
                }
                CapeTarget::Account => self.apply_cape_only(context, dialog.choice),
            }
        } else if !cancel && !response.should_close() {
            self.cape_dialog = Some(dialog);
        }
    }

    fn draw_website_guide(&mut self, context: &egui::Context) {
        let t = self.text;
        let Some(guide) = &self.website else { return };
        let url = t.get(account::PROFILE_URL, account::PROFILE_URL_RU);
        let mut close = false;
        let mut feedback = None;
        let response = Modal::new(egui::Id::new("website")).show(context, |ui| {
            ui.set_width(420.0);
            heading(
                ui,
                t.get("Apply on Minecraft.net", "Применить на Minecraft.net"),
                22.0,
            );
            ui.label(t.get(
                "Sign in to your Minecraft account in the browser.",
                "Войдите в свой аккаунт Minecraft в браузере.",
            ));
            if let Some(path) = &guide.skin_path {
                ui.label(format!(
                    "{} {}",
                    t.get("Choose the arm model", "Выберите модель рук"),
                    t.model(guide.model)
                ));
                hint(
                    ui,
                    t.get(
                        "Paste the copied PNG path into the upload dialog.",
                        "Вставьте скопированный путь к PNG в окно загрузки скина.",
                    ),
                );
                if ui
                    .button(t.get("Copy PNG path", "Скопировать путь к PNG"))
                    .on_hover_text(path)
                    .clicked()
                {
                    context.copy_text(path.clone());
                    feedback = Some(Notice::Success(
                        t.get("PNG path copied.", "Путь к PNG скопирован.").into(),
                    ));
                }
            }
            match &guide.cape {
                CapeChoice::Keep | CapeChoice::Named { .. } => {}
                CapeChoice::Hide => {
                    ui.label(t.get(
                        "Choose the option to wear no cape in the cape section.",
                        "В разделе плащей выберите вариант «Без плаща».",
                    ));
                }
                CapeChoice::Owned { label, .. } => {
                    ui.label(format!(
                        "{} «{label}».",
                        t.get("Equip the cape", "Наденьте плащ")
                    ));
                }
            }
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(primary(
                        t.get("Open Minecraft.net", "Открыть Minecraft.net"),
                    ))
                    .clicked()
                {
                    if let Some(path) = &guide.skin_path {
                        context.copy_text(path.clone());
                    }
                    if webbrowser::open(url).is_err() {
                        close = true;
                        feedback = Some(Notice::Error(
                            t.get("Could not open the browser.", "Не удалось открыть браузер.")
                                .into(),
                        ));
                    }
                }
                if ui.button(t.get("Close", "Закрыть")).clicked() {
                    close = true;
                }
            });
        });
        if let Some(feedback) = feedback {
            self.notice = Some(feedback);
        }
        if close || response.should_close() {
            self.website = None;
        }
    }
}

fn preset_card(
    ui: &mut Ui,
    t: Text,
    preset: &Preset,
    skin: Option<&RgbaImage>,
    width: f32,
    selected: bool,
) -> egui::Response {
    let response = ui.add_sized(
        vec2(width, CARD_HEIGHT),
        Button::new(RichText::new(&preset.name).color(Color32::TRANSPARENT))
            .min_size(vec2(width, CARD_HEIGHT))
            .truncate()
            .sense(Sense::click_and_drag())
            .selected(selected),
    );
    let rect = response.rect;
    if ui.is_rect_visible(rect) {
        let stage = egui::Rect::from_min_max(
            rect.min + vec2(6.0, 6.0),
            rect.right_bottom() - vec2(6.0, 31.0),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(stage, 5, TILE_STAGE);
        if let Some(skin) = skin {
            preview::paint_skin_thumbnail(&painter, stage, skin, preset.model == ArmModel::Slim);
        } else {
            paint_card_text(
                &painter,
                rect.width() - 20.0,
                stage.center(),
                t.get("PNG unavailable", "PNG недоступен"),
                12.0,
                MUTED,
            );
        }
        paint_card_text(
            &painter,
            rect.width() - 18.0,
            rect.center_bottom() - vec2(0.0, 16.0),
            &preset.name,
            14.0,
            TEXT,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(format!("{}\n{}", preset.name, t.cape(&preset.cape)))
}

fn preset_drop(ui: &Ui, response: &egui::Response, id: &str) -> Option<(String, String, bool)> {
    let button = egui::PointerButton::Primary;
    if response.drag_started_by(button) {
        response.dnd_set_drag_payload(PresetDrag(id.to_owned()));
    }

    let source = response.dnd_hover_payload::<PresetDrag>()?;
    if source.0 == id {
        return None;
    }
    let pointer = ui.ctx().pointer_interact_pos()?;
    let card = response.rect;
    let after = pointer.x > card.center().x;
    let x = if after { card.right() } else { card.left() };
    ui.painter().vline(
        x,
        card.top() + 4.0..=card.bottom() - 4.0,
        Stroke::new(3.0_f32, GREEN),
    );
    if ui.input(|input| input.pointer.button_released(button)) {
        let source = response.dnd_release_payload::<PresetDrag>()?;
        return Some((source.0.clone(), id.to_owned(), after));
    }
    None
}

fn paint_card_text(
    painter: &egui::Painter,
    width: f32,
    center: egui::Pos2,
    text: &str,
    size: f32,
    color: Color32,
) {
    let bounds = egui::Rect::from_center_size(center, vec2(width, size + 6.0));
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    let galley = painter.layout_job(job);
    painter
        .with_clip_rect(bounds)
        .galley(center - galley.size() * 0.5, galley, color);
}

fn owned_choice(cape: &account::Cape) -> CapeChoice {
    CapeChoice::Owned {
        id: cape.id.clone(),
        label: cape.alias.clone(),
    }
}

fn cape_grid(
    ui: &mut Ui,
    t: Text,
    capes: &[account::Cape],
    choice: &mut CapeChoice,
    textures: &HashMap<String, Option<RgbaImage>>,
) -> Vec<String> {
    let mut visible_textures = Vec::new();
    egui::Grid::new("account cape tiles")
        .num_columns(3)
        .spacing(vec2(9.0, 9.0))
        .show(ui, |ui| {
            let no_cape = CapeChoice::Hide;
            if cape_tile(ui, t.cape(&no_cape), *choice == no_cape, false, None).clicked() {
                *choice = no_cape;
            }
            for (index, cape) in capes.iter().enumerate() {
                let selected = matches!(choice, CapeChoice::Owned { id, .. }
                    if id.eq_ignore_ascii_case(&cape.id));
                let texture = textures.get(&cape.url).and_then(Option::as_ref);
                let response = cape_tile(ui, &cape.alias, selected, true, texture);
                if ui.is_rect_visible(response.rect) && !textures.contains_key(&cape.url) {
                    visible_textures.push(cape.url.clone());
                }
                let hover = if cape.state.eq_ignore_ascii_case("active") {
                    format!("{} · {}", cape.alias, t.get("Equipped", "Надет"))
                } else {
                    cape.alias.clone()
                };
                if response.on_hover_text(hover).clicked() {
                    *choice = owned_choice(cape);
                }
                if (index + 2) % 3 == 0 {
                    ui.end_row();
                }
            }
        });
    visible_textures
}

fn cape_tile(
    ui: &mut Ui,
    title: &str,
    selected: bool,
    owned: bool,
    texture: Option<&RgbaImage>,
) -> egui::Response {
    let response = ui.add(
        Button::new(RichText::new(title).color(Color32::TRANSPARENT))
            .min_size(vec2(148.0, 110.0))
            .truncate()
            .selected(selected),
    );
    let rect = response.rect;
    if ui.is_rect_visible(rect) {
        let stage =
            egui::Rect::from_center_size(rect.center_top() + vec2(0.0, 40.0), vec2(60.0, 59.0));
        if owned {
            preview::paint_cape(ui.painter(), stage, texture);
        } else {
            let center = stage.center();
            let line = Stroke::new(2.0_f32, MUTED);
            ui.painter().circle_stroke(center, 14.0, line);
            ui.painter()
                .line_segment([center - vec2(9.0, -9.0), center + vec2(9.0, -9.0)], line);
        }
        paint_card_text(
            ui.painter(),
            rect.width() - 14.0,
            rect.center_bottom() - vec2(0.0, 16.0),
            title,
            14.0,
            TEXT,
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gallery_labels(capes: &[account::Cape]) -> Vec<String> {
        let context = egui::Context::default();
        let draw = || {
            context.run(egui::RawInput::default(), |context| {
                egui::CentralPanel::default().show(context, |ui| {
                    let mut legacy = CapeChoice::Named {
                        label: "Offline name".into(),
                    };
                    cape_grid(ui, Text(false), capes, &mut legacy, &HashMap::new());
                });
            })
        };
        let _ = draw();
        let mut labels: Vec<_> = draw()
            .shapes
            .into_iter()
            .filter_map(|clipped| {
                if let egui::Shape::Text(text) = clipped.shape {
                    Some(text.galley.text().to_owned())
                } else {
                    None
                }
            })
            .collect();
        labels.sort_unstable();
        labels.dedup();
        labels
    }

    #[test]
    fn gallery_shows_no_cape_and_every_owned_cape_only() {
        let profile: Profile = serde_json::from_str(
            r#"{
            "name": "Sample",
            "capes": [
                {"id": "001", "url": "one", "state": "ACTIVE", "alias": "First Cape"},
                {"id": "002", "url": "two", "state": "INACTIVE", "alias": "Second Cape"}
            ]
        }"#,
        )
        .unwrap();

        assert_eq!(gallery_labels(&[]), ["No cape"]);
        assert_eq!(
            gallery_labels(&profile.capes),
            ["First Cape", "No cape", "Second Cape"]
        );
    }
}
