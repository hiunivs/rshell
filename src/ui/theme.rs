// SPDX-FileCopyrightText: 2026 hiunivs
// SPDX-License-Identifier: AGPL-3.0-only
// Alternative commercial licensing and AGPL section 7 terms: see NOTICE.

//! Shared colors and controls for the main window and native tool windows.
use crate::config::ColorScheme;
use crate::ui::icons::Icon;
use egui::{Color32, CornerRadius, Frame, Margin, Rect, Response, RichText, Stroke, Ui, vec2};

pub fn accent(scheme: ColorScheme, dark: bool) -> Color32 {
    use Color32 as C;
    match (scheme, dark) {
        (ColorScheme::Blue, false) => C::from_rgb(37, 87, 206),
        (ColorScheme::Green, false) => C::from_rgb(0, 117, 86),
        (ColorScheme::Purple, false) => C::from_rgb(112, 65, 197),
        (ColorScheme::Orange, false) => C::from_rgb(173, 71, 12),
        (ColorScheme::Blue, true) => C::from_rgb(134, 181, 255),
        (ColorScheme::Green, true) => C::from_rgb(89, 218, 170),
        (ColorScheme::Purple, true) => C::from_rgb(192, 160, 255),
        (ColorScheme::Orange, true) => C::from_rgb(255, 171, 104),
    }
}

pub fn apply(ctx: &egui::Context, scheme: ColorScheme) {
    ctx.all_styles_mut(|style| {
        style.animation_time = 0.14;
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
        let v = &mut style.visuals;
        let dark = v.dark_mode;
        let rgb = |light: [u8; 3], night: [u8; 3]| {
            let [r, g, b] = if dark { night } else { light };
            Color32::from_rgb(r, g, b)
        };
        let ink = rgb([49, 53, 62], [220, 222, 228]);
        let strong = rgb([23, 25, 31], [248, 249, 251]);
        let border = rgb([228, 230, 235], [54, 57, 65]);
        let surface = rgb([255, 255, 255], [29, 31, 36]);
        let hover = rgb([232, 235, 240], [48, 51, 59]);
        let accent = accent(scheme, dark);
        v.panel_fill = rgb([248, 249, 251], [24, 26, 30]);
        v.window_fill = surface;
        v.window_stroke = Stroke::new(1.0, border);
        v.window_corner_radius = CornerRadius::same(12);
        v.faint_bg_color = rgb([244, 245, 248], [39, 42, 49]);
        v.extreme_bg_color = rgb([251, 251, 252], [20, 22, 26]);
        v.text_edit_bg_color = Some(rgb([249, 250, 252], [24, 26, 30]));
        v.weak_text_color = Some(rgb([101, 108, 122], [158, 164, 176]));
        v.hyperlink_color = accent;
        v.error_fg_color = rgb([184, 43, 60], [255, 131, 140]);
        v.warn_fg_color = rgb([160, 88, 9], [248, 186, 94]);
        v.selection.bg_fill = surface.lerp_to_gamma(accent, if dark { 0.15 } else { 0.09 });
        v.selection.stroke = Stroke::new(1.0, accent);
        v.text_cursor.stroke.color = accent;
        let w = &mut v.widgets;
        for state in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            state.corner_radius = CornerRadius::same(7);
            state.expansion = 0.0;
            state.bg_stroke = v.window_stroke;
            state.fg_stroke.color = ink;
            state.bg_fill = hover;
            state.weak_bg_fill = surface;
        }
        w.noninteractive.bg_fill = v.panel_fill;
        w.hovered.weak_bg_fill = hover;
        w.hovered.bg_stroke.color = border.lerp_to_gamma(accent, 0.6);
        w.hovered.fg_stroke.color = strong;
        w.active.fg_stroke.color = strong;
        w.active.bg_stroke.color = accent;
        w.active.bg_fill = v.selection.bg_fill;
        w.active.weak_bg_fill = v.selection.bg_fill;
        w.open.fg_stroke.color = strong;
        w.open.weak_bg_fill = v.faint_bg_color;
    });
}

pub fn surface(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().window_fill)
        .corner_radius(9)
        .inner_margin(Margin::symmetric(16, 14))
}

pub fn on_accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(14, 22, 36)
    } else {
        Color32::WHITE
    }
}

pub fn primary_action(ui: &mut Ui, icon: Icon, title: &str) -> Response {
    let fg = on_accent(ui);
    ui.add(
        egui::Button::image_and_text(icon.image(16.0, fg), RichText::new(title).color(fg))
            .min_size(vec2(106.0, 34.0))
            .stroke(Stroke::NONE)
            .fill(ui.visuals().hyperlink_color),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Left-aligned navigation with an optional count kept clear of long labels.
pub fn nav_row(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    count: Option<usize>,
    selected: bool,
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 34.0), egui::Sense::click());
    let v = ui.visuals();
    let color = if selected {
        v.hyperlink_color
    } else {
        v.text_color()
    };
    if selected || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(
            rect,
            7.0,
            if selected {
                v.selection.bg_fill
            } else {
                v.widgets.hovered.bg_fill
            },
        );
    }
    icon.paint_at(
        ui,
        Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(16.0, 16.0)),
        color,
    );
    let mut text_rect = rect.shrink2(vec2(10.0, 0.0));
    text_rect.min.x += 24.0;
    if let Some(n) = count {
        let bounds = ui.painter().text(
            text_rect.right_center(),
            egui::Align2::RIGHT_CENTER,
            n.to_string(),
            egui::FontId::proportional(12.0),
            v.weak_text_color(),
        );
        text_rect.max.x = bounds.left() - 6.0;
    }
    ui.painter().with_clip_rect(text_rect).text(
        text_rect.left_center(),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.5),
        color,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            count.map_or_else(|| title.to_owned(), |n| format!("{title} ({n})")),
        )
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(title)
}

/// Toolbar menus use the same hover treatment as the adjacent icon actions.
pub fn toolbar_menu(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) -> Response {
    egui::containers::menu::MenuButton::from_button(
        egui::Button::new(title).frame_when_inactive(false),
    )
    .ui(ui, contents)
    .0
}
