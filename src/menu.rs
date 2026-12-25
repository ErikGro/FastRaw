use gpui_kit::{App, KeyBinding, Menu, MenuItem, actions};

actions!(fastraw, [Quit]);

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    // The menu shows the shortcuts that are bound when it is set.
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([
        Menu::new("FastRaw").items([MenuItem::action("Quit FastRaw", Quit)]),
        #[cfg(debug_assertions)]
        crate::debug_menu::debug_menu(crate::debug_menu::sample_files()),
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
}
