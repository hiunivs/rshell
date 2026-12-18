// SPDX-FileCopyrightText: 2026 hiunivs
// SPDX-License-Identifier: AGPL-3.0-only
// Alternative commercial licensing and AGPL section 7 terms: see NOTICE.

use crate::app::{RShellApp, SessionKind};
use crate::ui::icons::{Icon, icon_button};
use egui::{Align2, CursorIcon, FontId, Rect, Sense, vec2};

const SESSION_TAB_HEIGHT: f32 = 24.0;
const TOOL_BUTTON_SIZE: f32 = 26.0;

pub(super) enum TabAction {
    None,
    Activate,
    Close,
}

pub(super) struct Tab<'a> {
    pub title: &'a str,
    pub tooltip: &'a str,
    pub icon: Icon,
    pub selected: bool,
    pub dirty: bool,
    pub middle_close: bool,
}

impl Tab<'_> {
    pub fn show(self, ui: &mut egui::Ui, height: f32) -> TabAction {
        let v = ui.visuals();
        let text = if self.selected {
            v.strong_text_color()
        } else {
            v.text_color()
        };
        let font = FontId::proportional(13.0);
        let width = ui
            .painter()
            .layout_no_wrap(self.title.to_owned(), font.clone(), text)
            .size()
            .x;
        let extra = if self.dirty { 13.0 } else { 0.0 };
        let size = vec2((width + 61.0 + extra).clamp(105.0, 246.0), height);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let close_rect =
            Rect::from_center_size(rect.right_center() - vec2(15.0, 0.0), vec2(20.0, 20.0));
        let close = ui
            .interact(close_rect, resp.id.with("close"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("关闭标签");
        let v = ui.visuals();
        if self.selected || resp.hovered() || close.hovered() || resp.has_focus() {
            ui.painter().rect_filled(
                rect,
                7.0,
                if self.selected {
                    v.widgets.inactive.bg_fill
                } else {
                    v.widgets.hovered.bg_fill
                },
            );
        }
        self.icon.paint_at(
            ui,
            Rect::from_center_size(rect.left_center() + vec2(16.0, 0.0), vec2(15.0, 15.0)),
            if self.selected {
                v.hyperlink_color
            } else {
                v.weak_text_color()
            },
        );
        let label = Rect::from_min_max(
            rect.min + vec2(30.0, 0.0),
            rect.max - vec2(29.0 + extra, 0.0),
        );
        ui.painter().with_clip_rect(label).text(
            label.left_center(),
            Align2::LEFT_CENTER,
            self.title,
            font,
            text,
        );
        if self.dirty {
            ui.painter()
                .circle_filled(label.right_center() + vec2(6.0, 0.0), 3.2, v.warn_fg_color);
        }
        if self.selected
            || resp.hovered()
            || close.hovered()
            || resp.has_focus()
            || close.has_focus()
        {
            Icon::X.paint_at(
                ui,
                close_rect.shrink(4.0),
                if close.hovered() {
                    v.error_fg_color
                } else {
                    v.weak_text_color()
                },
            );
        }
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                self.selected,
                self.title,
            )
        });
        let resp = resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(self.tooltip);
        if close.clicked()
            || (self.middle_close && (resp.middle_clicked() || close.middle_clicked()))
        {
            TabAction::Close
        } else if resp.clicked() {
            TabAction::Activate
        } else {
            TabAction::None
        }
    }
}

impl RShellApp {
    pub(crate) fn show_tab_bar(&mut self, ui: &mut egui::Ui, show_sidebar: bool) {
        let mut margin = egui::Margin::symmetric(8, 3);
        // 无侧栏的欢迎页也要给左上角的 macOS 窗口按钮留出位置。
        if cfg!(target_os = "macos") && !show_sidebar {
            margin.left = 82;
        }
        egui::Panel::top("tab_bar")
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().window_fill)
                    .inner_margin(margin),
            )
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = TOOL_BUTTON_SIZE;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    self.session_tabs(ui);
                    let color = ui.visuals().text_color();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            Icon::Settings,
                            "设置",
                            egui::Vec2::splat(TOOL_BUTTON_SIZE),
                            16.0,
                            color,
                        )
                        .clicked()
                        {
                            self.open_settings_viewport();
                        }
                        if ui
                            .add(
                                egui::Button::image_and_text(
                                    Icon::Database.image(16.0, color),
                                    "连接库",
                                )
                                .min_size(vec2(72.0, TOOL_BUTTON_SIZE))
                                .frame_when_inactive(false),
                            )
                            .clicked()
                        {
                            self.open_connection_library_viewport();
                        }
                    });
                });
            });
    }

    fn session_tabs(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        let mut activate = None;
        let width = (ui.available_width() - 166.0).max(80.0);
        let active_id = self.sessions.get(self.active).map(|s| (s.id, self.active));
        let key = ui.id().with("last_active_tab");
        let changed = ui.data_mut(|data| {
            let previous = data.get_temp::<(usize, usize)>(key);
            if let Some(current) = active_id {
                data.insert_temp(key, current);
            }
            previous != active_id
        });
        let tabs = egui::ScrollArea::horizontal()
            .id_salt("session_tabs")
            .max_width(width)
            .max_height(TOOL_BUTTON_SIZE)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (i, session) in self.sessions.iter().enumerate() {
                        let tab = Tab {
                            title: if session.kind == SessionKind::Launcher {
                                "工作区"
                            } else {
                                &session.title
                            },
                            tooltip: &session.title,
                            icon: match session.kind {
                                SessionKind::Launcher => Icon::BookOpen,
                                SessionKind::Local => Icon::SquareTerminal,
                                SessionKind::Ssh => Icon::Link,
                                SessionKind::SysInfo(_) => Icon::File,
                            },
                            selected: self.active == i,
                            dirty: false,
                            middle_close: matches!(
                                session.kind,
                                SessionKind::Ssh | SessionKind::Launcher
                            ),
                        };
                        let out = ui.push_id(session.id, |ui| tab.show(ui, SESSION_TAB_HEIGHT));
                        if changed && i == self.active {
                            out.response.scroll_to_me(None);
                        }
                        match out.inner {
                            TabAction::Activate => activate = Some(i),
                            TabAction::Close => close = Some(i),
                            TabAction::None => {}
                        }
                    }
                });
            });
        // 仅在标签后的空白处拖动窗口，避免与标签点击和溢出滚动冲突。
        if cfg!(target_os = "macos") {
            let mut blank = tabs.inner_rect;
            blank.min.x += tabs.content_size.x;
            if blank.is_positive()
                && ui
                    .interact(blank, ui.id().with("window_drag"), Sense::drag())
                    .drag_started_by(egui::PointerButton::Primary)
            {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
        let mut refocus_terminal = false;
        if let Some(i) = close {
            self.sessions.remove(i);
            if self.sessions.is_empty() {
                self.open_ssh_launcher();
            } else if i < self.active {
                self.active -= 1;
            } else if self.active >= self.sessions.len() {
                self.active = self.sessions.len().saturating_sub(1);
            }
            refocus_terminal = true;
        } else if let Some(i) = activate {
            self.active = i;
            refocus_terminal = true;
        }
        if refocus_terminal
            && let Some(term) = self
                .sessions
                .get_mut(self.active)
                .and_then(|session| session.term.as_mut())
        {
            term.request_focus();
        }

        let color = ui.visuals().text_color();
        if icon_button(
            ui,
            Icon::Plus,
            "新建 SSH 标签",
            egui::Vec2::splat(TOOL_BUTTON_SIZE),
            16.0,
            color,
        )
        .clicked()
        {
            self.open_ssh_launcher();
        }
    }
}
