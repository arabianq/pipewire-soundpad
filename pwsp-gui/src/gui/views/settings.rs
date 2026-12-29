use crate::{gui::SoundpadGui, locale};
use egui::{Align, Button, Color32, ComboBox, Layout, RichText, Slider, Ui};
use egui_material_icons::icons::ICON_ARROW_BACK;
use pwsp_lib::{
    types::config::{ActiveHotkeyBackend, HotkeyBackend, PreferredTheme},
    utils::gui::{get_daemon_config, update_daemon_config},
};
use rust_i18n::t;

impl SoundpadGui {
    pub fn draw_settings(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            // --------- Back Button and Title ----------
            ui.horizontal_top(|ui| {
                let back_button = Button::new(ICON_ARROW_BACK).frame(false);
                let back_button_response = ui.add(back_button);
                if back_button_response.clicked() {
                    self.app_state.show_settings = false;
                }

                ui.add_space(ui.available_width() / 2.0 - 40.0);

                ui.label(
                    RichText::new(t!("gui.settings.header"))
                        .color(Color32::WHITE)
                        .monospace(),
                );
            });
            // --------------------------------

            ui.separator();
            ui.add_space(20.0);

            // --------- Checkboxes ----------
            let save_volume_response = ui.checkbox(
                &mut self.config.save_volume,
                t!("gui.settings.remember_volume"),
            );
            let save_volume_multiplier_response = ui.checkbox(
                &mut self.config.save_volume_multiplier,
                t!("gui.settings.remember_volume_multiplier"),
            );
            let save_input_response =
                ui.checkbox(&mut self.config.save_input, t!("gui.settings.remember_mic"));
            let save_scale_response = ui.checkbox(
                &mut self.config.save_scale_factor,
                t!("gui.settings.remember_ui_scale"),
            );
            let pause_on_exit_response = ui.checkbox(
                &mut self.config.pause_on_exit,
                t!("gui.settings.pause_on_window_close"),
            );

            if save_volume_response.changed()
                || save_volume_multiplier_response.changed()
                || save_input_response.changed()
                || save_scale_response.changed()
                || pause_on_exit_response.changed()
            {
                self.config.save_to_file().ok();
            }
            // --------------------------------

            ui.separator();

            // ---------- Selectors -----------
            self.draw_mic_selection(ui);
            self.draw_output_selection(ui);
            self.draw_language_selection(ui);
            self.draw_hotkey_backend_selection(ui);

            let mut selected_theme = self.config.preferred_theme.clone();
            ComboBox::from_label(t!("gui.settings.theme.label"))
                .selected_text(match self.config.preferred_theme {
                    PreferredTheme::System => t!("gui.settings.theme.system"),
                    PreferredTheme::Light => t!("gui.settings.theme.light"),
                    PreferredTheme::Dark => t!("gui.settings.theme.dark"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut selected_theme,
                        PreferredTheme::System,
                        t!("gui.settings.theme.system"),
                    );
                    ui.selectable_value(
                        &mut selected_theme,
                        PreferredTheme::Light,
                        t!("gui.settings.theme.light"),
                    );
                    ui.selectable_value(
                        &mut selected_theme,
                        PreferredTheme::Dark,
                        t!("gui.settings.theme.dark"),
                    );
                });

            if selected_theme != self.config.preferred_theme {
                self.config.preferred_theme = selected_theme;
                self.config.save_to_file().ok();
            }
            // --------------------------------

            ui.separator();

            // ----------- Sliders ------------
            // Volume multiplier
            self.app_state
                .volume_multiplier
                .sync(self.audio_player_state.volume_multiplier);

            ui.horizontal(|ui| {
                let slider = Slider::new(&mut self.app_state.volume_multiplier.value, 0.01..=3.0);
                let response = ui.add(slider);
                ui.label(t!("gui.settings.volume_multiplier"));

                if response.changed() {
                    // This condition is required to avoid spamming requests while dragging, but to allow changing the value via TextEdit
                    if !response.dragged() || (response.dragged() && response.drag_stopped()) {
                        self.app_state.volume_multiplier.dragged = true;
                    }
                }
                self.app_state
                    .volume_multiplier
                    .handle_scroll(&response, 0.01..=3.0, 0.01);
            });
            // --------------------------------

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!(
                        "gui.settings.version",
                        version = env!("CARGO_PKG_VERSION")
                    ));
                    ui.label(t!(
                        "gui.settings.daemon_version",
                        version = self.audio_player_state.daemon_version
                    ))
                });
            });
        });
    }

    fn draw_mic_selection(&mut self, ui: &mut Ui) {
        let mics = &self.audio_player_state.all_inputs_sorted;

        let mut selected_input = self.audio_player_state.current_input.to_owned();
        let prev_input = selected_input.to_owned();
        ComboBox::from_label(t!("gui.choose_mic_select"))
            .height(30.0)
            .selected_text(
                self.audio_player_state
                    .all_inputs
                    .get(&selected_input)
                    .unwrap_or(&String::new()),
            )
            .show_ui(ui, |ui| {
                for name in mics {
                    if let Some(nick) = self.audio_player_state.all_inputs.get(name) {
                        ui.selectable_value(&mut selected_input, name.clone(), nick);
                    }
                }
            });

        if selected_input != prev_input {
            self.set_input(selected_input);
        }
    }

    fn draw_output_selection(&mut self, ui: &mut Ui) {
        let outputs = &self.audio_player_state.all_outputs_sorted;

        let mut selected_output = self.audio_player_state.current_output.to_owned();
        let prev_output = selected_output.to_owned();

        // An empty selection means no device is pinned.
        let selected_text = self
            .audio_player_state
            .all_outputs
            .get(&selected_output)
            .cloned()
            .unwrap_or_else(|| t!("gui.default_output").to_string());

        ComboBox::from_label(t!("gui.choose_output_select"))
            .height(30.0)
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                // Listed first so pinning a device stays undoable.
                ui.selectable_value(
                    &mut selected_output,
                    String::new(),
                    t!("gui.default_output"),
                );
                for name in outputs {
                    if let Some(nick) = self.audio_player_state.all_outputs.get(name) {
                        ui.selectable_value(&mut selected_output, name.clone(), nick);
                    }
                }
            });

        if selected_output != prev_output {
            self.set_output(selected_output);
        }
    }

    fn draw_language_selection(&mut self, ui: &mut Ui) {
        let mut selected = self.config.forced_lang.clone();
        let previous = selected.clone();

        let selected_text = match &selected {
            Some(code) => locale::display_name(code).to_string(),
            None => t!("gui.settings.language.system").to_string(),
        };

        ComboBox::from_label(t!("gui.settings.language.label"))
            .height(30.0)
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                // Listed first so picking a language stays undoable.
                ui.selectable_value(&mut selected, None, t!("gui.settings.language.system"));
                for code in locale::available() {
                    let name = locale::display_name(&code);
                    ui.selectable_value(&mut selected, Some(code.clone()), name);
                }
            });

        if selected != previous {
            self.config.forced_lang = selected;
            self.config.save_to_file().ok();
            locale::apply(&self.config);
        }
    }

    fn draw_hotkey_backend_selection(&mut self, ui: &mut Ui) {
        let current = *self
            .app_state
            .hotkey_backend_setting
            .get_or_insert_with(|| {
                get_daemon_config()
                    .map(|c| c.hotkey_backend)
                    .unwrap_or_default()
            });

        let mut selected = current;
        let label_for = |backend: HotkeyBackend| match backend {
            HotkeyBackend::Auto => t!("gui.settings.hotkey_backend.auto"),
            HotkeyBackend::Portal => t!("gui.settings.hotkey_backend.portal"),
            HotkeyBackend::Evdev => t!("gui.settings.hotkey_backend.evdev"),
            HotkeyBackend::Disabled => t!("gui.settings.hotkey_backend.disabled"),
        };

        let active_name = match self.audio_player_state.active_hotkey_backend {
            ActiveHotkeyBackend::Portal => t!("gui.settings.hotkey_backend.portal"),
            ActiveHotkeyBackend::Evdev => t!("gui.settings.hotkey_backend.evdev"),
            ActiveHotkeyBackend::None => t!("gui.settings.hotkey_backend.disabled"),
        };

        ui.horizontal(|ui| {
            ComboBox::from_label(t!("gui.settings.hotkey_backend.label"))
                .selected_text(label_for(current))
                .show_ui(ui, |ui| {
                    for option in [
                        HotkeyBackend::Auto,
                        HotkeyBackend::Portal,
                        HotkeyBackend::Evdev,
                        HotkeyBackend::Disabled,
                    ] {
                        ui.selectable_value(&mut selected, option, label_for(option));
                    }
                });

            ui.label(
                RichText::new(t!(
                    "gui.settings.hotkey_backend.active",
                    backend = active_name
                ))
                .color(Color32::GRAY)
                .small(),
            );
        });

        if selected != current {
            self.app_state.hotkey_backend_setting = Some(selected);
            if let Ok(mut daemon_config) = get_daemon_config() {
                daemon_config.hotkey_backend = selected;
                update_daemon_config(&daemon_config).ok();
            }
        }
    }
}
