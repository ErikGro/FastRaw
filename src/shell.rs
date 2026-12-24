use gpui_kit::assets::IconName;
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenu, SidebarMenuItem, SidebarToggleButton,
};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
};

use crate::settings::Settings;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Settings,
}

impl Screen {
    const ALL: [Self; 2] = [Self::Home, Self::Settings];

    fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Settings => "settings",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Home => IconName::House,
            Self::Settings => IconName::Settings,
        }
    }

    fn content(self) -> AnyElement {
        match self {
            Self::Home => Empty::new()
                .header(
                    EmptyHeader::new()
                        .title(EmptyTitle::new().child("Nothing here yet"))
                        .description(
                            EmptyDescription::new().child("This is where your app's content goes."),
                        ),
                )
                .into_any_element(),
            Self::Settings => Settings.into_any_element(),
        }
    }
}

/// The window's content: navigation on the left, the chosen screen on the right.
pub struct Shell {
    screen: Screen,
    sidebar_collapsed: bool,
}

impl Shell {
    pub fn new() -> Self {
        Self {
            screen: Screen::Home,
            sidebar_collapsed: false,
        }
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
                    .child(self.screen.content()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::Shell;
    use gpui_kit::component::{ActiveTheme as _, Root, Theme, ThemeMode};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{App, AppContext as _, Role, TestAppContext, VisualTestContext, Window};

    fn open_shell(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let shell = cx.new(|_| Shell::new());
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
            assert_eq!(window.find("screen-title").label(), Some("Home"));
            click_sidebar_item("Settings", window, cx);
            assert_eq!(window.find("screen-title").label(), Some("Settings"));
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
