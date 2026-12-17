//! Chat transcript rendering for the Claude panel: bubbles, activity groups, change cards, a light
//! markdown renderer (headings, bullets, **bold**, `code`, fenced blocks) and the empty state.
use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, RichText, Sense, Stroke, text::{LayoutJob, TextFormat}};

use crate::theme::{self, ACCENT, BG0, BG2, ERR, MUTED, OK, STROKE, TEXT, WARN, accent_tint, muted, semi};

pub enum Chat {
    User { text: String, chips: Vec<String> },
    Assistant(String),
    Tool { name: String, summary: String },
    ToolErr(String),
    Result { ok: bool, cost: f64, secs: f32 },
    Changes { files: Vec<(String, usize, usize)> },
    System(String),
    Error(String),
}

pub struct Suggestion {
    pub title: &'static str,
    pub desc: &'static str,
    pub prompt: &'static str,
}

pub enum ChatAction {
    Prompt(String),
    OpenDiff,
}

/// Draws the whole transcript. The caller owns the surrounding `ScrollArea`.
pub fn messages(ui: &mut egui::Ui, chat: &[Chat], busy: bool, live: &str, elapsed: f32, has_episode: bool, suggestions: &[Suggestion]) -> Option<ChatAction> {
    let mut action = None;
    ui.spacing_mut().item_spacing.y = 10.0;
    if chat.is_empty() && !busy {
        empty_state(ui, has_episode, suggestions, &mut action);
        return action;
    }
    let mut i = 0;
    while i < chat.len() {
        match &chat[i] {
            Chat::Tool { .. } | Chat::ToolErr(_) => {
                let start = i;
                while i < chat.len() && matches!(chat[i], Chat::Tool { .. } | Chat::ToolErr(_)) {
                    i += 1;
                }
                activity(ui, &chat[start..i], start, busy && i == chat.len());
                continue;
            }
            Chat::User { text, chips } => user_bubble(ui, text, chips),
            Chat::Assistant(t) => {
                assistant_header(ui);
                markdown(ui, t);
            }
            Chat::Result { ok, cost, secs } => {
                ui.horizontal(|ui| {
                    theme::status_dot(ui, if *ok { OK } else { ERR });
                    let c = if *cost > 0.0 { format!(" · ${cost:.3}") } else { String::new() };
                    ui.label(muted(format!("{} in {:.0}s{c}", if *ok { "Done" } else { "Failed" }, secs)));
                });
            }
            Chat::Changes { files } => {
                theme::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(semi(format!("Changed {} file{}", files.len(), if files.len() == 1 { "" } else { "s" }), 12.5));
                        theme::right_aligned(ui, |ui| {
                            if theme::ghost_button(ui, "View diff").clicked() {
                                action = Some(ChatAction::OpenDiff);
                            }
                        });
                    });
                    for (f, a, r) in files {
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(RichText::new(f).monospace().size(11.5).color(TEXT)).truncate());
                            theme::right_aligned(ui, |ui| {
                                ui.label(RichText::new(format!("−{r}")).monospace().size(11.5).color(ERR));
                                ui.label(RichText::new(format!("+{a}")).monospace().size(11.5).color(OK));
                            });
                        });
                    }
                    ui.label(muted("Preview reloaded."));
                });
            }
            Chat::System(t) => {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t).small().italics().color(MUTED));
                });
            }
            Chat::Error(t) => {
                egui::Frame::new()
                    .fill(Color32::from_rgb(48, 27, 30))
                    .stroke(Stroke::new(1.0, ERR.gamma_multiply(0.45)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(t).color(Color32::from_rgb(255, 170, 170)).size(12.5));
                    });
            }
            Chat::Tool { .. } | Chat::ToolErr(_) => unreachable!(),
        }
        i += 1;
    }
    if busy {
        if !live.trim().is_empty() {
            assistant_header(ui);
            markdown(ui, live);
        }
        typing(ui, elapsed);
    }
    action
}

fn empty_state(ui: &mut egui::Ui, has_episode: bool, suggestions: &[Suggestion], action: &mut Option<ChatAction>) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        ui.label(semi("What should we change?", 19.0));
        ui.add_space(2.0);
        ui.label(muted(if has_episode {
            "Click something in the preview, then describe the edit.\nClaude edits the scene code; you watch and steer."
        } else {
            "Open an episode first, then ask Claude to edit it."
        }));
    });
    if !has_episode {
        return;
    }
    ui.add_space(8.0);
    theme::section_label(ui, "Try one of these");
    for s in suggestions {
        let r = theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semi(s.title, 13.0));
            ui.label(muted(s.desc));
        });
        let resp = r.response.interact(Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter().rect_stroke(r.response.rect, CornerRadius::same(12), Stroke::new(1.0, ACCENT.gamma_multiply(0.7)), egui::StrokeKind::Inside);
        }
        if resp.clicked() {
            *action = Some(ChatAction::Prompt(s.prompt.to_string()));
        }
    }
}

fn user_bubble(ui: &mut egui::Ui, text: &str, chips: &[String]) {
    ui.with_layout(Layout::top_down(Align::Max), |ui| {
        let max_w = (ui.available_width() * 0.9).max(140.0);
        egui::Frame::new()
            .fill(accent_tint(0.16))
            .stroke(Stroke::new(1.0, accent_tint(0.38)))
            .corner_radius(CornerRadius { nw: 14, ne: 14, sw: 14, se: 4 })
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_max_width(max_w);
                if !chips.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for c in chips {
                            theme::pill(ui, c, ACCENT, accent_tint(0.16));
                        }
                    });
                }
                ui.label(RichText::new(text).size(13.5).color(TEXT));
            });
    });
}

fn assistant_header(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(16.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 8.0, ACCENT);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "C", FontId::new(10.0, theme::semibold()), Color32::from_rgb(30, 16, 8));
        ui.label(RichText::new("Claude").font(FontId::new(12.0, theme::semibold())).color(MUTED));
    });
}

fn typing(ui: &mut egui::Ui, elapsed: f32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::Vec2::new(30.0, 16.0), Sense::hover());
        let t = ui.input(|i| i.time) as f32;
        for k in 0..3 {
            let ph = ((t * 3.2 - k as f32 * 0.7).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let c = egui::pos2(r.left() + 6.0 + k as f32 * 9.0, r.center().y - ph * 2.5);
            ui.painter().circle_filled(c, 2.6, ACCENT.gamma_multiply(0.35 + 0.65 * ph));
        }
        ui.label(muted(format!("Working · {elapsed:.0}s")));
    });
}

fn activity(ui: &mut egui::Ui, items: &[Chat], idx: usize, live: bool) {
    let n = items.len();
    let last = items.iter().rev().find_map(|c| if let Chat::Tool { name, .. } = c { Some(name.as_str()) } else { None }).unwrap_or("tool");
    let title = if live { format!("Working: {last}") } else { format!("{n} action{}", if n == 1 { "" } else { "s" }) };
    egui::CollapsingHeader::new(RichText::new(title).font(FontId::new(12.0, theme::medium())).color(MUTED)).id_salt(("activity", idx)).default_open(live).show(ui, |ui| {
        for c in items {
            match c {
                Chat::Tool { name, summary } => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).font(FontId::new(11.5, theme::semibold())).color(TEXT));
                        ui.add(egui::Label::new(RichText::new(summary).monospace().size(11.0).color(MUTED)).truncate());
                    });
                }
                Chat::ToolErr(t) => {
                    ui.add(egui::Label::new(RichText::new(format!("⚠ {t}")).size(11.5).color(WARN)).wrap());
                }
                _ => {}
            }
        }
    });
}

// ---------------------------------------------------------------- markdown-lite

fn push_span(job: &mut LayoutJob, buf: &mut String, bold: bool, code: bool, size: f32, color: Color32) {
    if buf.is_empty() {
        return;
    }
    let fmt = if code {
        TextFormat { font_id: FontId::monospace(size - 1.0), color: Color32::from_rgb(255, 196, 150), background: Color32::from_rgb(38, 34, 34), line_height: Some(size * 1.5), ..Default::default() }
    } else {
        TextFormat { font_id: FontId::new(size, if bold { theme::semibold() } else { FontFamily::Proportional }), color, line_height: Some(size * 1.5), ..Default::default() }
    };
    job.append(buf, 0.0, fmt);
    buf.clear();
}

fn inline_job(prefix: &str, line: &str, size: f32, color: Color32, max_w: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w;
    let mut buf = String::from(prefix);
    let (mut bold, mut code) = (false, false);
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !code && chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            push_span(&mut job, &mut buf, bold, code, size, color);
            bold = !bold;
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            push_span(&mut job, &mut buf, bold, code, size, color);
            code = !code;
            i += 1;
            continue;
        }
        buf.push(chars[i]);
        i += 1;
    }
    push_span(&mut job, &mut buf, bold, code, size, color);
    job
}

fn code_block(ui: &mut egui::Ui, code: &str) {
    egui::Frame::new().fill(BG0).stroke(Stroke::new(1.0, STROKE)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(code.trim_end()).monospace().size(11.5).color(Color32::from_rgb(210, 214, 226))).wrap());
    });
}

pub fn markdown(ui: &mut egui::Ui, text: &str) {
    let w = ui.available_width();
    let mut in_code = false;
    let mut code = String::new();
    ui.spacing_mut().item_spacing.y = 3.0;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if in_code {
                code_block(ui, &code);
                code.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code.push_str(line);
            code.push('\n');
            continue;
        }
        let t = line.trim_end();
        if t.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }
        if let Some(h) = t.strip_prefix("### ").or_else(|| t.strip_prefix("## ")).or_else(|| t.strip_prefix("# ")) {
            ui.add_space(2.0);
            ui.label(semi(h, 14.5));
            continue;
        }
        let trimmed = t.trim_start();
        if let Some(b) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            ui.label(inline_job("•  ", b, 13.5, TEXT, w));
            continue;
        }
        ui.label(inline_job("", t, 13.5, TEXT, w));
    }
    if in_code && !code.is_empty() {
        code_block(ui, &code);
    }
    let _ = BG2;
}
