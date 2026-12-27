use gpui_kit::{App, KeyBinding, Menu, MenuItem, actions};

use crate::ui::zoom::{ActualSize, ZoomIn, ZoomOut};

actions!(fastraw, [Quit]);

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    // The menu shows the shortcuts that are bound when it is set.
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    #[cfg(feature = "performance")]
    crate::features::performance::bind_keys(cx);
    cx.set_menus([
        Menu::new("FastRaw").items([MenuItem::action("Quit FastRaw", Quit)]),
        Menu::new("View").items([
            MenuItem::action("Actual Size", ActualSize),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
        ]),
        #[cfg(any(debug_assertions, feature = "performance"))]
        super::debug_menu::debug_menu(super::debug_menu::sample_files()),
    ]);
}

#[cfg(test)]
mod tests {
    use super::Quit;
    use gpui_kit::{Keystroke, OwnedMenuItem, TestAppContext};

    #[gpui_kit::test]
    fn the_shortcut_and_the_menu_quit_the_app(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::init(cx);

            let shortcut = Keystroke::parse("cmd-q").expect("the shortcut is valid");
            let bindings = cx.all_bindings_for_input(&[shortcut]);
            assert_eq!(bindings.len(), 1);
            assert!(bindings[0].action().partial_eq(&Quit));
            assert!(cx.is_action_available(&Quit));

            let menus = cx.get_menus().expect("the app has a menu");
            assert!(menus[0].items.iter().any(|item| matches!(
                item,
                OwnedMenuItem::Action { action, .. } if action.partial_eq(&Quit)
            )));
        });
    }

    #[gpui_kit::test]
    fn the_view_menu_zooms(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::init(cx);
            let menus = cx.get_menus().expect("the app has a menu");
            let view = menus
                .iter()
                .find(|menu| menu.name == "View")
                .expect("there is a View menu");
            let names: Vec<&str> = view
                .items
                .iter()
                .map(|item| match item {
                    OwnedMenuItem::Action { name, .. } => name.as_str(),
                    _ => panic!("the View menu has only actions"),
                })
                .collect();
            assert_eq!(names, ["Actual Size", "Zoom In", "Zoom Out"]);
        });
    }
}
