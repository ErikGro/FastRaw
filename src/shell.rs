#[cfg(debug_assertions)]
use gpui_kit::App;
use gpui_kit::assets::IconName;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem, SidebarToggleButton,
};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div,
};

#[cfg(debug_assertions)]
use crate::debug_menu::OpenDemo;
use crate::editor::Editor;
use crate::settings::Settings;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Editor,
    Settings,
}

impl Screen {
    const ALL: [Self; 2] = [Self::Editor, Self::Settings];

    fn id(self) -> &'static str {
        match self {
            Self::Editor => "editor",
            Self::Settings => "settings",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Editor => "Editor",
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Editor => IconName::Image,
            Self::Settings => IconName::Settings,
        }
    }
}

/// The window's content: navigation on the left, the chosen screen on the right.
pub struct Shell {
    screen: Screen,
    sidebar_collapsed: bool,
    editor: Entity<Editor>,
}

impl Shell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        #[cfg(debug_assertions)]
        Self::handle_open_demo(cx);
        Self {
            screen: Screen::Editor,
            sidebar_collapsed: false,
            editor: cx.new(|_| Editor::new()),
        }
    }

    #[cfg(debug_assertions)]
    fn handle_open_demo(cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        App::on_action(cx, move |action: &OpenDemo, cx| {
            // It fails only when the window is closed, and then there is nowhere to show the photo.
            let _ = shell.update(cx, |this, cx| {
                this.screen = Screen::Editor;
                this.editor
                    .update(cx, |editor, cx| editor.open(action.path.clone(), cx));
                cx.notify();
            });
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
    use super::Shell;
    use gpui_kit::component::{ActiveTheme as _, Root, Theme, ThemeMode};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{App, AppContext as _, Role, TestAppContext, VisualTestContext, Window};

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
}
