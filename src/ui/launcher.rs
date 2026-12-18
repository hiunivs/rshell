// SPDX-FileCopyrightText: 2026 hiunivs
// SPDX-License-Identifier: AGPL-3.0-only
// Alternative commercial licensing and AGPL section 7 terms: see NOTICE.

use super::{
    conn_library::connection_row,
    icons::{Icon, icon_button},
    theme,
};
use crate::app::{LauncherFilter, RShellApp};
use crate::config::SavedConnection;
use egui::{RichText, Ui, vec2};

impl RShellApp {
    pub(super) fn launcher_sidebar(&mut self, ui: &mut Ui) {
        let groups = group_launcher_connections(&self.config.connections);
        let frequent = self.config.frequent_connections(3);
        let filter = &mut self.launcher_filter;
        let valid = match filter {
            LauncherFilter::All => true,
            LauncherFilter::Frequent => !frequent.is_empty(),
            LauncherFilter::Folder(folder) => groups.iter().any(|(g, _)| *g == folder),
        };
        if !valid {
            *filter = LauncherFilter::All;
        }
        // Keep actions in reach when a large folder list scrolls.
        let nav_height = (ui.available_height() - 130.0).max(100.0);
        egui::ScrollArea::vertical()
            .id_salt("launcher_nav")
            .max_height(nav_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(10.0);
                let mut choose = |ui: &mut Ui, icon, label: &str, count, value| {
                    if theme::nav_row(ui, icon, label, Some(count), *filter == value).clicked() {
                        *filter = value;
                        self.launcher_search.clear();
                    }
                };
                choose(
                    ui,
                    Icon::Link,
                    "全部连接",
                    self.config.connections.len(),
                    LauncherFilter::All,
                );
                if !frequent.is_empty() {
                    choose(
                        ui,
                        Icon::Play,
                        "常用连接",
                        frequent.len(),
                        LauncherFilter::Frequent,
                    );
                }
                if groups.len() > 1 || groups.first().is_some_and(|(name, _)| !name.is_empty()) {
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new("文件夹").weak().size(12.0));
                    });
                    ui.add_space(3.0);
                    for (group, members) in groups {
                        choose(
                            ui,
                            Icon::Folder,
                            launcher_group_label(group),
                            members.len(),
                            LauncherFilter::Folder(group.to_owned()),
                        );
                    }
                }
            });
        ui.separator();
        ui.add_space(5.0);
        if theme::nav_row(ui, Icon::SquareTerminal, "本机终端", None, false).clicked() {
            self.open_local(ui.ctx());
        }
        if theme::nav_row(ui, Icon::Download, "导入连接", None, false).clicked() {
            self.open_connection_library_viewport();
            self.open_connection_import();
        }
        if theme::nav_row(ui, Icon::KeyRound, "密钥管理", None, false).clicked() {
            self.open_connection_library_viewport();
            self.show_keys = true;
        }
    }

    pub(crate) fn show_ssh_launcher(&mut self, ui: &mut Ui) {
        if self.config.connections.is_empty() {
            self.show_welcome(ui);
            return;
        }
        let mut action = None;
        let mut create = false;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(32, 26))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    let heading = match &self.launcher_filter {
                        LauncherFilter::All => "全部连接",
                        LauncherFilter::Frequent => "常用连接",
                        LauncherFilter::Folder(group) => launcher_group_label(group),
                    };
                    let search_width = (ui.available_width() * 0.34).clamp(212.0, 320.0);
                    let title_width = (ui.available_width() - search_width - 175.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        vec2(title_width, 34.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(heading).strong().size(21.0))
                                    .truncate(),
                            )
                            .on_hover_text(heading);
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        create = theme::primary_action(ui, Icon::Plus, "新建连接").clicked();
                        ui.add_space(4.0);
                        search_box(ui, &mut self.launcher_search, search_width);
                    });
                });
                if let Some(error) = self
                    .sessions
                    .get(self.active)
                    .and_then(|s| s.error.as_deref())
                {
                    ui.add_space(8.0);
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                ui.add_space(22.0);
                let query = self.launcher_search.trim().to_lowercase();
                let filter = &self.launcher_filter;
                let config = &self.config;
                let reset = egui::ScrollArea::vertical()
                    .id_salt(("ssh_launcher_connections", filter, &query))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let groups = match filter {
                            LauncherFilter::All => group_launcher_connections(&config.connections),
                            LauncherFilter::Frequent => vec![("", config.frequent_connections(3))],
                            LauncherFilter::Folder(folder) => vec![(
                                "",
                                config
                                    .connections
                                    .iter()
                                    .filter(|c| c.group == *folder)
                                    .collect(),
                            )],
                        };
                        let show_headers = matches!(filter, LauncherFilter::All)
                            && (groups.len() > 1
                                || groups.first().is_some_and(|(g, _)| !g.is_empty()));
                        let mut matched = false;
                        for (group, members) in groups {
                            let mut first = true;
                            for c in members.into_iter().filter(|c| matches_query(c, &query)) {
                                if first && show_headers {
                                    if matched {
                                        ui.add_space(20.0);
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(launcher_group_label(group))
                                                .size(13.0)
                                                .weak(),
                                        )
                                        .truncate(),
                                    );
                                    ui.add_space(4.0);
                                }
                                first = false;
                                matched = true;
                                let row = connection_row(ui, c, config, false);
                                if row.double_clicked() {
                                    action = Some(LauncherAction::Connect(c.name.clone()));
                                }
                                row.context_menu(|ui| {
                                    super::dialog::mark_modal(ui.ctx());
                                    if ui.button("连接").clicked() {
                                        action = Some(LauncherAction::Connect(c.name.clone()));
                                        ui.close();
                                    }
                                    if ui.button("编辑连接…").clicked() {
                                        action = Some(LauncherAction::Edit(c.name.clone()));
                                        ui.close();
                                    }
                                });
                            }
                        }
                        if matched {
                            return false;
                        }
                        ui.add_space(56.0);
                        ui.vertical_centered(|ui| {
                            ui.weak("没有匹配的连接");
                            ui.link("清除筛选").clicked()
                        })
                        .inner
                    })
                    .inner;
                if reset {
                    self.launcher_search.clear();
                    self.launcher_filter = LauncherFilter::All;
                }
            });
        if create {
            self.open_lib_new();
            self.lc_group = match &self.launcher_filter {
                LauncherFilter::Folder(group) => group.clone(),
                _ => String::new(),
            };
        }
        match action {
            Some(LauncherAction::Connect(name)) => {
                self.connect_saved_from_launcher(ui.ctx(), &name)
            }
            Some(LauncherAction::Edit(name)) => self.open_lib_edit(&name),
            None => {}
        }
    }

    fn show_welcome(&mut self, ui: &mut Ui) {
        ui.add_space(((ui.available_height() - 208.0) * 0.42).max(0.0));
        ui.vertical_centered(|ui| {
            let (logo, _) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
            super::settings::paint_rshell_logo(ui.painter(), logo);
            ui.add_space(8.0);
            ui.label(RichText::new("开始新会话").strong().size(23.0));
            ui.add_space(19.0);
            ui.allocate_ui_with_layout(
                vec2(232.0, 34.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if theme::primary_action(ui, Icon::Plus, "新建连接").clicked() {
                        self.open_lib_new();
                        self.lc_group.clear();
                    }
                    if ui
                        .add(
                            egui::Button::image_and_text(
                                Icon::SquareTerminal.image(16.0, ui.visuals().text_color()),
                                "本机终端",
                            )
                            .min_size(vec2(116.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.open_local(ui.ctx());
                    }
                },
            );
            ui.add_space(12.0);
            if ui.link("导入连接").clicked() {
                self.open_connection_library_viewport();
                self.open_connection_import();
            }
        });
    }
}

enum LauncherAction {
    Connect(String),
    Edit(String),
}

fn search_box(ui: &mut Ui, query: &mut String, width: f32) {
    let (rect, area) = ui.allocate_exact_size(vec2(width, 34.0), egui::Sense::click());
    let id = ui.make_persistent_id("launcher_search");
    let focused = ui.memory(|m| m.has_focus(id));
    let v = ui.visuals();
    let muted = v.weak_text_color();
    ui.painter().rect(
        rect,
        8.0,
        v.faint_bg_color,
        if focused {
            v.selection.stroke
        } else {
            egui::Stroke::NONE
        },
        egui::StrokeKind::Inside,
    );
    let lens = rect.left_center() + vec2(17.0, -1.0);
    let pen = egui::Stroke::new(1.5, muted);
    ui.painter().circle_stroke(lens, 5.0, pen);
    ui.painter()
        .line_segment([lens + vec2(3.5, 3.5), lens + vec2(7.0, 7.0)], pen);
    let mut input = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                rect.min + vec2(31.0, 0.0),
                rect.max - vec2(5.0, 0.0),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let field = input.add(
        egui::TextEdit::singleline(query)
            .id(id)
            .frame(egui::Frame::NONE)
            .desired_width(width - 68.0)
            .hint_text("搜索连接"),
    );
    if area.clicked() {
        field.request_focus();
    }
    if !query.is_empty()
        && icon_button(
            &mut input,
            Icon::X,
            "清空搜索",
            vec2(23.0, 23.0),
            14.0,
            muted,
        )
        .clicked()
    {
        query.clear();
        field.request_focus();
    }
}

fn matches_query(c: &SavedConnection, query: &str) -> bool {
    query.is_empty()
        || [&c.name, &c.alias, &c.user, &c.host, &c.group]
            .into_iter()
            .chain(c.tags.iter())
            .any(|s| s.to_lowercase().contains(query))
}

fn launcher_group_label(group: &str) -> &str {
    if group.is_empty() { "根目录" } else { group }
}

fn group_launcher_connections(
    connections: &[SavedConnection],
) -> Vec<(&str, Vec<&SavedConnection>)> {
    let mut groups: Vec<(&str, Vec<&SavedConnection>)> = Vec::new();
    let mut indices = std::collections::HashMap::new();
    for connection in connections {
        let group = connection.group.as_str();
        let index = *indices.entry(group).or_insert_with(|| {
            groups.push((group, Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push(connection);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::{group_launcher_connections, launcher_group_label, matches_query};
    use crate::config::SavedConnection;

    #[test]
    fn launcher_groups_connections_by_directory_preserving_first_seen_order() {
        let connections = vec![
            SavedConnection {
                name: "prod-a".into(),
                group: "生产".into(),
                ..Default::default()
            },
            SavedConnection {
                name: "test".into(),
                group: "测试".into(),
                ..Default::default()
            },
            SavedConnection {
                name: "prod-b".into(),
                group: "生产".into(),
                ..Default::default()
            },
            SavedConnection {
                name: "root".into(),
                group: String::new(),
                ..Default::default()
            },
        ];

        let groups = group_launcher_connections(&connections);
        assert_eq!(
            groups.iter().map(|(group, _)| *group).collect::<Vec<_>>(),
            vec!["生产", "测试", ""]
        );
        assert_eq!(
            groups[0]
                .1
                .iter()
                .map(|connection| connection.name.as_str())
                .collect::<Vec<_>>(),
            vec!["prod-a", "prod-b"]
        );
    }

    #[test]
    fn search_matches_host_user_alias_group_and_tags() {
        let connection = SavedConnection {
            host: "Db.example.com".into(),
            alias: "数据仓库".into(),
            user: "DevOps".into(),
            group: "生产/华北".into(),
            tags: vec!["Postgres".into()],
            ..Default::default()
        };
        for query in ["db.example", "数据", "ops", "华北", "postgres"] {
            assert!(matches_query(&connection, query));
        }
        assert!(!matches_query(&connection, "missing"));
    }

    #[test]
    fn launcher_group_label_names_the_root_directory() {
        assert_eq!(launcher_group_label(""), "根目录");
        assert_eq!(launcher_group_label("生产"), "生产");
    }
}
