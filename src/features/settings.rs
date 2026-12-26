use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::form::{Field, Form};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Theme, ThemeMode, h_flex};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, rems,
};

use crate::ui::zoom;

const THEME_MODES: [ThemeMode; 2] = [ThemeMode::Light, ThemeMode::Dark];

/// The settings screen. It keeps no state of its own: the active theme is the setting.
#[derive(IntoElement)]
pub struct Settings;

impl RenderOnce for Settings {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let selected = THEME_MODES.iter().position(|mode| *mode == cx.theme().mode);

        Form::new()
            .child(
                Field::new().label("Theme").child(
                    RadioGroup::horizontal("theme")
                        .children(THEME_MODES.map(theme_option))
                        .selected_index(selected)
                        .on_change(|index, window, cx| {
                            Theme::change(THEME_MODES[*index], Some(window), cx);
                        }),
                ),
            )
            .child(Field::new().label("UI scale").child(ui_scale(cx)))
    }
}

fn theme_option(mode: ThemeMode) -> Radio {
    match mode {
        ThemeMode::Light => Radio::new("theme-light").label("Light"),
        ThemeMode::Dark => Radio::new("theme-dark").label("Dark"),
    }
}

fn ui_scale(cx: &App) -> impl IntoElement {
    let percent = format!("{}%", zoom::percent(cx));
    h_flex()
        .gap_2()
        .items_center()
        .child(
            Button::new("ui-scale-smaller")
                .icon(IconName::Minus)
                .accessibility_label("Decrease UI scale")
                .disabled(!zoom::can_zoom_out(cx))
                .on_click(|_, _, cx| zoom::zoom_out(cx)),
        )
        .child(
            // A fixed width keeps the buttons in place while the value changes.
            div()
                .id("ui-scale-value")
                .test_support()
                .role(Role::Status)
                .aria_label(percent.clone())
                .w(rems(3.))
                .text_center()
                .child(percent),
        )
        .child(
            Button::new("ui-scale-larger")
                .icon(IconName::Plus)
                .accessibility_label("Increase UI scale")
                .disabled(!zoom::can_zoom_in(cx))
                .on_click(|_, _, cx| zoom::zoom_in(cx)),
        )
}
