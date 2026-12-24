use gpui_kit::component::form::{Field, Form};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{App, IntoElement, ParentElement as _, RenderOnce, Window};

const THEME_MODES: [ThemeMode; 2] = [ThemeMode::Light, ThemeMode::Dark];

/// The settings screen. It keeps no state of its own: the active theme is the setting.
#[derive(IntoElement)]
pub struct Settings;

impl RenderOnce for Settings {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let selected = THEME_MODES.iter().position(|mode| *mode == cx.theme().mode);

        Form::new().child(
            Field::new().label("Theme").child(
                RadioGroup::horizontal("theme")
                    .children(THEME_MODES.map(theme_option))
                    .selected_index(selected)
                    .on_change(|index, window, cx| {
                        Theme::change(THEME_MODES[*index], Some(window), cx);
                    }),
            ),
        )
    }
}

fn theme_option(mode: ThemeMode) -> Radio {
    match mode {
        ThemeMode::Light => Radio::new("theme-light").label("Light"),
        ThemeMode::Dark => Radio::new("theme-dark").label("Dark"),
    }
}
