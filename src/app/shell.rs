use std::path::PathBuf;

#[cfg(debug_assertions)]
use gpui_kit::App;
use gpui_kit::assets::IconName;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem, SidebarToggleButton,
};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};

#[cfg(debug_assertions)]
use super::debug_menu::OpenDemo;
use crate::features::browser::{Browser, OpenPhoto};
use crate::features::editor::Editor;
use crate::features::settings::Settings;
use crate::ui::zoom;

/// The kit's own default, which doesn't follow the zoom.
const SIDEBAR_WIDTH: f32 = 255.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Browse,
    Editor,
    Settings,
}

impl Screen {
    const ALL: [Self; 3] = [Self::Browse, Self::Editor, Self::Settings];

    fn id(self) -> &'static str {
        match self {
            Self::Browse => "browse",
            Self::Editor => "editor",
            Self::Settings => "settings",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Browse => "Browse",
            Self::Editor => "Editor",
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Browse => IconName::LayoutGrid,
            Self::Editor => IconName::Image,
            Self::Settings => IconName::Settings,
        }
    }
}

/// The window's content: navigation on the left, the chosen screen on the right.
pub struct Shell {
    screen: Screen,
    sidebar_collapsed: bool,
    browser: Entity<Browser>,
    editor: Entity<Editor>,
    _open_photo: Subscription,
}

impl Shell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        #[cfg(debug_assertions)]
        Self::handle_open_demo(cx);
        let browser = cx.new(Browser::new);
        let _open_photo = cx.subscribe(&browser, |this, _, OpenPhoto(path), cx| {
            this.open_in_editor(path.clone(), cx);
        });
        Self {
            screen: Screen::Editor,
            sidebar_collapsed: false,
            browser,
            editor: cx.new(|_| Editor::new()),
            _open_photo,
        }
    }

    fn open_in_editor(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.screen = Screen::Editor;
        self.editor.update(cx, |editor, cx| editor.open(path, cx));
        cx.notify();
    }

    #[cfg(debug_assertions)]
    fn handle_open_demo(cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        App::on_action(cx, move |action: &OpenDemo, cx| {
            // It fails only when the window is closed, and then there is nowhere to show the photo.
            let _ = shell.update(cx, |this, cx| this.open_in_editor(action.path.clone(), cx));
        });
    }

    fn menu(&self, cx: &mut Context<Self>) -> SidebarMenu {
        SidebarMenu::new().children(Screen::ALL.map(|screen| {
            SidebarMenuItem::new(screen.title())
                .id(screen.id())
                .icon(screen.icon())
                .active(self.screen == screen)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.screen = screen;
                    cx.notify();
                }))
        }))
    }

    fn content(&self) -> AnyElement {
        match self.screen {
            Screen::Browse => self.browser.clone().into_any_element(),
            Screen::Editor => self.editor.clone().into_any_element(),
            Screen::Settings => Settings.into_any_element(),
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.screen.title();

        h_flex()
            .size_full()
            .items_start()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                Sidebar::new("sidebar")
                    .collapsible(SidebarCollapsible::Icon)
                    .collapsed(self.sidebar_collapsed)
                    .w(px(SIDEBAR_WIDTH * zoom::factor(cx)))
                    .child(SidebarGroup::new("FastRaw").child(self.menu(cx))),
            )
            .child(
                v_flex()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .p_4()
                    .gap_4()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                SidebarToggleButton::new()
                                    .accessibility_label("Toggle sidebar")
                                    .collapsed(self.sidebar_collapsed)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_collapsed = !this.sidebar_collapsed;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("screen-title")
                                    .test_support()
                                    .role(Role::Heading)
                                    .aria_label(title)
                                    .font_semibold()
                                    .child(title),
                            ),
                    )
                    .child(div().flex_1().min_h_0().w_full().child(self.content())),
            )
    }
}

#[cfg(test)]
mod tests {
    #[cfg(debug_assertions)]
    use super::OpenDemo;
    use super::{OpenPhoto, SIDEBAR_WIDTH, Shell, zoom};
    use gpui_kit::component::{ActiveTheme as _, Root, Theme, ThemeMode};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{App, AppContext as _, Role, TestAppContext, VisualTestContext, Window, px};
    use std::time::Duration;

    fn open_shell(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let shell = cx.new(Shell::new);
            Root::new(shell, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx
    }

    /// The sidebar wraps each item's id in its own, so its rows are found by role and label.
    fn click_sidebar_item(label: &str, window: &mut Window, cx: &mut App) {
        let item = window
            .find_all_by_role(Role::TreeItem)
            .into_iter()
            .find(|item| item.label() == Some(label))
            .expect("the sidebar has this item");
        let [.., row_id, _] = item.path() else {
            panic!("a sidebar item sits inside its row");
        };
        window.click(row_id.clone(), cx);
    }

    #[gpui_kit::test]
    fn the_sidebar_opens_the_chosen_screen(cx: &mut TestAppContext) {
        let cx = open_shell(cx);

        cx.update(|window, cx| {
            assert_eq!(window.find("screen-title").label(), Some("Editor"));
            click_sidebar_item("Settings", window, cx);
            assert_eq!(window.find("screen-title").label(), Some("Settings"));
        });
    }

    #[cfg(debug_assertions)]
    #[gpui_kit::test]
    fn opening_a_demo_shows_it_in_the_editor(cx: &mut TestAppContext) {
        let cx = open_shell(cx);

        cx.update(|window, cx| {
            click_sidebar_item("Settings", window, cx);
            cx.dispatch_action(&OpenDemo {
                path: "missing.cr3".into(),
            });
        });
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("screen-title").label(), Some("Editor"));
            window.find("load-error");
        });
    }

    #[gpui_kit::test]
    fn a_photo_from_the_browser_opens_in_the_editor(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let shell = cx.new(Shell::new);
        let shown = shell.clone();
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(shown, window, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            click_sidebar_item("Browse", window, cx);
            assert_eq!(window.find("screen-title").label(), Some("Browse"));
            let browser = shell.read(cx).browser.clone();
            browser.update(cx, |_, cx| cx.emit(OpenPhoto("missing.cr3".into())));
        });
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("screen-title").label(), Some("Editor"));
            window.find("load-error");
        });
    }

    #[gpui_kit::test]
    fn the_sidebar_collapses_and_expands(cx: &mut TestAppContext) {
        let cx = open_shell(cx);

        cx.update(|window, cx| {
            assert_eq!(window.find("collapse").expanded(), Some(true));
            window.click("collapse", cx);
            assert_eq!(window.find("collapse").expanded(), Some(false));
            window.click("collapse", cx);
            assert_eq!(window.find("collapse").expanded(), Some(true));
        });
    }

    #[gpui_kit::test]
    fn zooming_scales_the_sidebar_and_the_text(cx: &mut TestAppContext) {
        let cx = open_shell(cx);
        cx.update(|_, cx| zoom::init(cx));
        let mut title_after = |key: &str| {
            cx.update(|window, cx| window.press(key, cx));
            // The sidebar's width is animated.
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find("screen-title").bounds()
            })
        };

        let before = title_after("secondary-0");
        let larger = title_after("secondary-+");
        assert!(larger.left() > before.left() + px(SIDEBAR_WIDTH * 0.09));
        assert!(larger.size.height > before.size.height);
        assert_eq!(title_after("secondary-0"), before);
    }

    #[gpui_kit::test]
    fn choosing_a_theme_applies_it(cx: &mut TestAppContext) {
        let cx = open_shell(cx);

        cx.update(|window, cx| {
            Theme::change(ThemeMode::Light, None, cx);
            click_sidebar_item("Settings", window, cx);
            window.click("theme-dark", cx);
            assert!(cx.theme().is_dark());
            assert_eq!(window.find("theme-dark").checked(), Some(true));
            window.click("theme-light", cx);
            assert!(!cx.theme().is_dark());
        });
    }

    #[gpui_kit::test]
    fn the_ui_scale_buttons_step_through_the_levels(cx: &mut TestAppContext) {
        let cx = open_shell(cx);
        cx.update(|window, cx| {
            zoom::init(cx);
            click_sidebar_item("Settings", window, cx);
        });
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
