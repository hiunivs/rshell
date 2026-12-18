// SPDX-FileCopyrightText: 2026 hiunivs
// SPDX-License-Identifier: AGPL-3.0-only
// Alternative commercial licensing and AGPL section 7 terms: see NOTICE.

use super::icons::{Icon, icon_button};
use crate::app::{MonitorView, ProcSort, RShellApp};
use crate::session::monitor::SystemMetrics;
use egui::{Color32, Pos2, RichText, Stroke, vec2};
use std::collections::VecDeque;
use std::sync::Arc;

fn debug_resize_enabled() -> bool {
    static VALUE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| std::env::var_os("RSHELL_DEBUG_RESIZE").is_some())
}

/// 侧栏宽度范围(Panel::left 的 size_range 与覆盖条 clamp 共用)。
/// 保留进程表的最小宽度，防止拖动时内容撑开面板。
pub(crate) const SIDEBAR_W_MIN: f32 = 168.0;
pub(crate) const SIDEBAR_W_MAX: f32 = 320.0;

impl RShellApp {
    pub(crate) fn show_sidebar(&mut self, ui: &mut egui::Ui) {
        // 原生可拖拽 Panel 会用 hovered/active 的前景色绘制高对比度边线；
        // 浅色主题下该颜色是黑色。外层临时关闭这条线，内容区恢复正常样式，
        // 最后由自定义拖拽条统一绘制一条低对比度分隔线。
        let hovered_fg = ui.visuals().widgets.hovered.fg_stroke;
        let active_fg = ui.visuals().widgets.active.fg_stroke;
        ui.style_mut().visuals.widgets.hovered.fg_stroke = Stroke::NONE;
        ui.style_mut().visuals.widgets.active.fg_stroke = Stroke::NONE;
        egui::Panel::left("sidebar")
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(egui::Margin::symmetric(9, 7)),
            )
            .resizable(true)
            .default_size(216.0)
            .size_range(SIDEBAR_W_MIN..=SIDEBAR_W_MAX)
            .show(ui, |ui| {
                // 仅原生 Panel 分隔线保持隐藏，侧栏内部控件恢复原样。
                ui.style_mut().visuals.widgets.hovered.fg_stroke = hovered_fg;
                ui.style_mut().visuals.widgets.active.fg_stroke = active_fg;
                #[cfg(target_os = "macos")]
                ui.add_space(super::dialog::native_title_bar_height());
                if self.active_is_launcher() {
                    self.launcher_sidebar(ui);
                    return;
                }
                ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
                // 点击"系统信息"标题后置位,绘制结束后打开详细页标签
                let mut open_sysinfo = false;
                // auto_shrink 关掉:宽度始终填满面板,
                // 否则拖宽后 PanelState 存回内容宽度,松手弹回原宽
                let out = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // 先取快照,避免边栏绘制时与 self 借用冲突。
                        // SysInfo 标签页时显示源会话的数据
                        let (host, metrics, top_mem, top_cpu) = match self.effective_session() {
                            Some(s) => (
                                s.host.clone(),
                                s.monitor.metrics.clone(),
                                Arc::clone(&s.monitor.top_mem),
                                Arc::clone(&s.monitor.top_cpu),
                            ),
                            None => (
                                "—".to_string(),
                                None,
                                Arc::new(Vec::new()),
                                Arc::new(Vec::new()),
                            ),
                        };
                        let connected = self.effective_session().is_some_and(|s| s.is_connected());

                        // 五个监控模块共用圆角外框，随侧栏宽度对齐。
                        framed_section(ui, |ui| {
                            sidebar_status(ui, &host, connected, metrics.is_some())
                        });
                        framed_section(ui, |ui| {
                            if sidebar_sysinfo(ui, metrics.as_deref()) {
                                open_sysinfo = true;
                            }
                        });
                        framed_section(ui, |ui| {
                            sidebar_processes(
                                ui,
                                metrics.as_deref(),
                                &top_mem,
                                &top_cpu,
                                &mut self.proc_sort,
                            )
                        });
                        // 网络卡片需要改选中网卡,直接操作会话的 monitor(不走快照)
                        framed_section(ui, |ui| match self.effective_session_idx() {
                            Some(idx) => sidebar_network(ui, &mut self.sessions[idx].monitor),
                            None => sidebar_network(ui, &mut MonitorView::default()),
                        });
                        framed_section(ui, |ui| sidebar_disks(ui, metrics.as_deref()));
                    });
                if debug_resize_enabled() {
                    eprintln!(
                        "scrollarea: id={} inner_rect={:?} content_size={:?}",
                        out.id.short_debug_format(),
                        out.inner_rect,
                        out.content_size
                    );
                }
                if open_sysinfo {
                    self.open_sysinfo_tab();
                }
            });
        ui.style_mut().visuals.widgets.hovered.fg_stroke = hovered_fg;
        ui.style_mut().visuals.widgets.active.fg_stroke = active_fg;
    }

    /// 侧栏右缘的拖拽覆盖条,必须在所有面板之后调用。
    ///
    /// egui 原生把手以边框为中心左右各 3px,但终端的 painter 占满中央区且
    /// 后注册(同层后者赢),把手右半边的点击全被终端吃掉,只剩 3px 能拖。
    /// 这里在最后补一条 10px 命中条(后注册必然赢),拖动时直接写 PanelState,
    /// 下一帧 Panel 读取存储的宽度完成缩放(内容已 auto_shrink(false) 填满,
    /// 宽度不会回弹)。
    pub(crate) fn show_sidebar_resize_grip(&mut self, ui: &mut egui::Ui) {
        use egui::containers::panel::PanelState;
        let panel_id = egui::Id::new("sidebar");
        let Some(state) = PanelState::load(ui.ctx(), panel_id) else {
            return;
        };
        let left = state.outer_rect.left();
        let edge = state.outer_rect.right();
        let strip = egui::Rect::from_min_max(
            egui::pos2(edge - 5.0, state.outer_rect.top()),
            egui::pos2(edge + 5.0, state.outer_rect.bottom()),
        );
        let resp = ui.interact(
            strip,
            panel_id.with("resize_grip"),
            egui::Sense::click_and_drag(),
        );
        // 高亮线位置:拖拽时跟到 clamp 后的目标宽,指针越过上下限也不动,
        // 这样拖到极限后宽度和高亮都停住,不会露出背景缝
        let mut hi_edge = edge;
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let w = (pos.x - left).clamp(SIDEBAR_W_MIN, SIDEBAR_W_MAX);
            hi_edge = left + w;
            let mut rect = state.outer_rect;
            rect.max.x = left + w;
            ui.ctx()
                .data_mut(|d| d.insert_persisted(panel_id, PanelState { outer_rect: rect }));
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            // 仅绘制一条低对比度细线，避免默认黑色高亮压在终端之上。
            ui.painter().vline(
                hi_edge,
                strip.y_range(),
                Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 格式化辅助
// ---------------------------------------------------------------------------

fn framed_section(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
    ui.add_space(4.0);
}

/// 381M / 1.7G / 512K
pub fn fmt_kb(kb: u64) -> String {
    const K: u64 = 1024;
    if kb >= K * K * K {
        format!("{:.1}T", kb as f64 / (K * K * K) as f64)
    } else if kb >= K * K {
        // G 级在 10 以内给两位小数:进程内存波动是 MB 级,
        // 一位小数会被舍入吞掉,列表看起来"不刷新"
        let g = kb as f64 / (K * K) as f64;
        if g < 10.0 {
            format!("{g:.2}G")
        } else {
            format!("{g:.1}G")
        }
    } else if kb >= K {
        format!("{:.0}M", kb as f64 / K as f64)
    } else {
        format!("{kb}K")
    }
}

/// 字节数 → "3.6K" / "602B" / "12M"
pub fn fmt_bytes(b: u64) -> String {
    if b >= 1024 * 1024 * 1024 {
        format!("{:.1}G", b as f64 / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024 * 1024 {
        format!("{:.1}M", b as f64 / 1024.0 / 1024.0)
    } else if b >= 1024 {
        format!("{:.1}K", b as f64 / 1024.0)
    } else {
        format!("{b}B")
    }
}

/// 每秒字节数 → "410K"/"1.2M"
pub fn fmt_rate(bps: f64) -> String {
    if bps >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1}G", bps / 1024.0 / 1024.0 / 1024.0)
    } else if bps >= 1024.0 * 1024.0 {
        format!("{:.1}M", bps / 1024.0 / 1024.0)
    } else if bps >= 1024.0 {
        format!("{:.0}K", bps / 1024.0)
    } else {
        format!("{:.0}B", bps)
    }
}

fn fmt_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days} 天")
    } else if hours > 0 {
        format!("{hours} 小时 {mins} 分")
    } else {
        format!("{mins} 分钟")
    }
}

fn pct(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// 系统资源占用率颜色：低于 70% 正常，70% 起警告，90% 起危险。
/// CPU、物理内存和交换空间共用，避免百分比与颜色表达相互矛盾。
fn usage_color(frac: f32) -> Color32 {
    if frac >= 0.9 {
        Color32::from_rgb(0xE8, 0x4C, 0x3D)
    } else if frac >= 0.7 {
        Color32::from_rgb(0xF1, 0xA6, 0x3C)
    } else {
        Color32::from_rgb(0x4C, 0xAF, 0x50)
    }
}

// ---------------------------------------------------------------------------
// 各分区
// ---------------------------------------------------------------------------

fn sidebar_status(ui: &mut egui::Ui, host: &str, connected: bool, metrics: bool) {
    let (status, color) = if !connected {
        ("已断开", ui.visuals().error_fg_color)
    } else if metrics {
        ("监控中", Color32::from_rgb(35, 175, 121))
    } else {
        ("等待监控数据", ui.visuals().weak_text_color())
    };
    ui.horizontal(|ui| {
        let (dot, response) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 3.8, color);
        response.on_hover_text(status);
        let width = (ui.available_width() - 30.0).max(36.0);
        ui.allocate_ui_with_layout(
            vec2(width, 23.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(egui::Label::new(RichText::new(host).strong().size(15.0)).truncate())
                    .on_hover_text(host);
            },
        );
        if icon_button(
            ui,
            Icon::Copy,
            "复制主机地址",
            vec2(23.0, 23.0),
            14.0,
            ui.visuals().weak_text_color(),
        )
        .clicked()
        {
            ui.ctx().copy_text(host.to_string());
        }
    });
    if !connected || !metrics {
        ui.label(RichText::new(status).weak().size(12.0));
    }
}

fn sidebar_sysinfo(ui: &mut egui::Ui, m: Option<&SystemMetrics>) -> bool {
    let open_detail = ui
        .horizontal(|ui| {
            ui.label(RichText::new("系统资源").strong().size(14.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.link("详情")
                    .on_hover_text("打开详细系统信息页")
                    .clicked()
            })
            .inner
        })
        .inner;
    egui::Grid::new("sysinfo_grid").show(ui, |ui| {
        ui.weak("运行");
        ui.label(m.map(|m| fmt_uptime(m.uptime_secs)).unwrap_or("—".into()));
        ui.end_row();
        ui.weak("负载");
        ui.label(
            m.map(|m| format!("{:.2}, {:.2}, {:.2}", m.load[0], m.load[1], m.load[2]))
                .unwrap_or("—".into()),
        );
        ui.end_row();
    });

    let cpu = m.map_or(0.0, |m| m.cpu_percent / 100.0);
    usage_row(ui, "CPU", cpu, m.map(|_| format!("{:.0}%", cpu * 100.0)));
    for (label, values) in [
        ("内存", m.map(|m| (m.mem_used_kb, m.mem_total_kb))),
        ("交换", m.map(|m| (m.swap_used_kb, m.swap_total_kb))),
    ] {
        let frac = values.map_or(0.0, |(used, total)| pct(used, total));
        usage_row(
            ui,
            label,
            frac,
            values.map(|(used, total)| format!("{} / {}", fmt_kb(used), fmt_kb(total))),
        );
    }
    open_detail
}

/// 数值与进度条分行，窄侧栏也能读到完整单位。
fn usage_row(ui: &mut egui::Ui, label: &str, frac: f32, text: Option<String>) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(RichText::new(text.as_deref().unwrap_or("—")).size(12.0))
                    .truncate(),
            )
            .on_hover_text(format!("{:.1}%", frac * 100.0));
        });
    });
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(track, 2.0, ui.visuals().widgets.inactive.bg_fill);
    if frac > 0.0 {
        let filled = egui::Rect::from_min_size(
            track.min,
            vec2(track.width() * frac.min(1.0), track.height()),
        );
        ui.painter().rect_filled(filled, 2.0, usage_color(frac));
    }
}

/// 按排序键取前 10(采集层给的是全量进程,排序/截断都在这里做)
#[cfg(test)]
pub fn top_procs(m: &SystemMetrics, sort: ProcSort) -> Vec<&crate::session::monitor::ProcInfo> {
    let mut procs: Vec<_> = m.procs.iter().collect();
    match sort {
        ProcSort::Mem => procs.sort_by_key(|p| std::cmp::Reverse(p.rss_kb)),
        ProcSort::Cpu => procs.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
    }
    procs.truncate(10);
    procs
}

fn process_text_label(text: impl Into<egui::WidgetText>) -> egui::Label {
    // 可拖选文字，但悬停光标由调用处覆盖成箭头。
    egui::Label::new(text).selectable(true)
}

/// 进程列表(内存/CPU/进程);进程列弹性宽,整行最小宽 ≈ 56+36+20+间距,
/// 保证内容最小宽低于 SIDEBAR_W_MIN。
/// 点击"内存"/"CPU"表头切换排序键,选中列高亮;始终显示该键的前 10 名
/// (采集层给的是全量进程,高 CPU 低内存的进程不会被内存截断漏掉)
fn sidebar_processes(
    ui: &mut egui::Ui,
    m: Option<&SystemMetrics>,
    top_mem: &[crate::session::monitor::ProcInfo],
    top_cpu: &[crate::session::monitor::ProcInfo],
    sort: &mut ProcSort,
) {
    let spacing = ui.spacing().item_spacing.x;
    let cmd_w = (ui.available_width() - 56.0 - 36.0 - 2.0 * spacing).max(20.0);
    ui.horizontal(|ui| {
        for (t, w, key) in [("内存", 56.0, ProcSort::Mem), ("CPU", 36.0, ProcSort::Cpu)] {
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), egui::Sense::click());
            if resp.clicked() {
                *sort = key;
            }
            let selected = *sort == key;
            if selected || resp.hovered() {
                ui.painter().rect_filled(
                    rect,
                    5.0,
                    if selected {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().faint_bg_color
                    },
                );
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("按{t}排序"));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                t,
                egui::FontId::proportional(12.0),
                if selected {
                    ui.visuals().hyperlink_color
                } else {
                    ui.visuals().weak_text_color()
                },
            );
        }
        ui.add_sized(
            [cmd_w, 20.0],
            egui::Label::new(RichText::new("进程").weak().size(12.0)).truncate(),
        );
    });
    match m {
        Some(m) if !m.procs.is_empty() => {
            let procs = match sort {
                ProcSort::Mem => top_mem,
                ProcSort::Cpu => top_cpu,
            };
            for p in procs {
                ui.horizontal(|ui| {
                    let row_h = ui
                        .text_style_height(&egui::TextStyle::Body)
                        .ceil()
                        .max(14.0);
                    ui.add_sized([56.0, row_h], process_text_label(fmt_kb(p.rss_kb)))
                        .on_hover_cursor(egui::CursorIcon::Default);
                    ui.add_sized(
                        [36.0, row_h],
                        // 一位小数:0.3% 这类波动也能看到,整数会常年显示 0
                        process_text_label(format!("{:.1}", p.cpu)),
                    )
                    .on_hover_cursor(egui::CursorIcon::Default);
                    ui.add_sized([cmd_w, row_h], process_text_label(&p.command).truncate())
                        .on_hover_cursor(egui::CursorIcon::Default);
                });
            }
        }
        _ => {
            ui.add(process_text_label(
                RichText::new("（无数据）").small().weak(),
            ))
            .on_hover_cursor(egui::CursorIcon::Default);
        }
    }
}

/// 网络速率、折线图、延迟;右上角下拉可切换监控的网卡(None = 全部聚合)
fn sidebar_network(ui: &mut egui::Ui, monitor: &mut MonitorView) {
    let metrics = monitor.metrics.as_ref();
    // 当前选中网卡的速率(选中项不存在时回退聚合值)
    let (rx, tx) = match (&monitor.net_sel, metrics) {
        (Some(name), Some(m)) => m
            .nets
            .iter()
            .find(|n| &n.name == name)
            .map(|n| (n.rx_bps, n.tx_bps))
            .unwrap_or((m.net_rx_bps, m.net_tx_bps)),
        (None, Some(m)) => (m.net_rx_bps, m.net_tx_bps),
        _ => (0.0, 0.0),
    };
    let tx_color = ui.visuals().hyperlink_color;
    let rx_color = ui.visuals().weak_text_color();
    ui.horizontal(|ui| {
        ui.label(RichText::new("网络").strong().size(14.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // 网卡选择:全部 + 各网卡
            let cur = monitor.net_sel.clone().unwrap_or_else(|| "全部".into());
            let names: Vec<String> = metrics
                .map(|m| m.nets.iter().map(|n| n.name.clone()).collect())
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("monitor_nic")
                .selected_text(&cur)
                .width(ui.available_width().min(110.0))
                .show_ui(ui, |ui| {
                    crate::ui::dialog::mark_modal(ui.ctx());
                    if ui
                        .selectable_label(monitor.net_sel.is_none(), "全部")
                        .clicked()
                    {
                        monitor.net_sel = None;
                        ui.close();
                    }
                    for name in names {
                        let selected = monitor.net_sel.as_deref() == Some(name.as_str());
                        if ui.selectable_label(selected, &name).clicked() {
                            monitor.net_sel = Some(name);
                            ui.close();
                        }
                    }
                });
        });
    });

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("↑ {}/s", fmt_rate(tx)))
                .size(11.5)
                .color(tx_color),
        );
        ui.label(
            RichText::new(format!("↓ {}/s", fmt_rate(rx)))
                .size(11.5)
                .color(rx_color),
        );
    });
    // 两条折线共用同一纵轴。
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), egui::Sense::hover());
    let p = ui.painter_at(rect);

    let grid_color = ui.visuals().widgets.noninteractive.bg_stroke.color;
    for frac in [0.33, 0.67] {
        let y = rect.top() + rect.height() * frac;
        p.hline(rect.left()..=rect.right(), y, Stroke::new(1.0, grid_color));
    }
    // 折线图数据源:选中网卡的历史,未选则用聚合历史
    let empty_hist = VecDeque::new();
    let hist: &VecDeque<(f64, f64)> = match &monitor.net_sel {
        Some(name) => monitor.net_histories.get(name).unwrap_or(&empty_hist),
        None => &monitor.net_history,
    };
    if hist.len() >= 2 {
        let max = hist.iter().map(|(r, t)| r.max(*t)).fold(1.0f64, f64::max);
        let n = hist.len();
        let to_points = |f: fn(&(f64, f64)) -> &f64| -> Vec<Pos2> {
            hist.iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = rect.left() + rect.width() * i as f32 / (n - 1) as f32;
                    let h = (*f(v) / max) as f32 * (rect.height() - 4.0);
                    Pos2::new(x, rect.bottom() - 2.0 - h)
                })
                .collect()
        };
        let rx_pts = to_points(|v| &v.0);
        let tx_pts = to_points(|v| &v.1);
        p.add(egui::Shape::line(tx_pts, Stroke::new(1.7, tx_color)));
        p.add(egui::Shape::line(rx_pts, Stroke::new(1.7, rx_color)));
    }

    ui.horizontal(|ui| {
        let rtt = monitor
            .metrics
            .as_ref()
            .map(|m| format!("{}ms", m.rtt_ms))
            .unwrap_or_else(|| "—".into());
        ui.weak("延迟");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(rtt);
        });
    });
}

/// 磁盘列表(路径 可用/大小)
fn sidebar_disks(ui: &mut egui::Ui, m: Option<&SystemMetrics>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("磁盘").strong().size(14.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("可用/大小").weak());
        });
    });
    match m {
        Some(m) if m.disks.iter().any(|d| d.is_real()) => {
            // 侧栏只显示真实设备,虚拟文件系统(tmpfs/overlay…)在详细页里看
            for d in m.disks.iter().filter(|d| d.is_real()) {
                let frac = d.usage_frac();
                // 使用率越高底色越红
                let bg = if frac > 0.9 {
                    ui.visuals().error_fg_color.gamma_multiply(0.14)
                } else if frac > 0.7 {
                    ui.visuals().warn_fg_color.gamma_multiply(0.14)
                } else {
                    Color32::TRANSPARENT
                };
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 18.0), egui::Sense::hover());
                let size_text = format!("{}/{}", fmt_kb(d.avail_kb), fmt_kb(d.total_kb));
                // 路径可能被裁剪,悬停显示完整路径
                resp.on_hover_text(format!("{}\n{size_text}", d.path));
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, 0.0, bg);
                }
                // 占用比例条
                let fill_w = rect.width() * frac;
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        rect.left_bottom() - vec2(0.0, 2.0),
                        vec2(fill_w, 2.0),
                    ),
                    0.0,
                    if frac >= 0.7 {
                        usage_color(frac)
                    } else {
                        ui.visuals().hyperlink_color
                    },
                );
                ui.painter().text(
                    rect.right_center() - vec2(2.0, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    &size_text,
                    egui::FontId::proportional(11.5),
                    ui.visuals().weak_text_color(),
                );
                // 路径裁剪到尺寸文本左侧,超长路径不再与可用空间重叠
                let size_w = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        size_text.clone(),
                        egui::FontId::proportional(11.5),
                        ui.visuals().weak_text_color(),
                    )
                    .size()
                    .x
                });
                let path_clip = egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(rect.right() - size_w - 8.0, rect.bottom()),
                );
                ui.painter().with_clip_rect(path_clip).text(
                    rect.left_center() + vec2(2.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    &d.path,
                    egui::FontId::proportional(11.5),
                    ui.visuals().text_color(),
                );
            }
        }
        _ => {
            ui.label(RichText::new("（无数据）").small().weak());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::monitor::{ProcInfo, SystemMetrics};
    use egui_kittest::kittest::Queryable;

    fn procs(spec: &[(u64, f32, &str)]) -> SystemMetrics {
        SystemMetrics {
            procs: spec
                .iter()
                .map(|&(rss_kb, cpu, command)| ProcInfo {
                    rss_kb,
                    cpu,
                    command: command.into(),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn top_procs_by_mem() {
        // 高 CPU 低内存的进程在内存排序下进不了前 10 之外的也应排后
        let m = procs(&[
            (100, 90.0, "cpu_hog"),
            (9000, 0.1, "mem_hog"),
            (500, 1.0, "mid"),
        ]);
        let top = top_procs(&m, ProcSort::Mem);
        assert_eq!(top[0].command, "mem_hog");
        assert_eq!(top[1].command, "mid");
        assert_eq!(top[2].command, "cpu_hog");
    }

    #[test]
    fn top_procs_by_cpu() {
        let m = procs(&[
            (100, 90.0, "cpu_hog"),
            (9000, 0.1, "mem_hog"),
            (500, 1.0, "mid"),
        ]);
        let top = top_procs(&m, ProcSort::Cpu);
        assert_eq!(top[0].command, "cpu_hog");
        assert_eq!(top[1].command, "mid");
        assert_eq!(top[2].command, "mem_hog");
    }

    #[test]
    fn top_procs_truncates_to_10() {
        let spec: Vec<(u64, f32, String)> = (0..20)
            .map(|i| (i as u64, i as f32, format!("p{i}")))
            .collect();
        let m = procs(
            &spec
                .iter()
                .map(|(r, c, n)| (*r, *c, n.as_str()))
                .collect::<Vec<_>>(),
        );
        assert_eq!(top_procs(&m, ProcSort::Mem).len(), 10);
        assert_eq!(top_procs(&m, ProcSort::Cpu).len(), 10);
    }

    #[test]
    fn process_text_uses_arrow_cursor() {
        let metrics = procs(&[(1024, 0.5, "sshd")]);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(220.0, 100.0))
            .build_ui_state(
                |ui, state: &mut (SystemMetrics, ProcSort)| {
                    let (metrics, sort) = state;
                    let rows = metrics.procs.clone();
                    sidebar_processes(ui, Some(metrics), &rows, &rows, sort);
                },
                (metrics, ProcSort::Mem),
            );

        let command_rect = harness.get_by_label("sshd").rect();
        harness.hover_at(command_rect.center());
        harness.run();
        assert_eq!(
            harness.output().platform_output.cursor_icon,
            egui::CursorIcon::Default
        );
    }

    #[test]
    fn process_text_remains_selectable() {
        let ctx = egui::Context::default();
        let mut senses_drag = false;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            senses_drag = ui.add(process_text_label("sshd")).sense.senses_drag();
        });
        assert!(senses_drag, "selectable process text should sense drags");
    }

    #[test]
    fn resource_usage_color_tracks_thresholds() {
        assert_eq!(usage_color(0.0), Color32::from_rgb(0x4C, 0xAF, 0x50));
        assert_eq!(usage_color(0.69), Color32::from_rgb(0x4C, 0xAF, 0x50));
        assert_eq!(usage_color(0.70), Color32::from_rgb(0xF1, 0xA6, 0x3C));
        assert_eq!(usage_color(0.89), Color32::from_rgb(0xF1, 0xA6, 0x3C));
        assert_eq!(usage_color(0.90), Color32::from_rgb(0xE8, 0x4C, 0x3D));
        assert_eq!(usage_color(1.0), Color32::from_rgb(0xE8, 0x4C, 0x3D));
    }
}
