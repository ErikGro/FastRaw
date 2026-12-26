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

#[cfg(test)]
mod tests {
    use super::{Settings, zoom};
    use gpui_kit::component::{ActiveTheme as _, Root, Theme, ThemeMode};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, TestAppContext, VisualTestContext, Window,
    };

    struct SettingsView;

    impl Render for SettingsView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Settings
        }
    }

    fn open_settings(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(|cx| {
            gpui_kit::init(cx);
            zoom::init(cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let settings = cx.new(|_| SettingsView);
            Root::new(settings, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx
    }

    #[gpui_kit::test]
    fn choosing_a_theme_applies_it(cx: &mut TestAppContext) {
        let cx = open_settings(cx);

        cx.update(|window, cx| {
            Theme::change(ThemeMode::Light, None, cx);
            window.click("theme-dark", cx);
            assert!(cx.theme().is_dark());
            assert_eq!(window.find("theme-dark").checked(), Some(true));
            window.click("theme-light", cx);
            assert!(!cx.theme().is_dark());
        });
    }

    #[gpui_kit::test]
    fn the_ui_scale_buttons_step_through_the_levels(cx: &mut TestAppContext) {
        let cx = open_settings(cx);
        let scale_after_click = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.click(id, cx);
                window.render_frame(cx);
                window.find("ui-scale-value").label().map(str::to_owned)
            })
        };
        let disabled = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, _| window.find(id).disabled() == Some(true))
        };

        cx.update(|window, _| {
            assert_eq!(window.find("ui-scale-value").label(), Some("100%"));
        });
        for level in ["110%", "125%", "150%"] {
            assert_eq!(
                scale_after_click("ui-scale-larger", cx).as_deref(),
                Some(level)
            );
        }
        assert!(disabled("ui-scale-larger", cx));
        assert!(!disabled("ui-scale-smaller", cx));

        for level in ["125%", "110%", "100%", "90%", "80%", "75%", "67%", "50%"] {
            assert_eq!(
                scale_after_click("ui-scale-smaller", cx).as_deref(),
                Some(level)
            );
        }
        assert!(disabled("ui-scale-smaller", cx));
        assert!(!disabled("ui-scale-larger", cx));

        cx.update(|window, cx| {
            window.press("secondary-0", cx);
            window.render_frame(cx);
            assert_eq!(window.find("ui-scale-value").label(), Some("100%"));
        });
        assert!(!disabled("ui-scale-smaller", cx));
        assert!(!disabled("ui-scale-larger", cx));

        cx.update(|window, cx| {
            let reached = (0..10).any(|_| {
                window.press("tab", cx);
                window.find("ui-scale-larger").focused() == Some(true)
            });
            assert!(reached, "Tab reaches the plus button");
            for (key, level) in [("enter", "110%"), ("space", "125%")] {
                window.press(key, cx);
                assert_eq!(window.find("ui-scale-value").label(), Some(level));
            }
        });
    }
}
