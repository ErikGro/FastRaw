use gpui_kit::component::alert::Alert;
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::h_flex;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyElement, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div,
};

/// Fills a screen that has nothing to show yet.
pub fn empty(title: &'static str, description: impl Into<SharedString>) -> AnyElement {
    Empty::new()
        .header(
            EmptyHeader::new()
                .title(EmptyTitle::new().child(title))
                .description(EmptyDescription::new().child(description.into())),
        )
        .into_any_element()
}

pub fn loading(id: &'static str, label: impl Into<SharedString>) -> AnyElement {
    let label = label.into();
    h_flex()
        .id(id)
        .test_support()
        .role(Role::Status)
        .aria_label(label.clone())
        .size_full()
        .justify_center()
        .gap_2()
        .child(Spinner::new())
        .child(label)
        .into_any_element()
}

pub fn error(id: &'static str, message: SharedString) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .child(Alert::error(format!("{id}-alert"), message))
        .into_any_element()
}
