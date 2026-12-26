use std::path::Path;
use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ObjectFit, ParentElement as _,
    Role, StatefulInteractiveElement as _, Styled as _, StyledImage as _, TestSupportExt as _, div,
    img, prelude::FluentBuilder as _, relative, transparent_black,
};

use super::Browser;
use super::grid::Grid;
use super::thumbnail::Thumbnail;
use crate::ui::path_prompt::display_name;

pub(super) fn photo_tile(grid: &Grid, index: usize, cx: &mut Context<Browser>) -> AnyElement {
    let path = &grid.photos[index];
    let name = display_name(path);
    let is_selected = grid.selection.contains(index);
    let thumbnail = grid.thumbnails.get(&index);
    let tile = v_flex()
        .id(Arc::<Path>::from(path.as_path()))
        .test_support()
        .role(Role::ListBoxOption)
        .aria_label(name.clone())
        .aria_selected(is_selected)
        .aria_position_in_set(index + 1)
        .aria_size_of_set(grid.photos.len());
    let tile = match thumbnail {
        Some(Thumbnail::Failed(reason)) => tile.aria_description(reason.clone()),
        _ => tile,
    };
    let image = h_flex()
        .w_full()
        .flex_1()
        .min_h_0()
        .justify_center()
        .overflow_hidden()
        .rounded(cx.theme().radius)
        .bg(cx.theme().muted);
    let image = match thumbnail {
        Some(Thumbnail::Failed(reason)) => image
            .p_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(reason.clone()),
        _ => image.children(thumbnail.and_then(Thumbnail::image).map(|thumbnail| {
            img(thumbnail.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
        })),
    };
    tile.w(relative(1. / grid.columns as f32))
        .h(grid.row_height)
        .flex_none()
        .p_2()
        .gap_1()
        .rounded(cx.theme().radius)
        .border_2()
        .border_color(transparent_black())
        .when(is_selected, |tile| {
            tile.bg(cx.theme().list_active)
                .border_color(cx.theme().list_active_border)
        })
        .child(image)
        .child(
            div()
                .w_full()
                .text_xs()
                .text_center()
                .truncate()
                .child(name),
        )
        .on_click(cx.listener(move |this, event, _, cx| this.click_photo(index, event, cx)))
        .into_any_element()
}
