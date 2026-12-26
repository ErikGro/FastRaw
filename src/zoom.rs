use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{Action, App, KeyBinding, actions, px};

actions!(zoom, [ZoomIn, ZoomOut, ActualSize]);

/// In percent. The largest is where the icons still fit into the collapsed sidebar, which has a
/// fixed width.
const LEVELS: [u32; 9] = [50, 67, 75, 80, 90, 100, 110, 125, 150];
const FONT_SIZE: f32 = 16.0;

pub fn init(cx: &mut App) {
    // The menu shows the first shortcut of an action. Plus and equals share a key on US keyboards.
    let bindings = [
        shortcut("secondary-+", ZoomIn, cx),
        shortcut("secondary-=", ZoomIn, cx),
        shortcut("secondary--", ZoomOut, cx),
        shortcut("secondary-0", ActualSize, cx),
    ];
    cx.bind_keys(bindings);
    cx.on_action(|_: &ZoomIn, cx| zoom_in(cx));
    cx.on_action(|_: &ZoomOut, cx| zoom_out(cx));
    cx.on_action(|_: &ActualSize, cx| set_percent(100, cx));
}

/// How much larger everything is than at its actual size. Sizes in `rem` already contain it.
pub fn factor(cx: &App) -> f32 {
    f32::from(cx.theme().font_size) / FONT_SIZE
}

pub fn percent(cx: &App) -> u32 {
    (factor(cx) * 100.0).round() as u32
}

pub fn zoom_in(cx: &mut App) {
    set_percent(next_larger(percent(cx)), cx);
}

pub fn zoom_out(cx: &mut App) {
    set_percent(next_smaller(percent(cx)), cx);
}

pub fn can_zoom_in(cx: &App) -> bool {
    next_larger(percent(cx)) != percent(cx)
}

pub fn can_zoom_out(cx: &App) -> bool {
    next_smaller(percent(cx)) != percent(cx)
}

/// The kit takes the size of a `rem` from the theme's font size, so nothing else holds the zoom.
fn set_percent(percent: u32, cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_size = px(FONT_SIZE * percent as f32 / 100.0);
    });
}

fn next_larger(percent: u32) -> u32 {
    LEVELS
        .into_iter()
        .find(|level| *level > percent)
        .unwrap_or(percent)
}

fn next_smaller(percent: u32) -> u32 {
    LEVELS
        .into_iter()
        .rfind(|level| *level < percent)
        .unwrap_or(percent)
}

fn shortcut(keys: &str, action: impl Action, cx: &App) -> KeyBinding {
    KeyBinding::load(keys, Box::new(action), None, false, None, cx).expect("the shortcut is valid")
}

#[cfg(test)]
mod tests {
    use super::{LEVELS, next_larger, next_smaller, percent};
    use gpui_kit::component::{Root, Theme, ThemeMode};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Empty, Render, TestAppContext, VisualTestContext};

    struct Blank;

    impl Render for Blank {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            Empty
        }
    }

    fn open_window(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::init(cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let blank = cx.new(|_| Blank);
            Root::new(blank, window, cx)
        });
        cx
    }

    fn percent_after(key: &str, cx: &mut VisualTestContext) -> u32 {
        cx.update(|window, cx| window.press(key, cx));
        cx.run_until_parked();
        cx.update(|_, cx| percent(cx))
    }

    #[test]
    fn the_levels_go_up_and_down_and_stop_at_the_ends() {
        for levels in LEVELS.windows(2) {
            assert_eq!(next_larger(levels[0]), levels[1]);
            assert_eq!(next_smaller(levels[1]), levels[0]);
        }
        assert_eq!(next_larger(150), 150);
        assert_eq!(next_smaller(50), 50);
    }

    #[gpui_kit::test]
    fn the_shortcuts_zoom(cx: &mut TestAppContext) {
        let cx = open_window(cx);
        assert_eq!(percent_after("secondary-+", cx), 110);
        assert_eq!(percent_after("secondary-=", cx), 125);
        assert_eq!(percent_after("secondary--", cx), 110);
        assert_eq!(percent_after("secondary-0", cx), 100);

        for level in [90, 80, 75, 67, 50, 50] {
            assert_eq!(percent_after("secondary--", cx), level);
        }
        for level in [67, 75, 80, 90, 100, 110, 125, 150, 150] {
            assert_eq!(percent_after("secondary-+", cx), level);
        }
    }

    #[gpui_kit::test]
    fn another_theme_keeps_the_zoom(cx: &mut TestAppContext) {
        let cx = open_window(cx);
        percent_after("secondary-+", cx);
        cx.update(|window, cx| {
            for mode in [ThemeMode::Dark, ThemeMode::Light] {
                Theme::change(mode, Some(window), cx);
                assert_eq!(percent(cx), 110);
            }
        });
    }
}
