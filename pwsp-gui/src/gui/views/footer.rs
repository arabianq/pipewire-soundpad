use crate::gui::SoundpadGui;
use egui::{AtomExt, Button, RichText, Slider, Ui, Vec2};
use egui_material_icons::icons::*;
use pwsp_lib::types::gui::SliderLatch;
use rust_i18n::t;

/// Masters go past 100% on purpose: amplifying the mic feed without deafening yourself is
/// the point of splitting the two paths.
const MAX_MASTER_VOLUME: f32 = 2.0;
const VOLUME_SLIDER_WIDTH: f32 = 90.0;
const ICON_SIZE: f32 = 18.0;
/// Fixes the row height before anything is placed in it.
///
/// A horizontal layout centres each widget against the row height known at the time, so a
/// row that grows while being filled leaves whatever was added first sitting too high.
const FOOTER_ROW_HEIGHT: f32 = 24.0;

impl SoundpadGui {
    pub fn draw_footer(&mut self, ui: &mut Ui) {
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.set_min_height(FOOTER_ROW_HEIGHT);

            self.draw_monitoring_volume(ui);
            self.draw_mic_volume(ui);

            // Right-aligns the icon buttons. Clamped because a negative value pushes them
            // out of view instead of merely crowding them.
            let spacer = ui.available_width() - ICON_SIZE * 2.0 - ui.spacing().item_spacing.x * 2.0;
            ui.add_space(spacer.max(0.0));

            self.draw_hotkeys_button(ui);
            self.draw_settings_button(ui);
        });
    }

    fn draw_monitoring_volume(&mut self, ui: &mut Ui) {
        let state = &mut self.app_state;
        state
            .monitoring_volume
            .sync(self.audio_player_state.monitoring_volume);
        let icon = Self::get_volume_icon(state.monitoring_volume.value);
        Self::draw_master_volume(
            ui,
            &mut state.monitoring_volume,
            &mut state.last_monitoring_volume,
            icon,
            &t!("gui.monitoring_volume"),
        );
    }

    fn draw_mic_volume(&mut self, ui: &mut Ui) {
        let state = &mut self.app_state;
        state.mic_volume.sync(self.audio_player_state.mic_volume);
        let icon = if state.mic_volume.value <= 0.0 {
            ICON_MIC_OFF.codepoint
        } else {
            ICON_MIC.codepoint
        };
        Self::draw_master_volume(
            ui,
            &mut state.mic_volume,
            &mut state.last_mic_volume,
            icon,
            &t!("gui.mic_volume"),
        );
    }

    fn draw_master_volume(
        ui: &mut Ui,
        latch: &mut SliderLatch,
        last_volume: &mut Option<f32>,
        icon: &str,
        label: &str,
    ) {
        let response = ui
            .add_sized(
                [ICON_SIZE, FOOTER_ROW_HEIGHT],
                Button::new(RichText::new(icon).size(ICON_SIZE)).frame(false),
            )
            .on_hover_text(format!("{label}: {:.0}%", latch.value * 100.0));

        if response.clicked() {
            latch.toggle_mute(last_volume);
        }

        // A Slider draws its rail at spacing().slider_width regardless of what add_sized
        // allocates, so both need the same number or the widget overruns its space.
        ui.spacing_mut().slider_width = VOLUME_SLIDER_WIDTH;

        let slider = Slider::new(&mut latch.value, 0.0..=MAX_MASTER_VOLUME)
            .show_value(false)
            .step_by(0.01);
        let response = ui.add_sized([VOLUME_SLIDER_WIDTH, FOOTER_ROW_HEIGHT], slider);

        if response.drag_stopped() {
            latch.dragged = true;
        }

        latch.handle_scroll(&response, 0.0..=MAX_MASTER_VOLUME, 0.01);
    }

    fn draw_hotkeys_button(&mut self, ui: &mut Ui) {
        let hotkeys_button =
            Button::new(ICON_KEYBOARD.atom_size(Vec2::new(18.0, 18.0))).frame(false);
        let hotkeys_button_response = ui.add_sized([ICON_SIZE, FOOTER_ROW_HEIGHT], hotkeys_button);
        if hotkeys_button_response.clicked() {
            self.app_state.show_hotkeys = true;
        }
        hotkeys_button_response.on_hover_text("Hotkeys (H)");
    }

    fn draw_settings_button(&mut self, ui: &mut Ui) {
        let settings_button =
            Button::new(ICON_SETTINGS.atom_size(Vec2::new(18.0, 18.0))).frame(false);
        let settings_button_response =
            ui.add_sized([ICON_SIZE, FOOTER_ROW_HEIGHT], settings_button);
        if settings_button_response.clicked() {
            self.app_state.show_settings = true;
        }
    }
}
