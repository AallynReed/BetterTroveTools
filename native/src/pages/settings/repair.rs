//! Repair Game Install on the Directories tab: pick a Glyph or Steam install, repair it from
//! Trion's patch server, follow `receive_game_repair_progress`, stop it, read the result.

use iced::font::Weight;
use iced::widget::{column, row};
use iced::{Color, Element, Length};

use super::api::{Install, Progress, StartError};
use super::Message;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Starting,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Muted,
    Ok,
    Warn,
    Error,
}

#[derive(Debug, Default)]
pub struct Repair {
    pub installs: Option<Vec<Install>>,
    pub load_problem: Option<String>,
    pub path: String,
    pub deep: bool,
    pub phase: Phase,
    pub cancelling: bool,
    pub checked: u64,
    pub total: u64,
    pub status: Option<(String, Tone)>,
    pub errors: Vec<String>,
}

/// en-US `toLocaleString()` of a count, as the web formatted these.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The status line for a progress push, as the web's `_gameRepairHandler` wrote it.
pub fn status_for(p: &Progress) -> Option<(String, Tone)> {
    let (checked, total, repaired, failed) = (grouped(p.checked), grouped(p.total), grouped(p.repaired), grouped(p.failed));
    let line = match p.stage.as_str() {
        "checking" => (t("settings.repair_contacting"), Tone::Muted),
        "progress" => {
            let key = if p.repaired > 0 { "settings.repair_progress_fixed" } else { "settings.repair_progress" };
            (tf(key, &[("checked", &checked), ("total", &total), ("repaired", &repaired)]), Tone::Muted)
        }
        "done" => match &p.error {
            Some(e) => (tf("settings.repair_failed", &[("error", e)]), Tone::Error),
            None if p.cancelled && p.repaired > 0 => (tf("settings.repair_cancelled_fixed", &[("repaired", &repaired)]), Tone::Muted),
            None if p.cancelled => (t("settings.repair_cancelled"), Tone::Muted),
            None if p.failed > 0 => (tf("settings.repair_partial", &[("repaired", &repaired), ("failed", &failed)]), Tone::Warn),
            None if p.repaired > 0 => (tf("settings.repair_done_fixed", &[("repaired", &repaired), ("total", &total)]), Tone::Ok),
            None => (tf("settings.repair_done_clean", &[("total", &total)]), Tone::Ok),
        },
        _ => return None,
    };
    Some(line)
}

pub fn start_error(e: &StartError) -> String {
    match e {
        StartError::Code(c) => t(match c.as_str() {
            "GAME_RUNNING" => "settings.repair_game_running",
            "BUSY" => "settings.repair_busy",
            _ => "settings.repair_not_an_install",
        }),
        StartError::Other(e) => tf("settings.repair_failed", &[("error", e)]),
    }
}

impl Repair {
    pub fn busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Takes a fresh install list, keeping the chosen one if it is still there.
    pub fn set_installs(&mut self, list: Vec<Install>) {
        if !list.iter().any(|i| i.path == self.path) {
            self.path = list.first().map(|i| i.path.clone()).unwrap_or_default();
        }
        self.installs = Some(list);
        self.load_problem = None;
    }

    pub fn begin(&mut self) {
        self.phase = Phase::Starting;
        self.cancelling = false;
        (self.checked, self.total) = (0, 0);
        self.errors.clear();
        self.status = None;
    }

    pub fn started(&mut self, result: Result<(), StartError>) {
        match result {
            Err(e) => {
                self.phase = Phase::Idle;
                self.status = Some((start_error(&e), Tone::Error));
            }
            // A run that fails at once can report `done` before this answer arrives.
            Ok(()) if self.phase == Phase::Starting => {
                self.phase = Phase::Running;
                self.status = Some((t("settings.repair_contacting"), Tone::Muted));
            }
            Ok(()) => {}
        }
    }

    pub fn cancel(&mut self) {
        self.cancelling = true;
        self.status = Some((t("settings.repair_cancelling"), Tone::Muted));
    }

    /// Applies one push. True when the run finished, so the install list should be reloaded.
    pub fn progress(&mut self, p: &Progress) -> bool {
        match p.stage.as_str() {
            "checking" | "progress" => {
                self.phase = Phase::Running;
                if p.stage == "progress" {
                    (self.checked, self.total) = (p.checked, p.total);
                }
                if !self.cancelling {
                    self.status = status_for(p);
                }
                false
            }
            "done" => {
                self.phase = Phase::Idle;
                self.cancelling = false;
                self.errors = p.errors.clone();
                self.status = status_for(p);
                true
            }
            _ => false,
        }
    }

    fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.checked as f32 / self.total as f32
        }
    }

    pub fn chosen(&self) -> Option<&Install> {
        self.installs.as_ref()?.iter().find(|i| i.path == self.path)
    }
}

fn tone_color(tone: Tone) -> Color {
    match tone {
        Tone::Muted => MUTED,
        Tone::Ok => SUCCESS,
        Tone::Warn => WARNING,
        Tone::Error => DANGER_INK,
    }
}

pub fn view(r: &Repair) -> Element<'_, Message> {
    let mut rows: Vec<Element<'_, Message>> = Vec::new();
    match &r.installs {
        None => rows.push(muted(r.load_problem.clone().unwrap_or_else(|| t("native.loading"))).into()),
        Some(list) if list.is_empty() => rows.push(muted(t("settings.repair_no_installs")).into()),
        Some(list) => {
            let choices: Vec<Choice> = list.iter().map(|i| Choice { key: i.path.clone(), text: i.name.clone() }).collect();
            let picker: Element<'_, Message> = if r.busy() {
                body(r.chosen().map(|i| i.name.clone()).unwrap_or_default()).into()
            } else {
                choice_select(choices, &r.path, Length::Fill, Message::RepairInstall)
            };
            rows.push(column![label(t("settings.repair_install_label")), picker].spacing(S1).into());
            if let Some(chosen) = r.chosen() {
                rows.push(label(chosen.path.clone()).into());
            }
            if !r.busy() {
                rows.push(setting(t("settings.repair_deep_check"), t("settings.repair_deep_check_help"), toggle(r.deep, Message::RepairDeep)));
            }
            let action = if r.phase == Phase::Running {
                button(Kind::Secondary, Some(Icon::Close), t("settings.repair_cancel"), (!r.cancelling).then_some(Message::RepairCancel))
            } else {
                button(Kind::Primary, Some(Icon::Wrench), t("settings.repair_start"), (r.phase == Phase::Idle && !r.path.is_empty()).then_some(Message::RepairAsk))
            };
            rows.push(row![action].into());
            if r.phase == Phase::Running {
                rows.push(progress(r.fraction()));
            }
            if let Some((message, tone)) = &r.status {
                rows.push(text(message.clone(), FS_LABEL, tone_color(*tone), Weight::Normal).into());
            }
            if r.phase == Phase::Idle && !r.errors.is_empty() {
                rows.push(column(r.errors.iter().map(|e| label(e.clone()).into())).spacing(S1).into());
            }
        }
    }
    section(t("settings.repair_install"), Some(t("settings.repair_install_help")), rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(stage: &str) -> Progress {
        Progress { stage: stage.into(), ..Default::default() }
    }

    #[test]
    fn statuses_match_the_web_wording() {
        crate::i18n::set_language("en_US");
        let mut p = push("progress");
        (p.checked, p.total) = (1200, 45000);
        assert_eq!(status_for(&p).unwrap().0, "Checked 1,200 of 45,000 files");
        p.repaired = 3;
        assert!(status_for(&p).unwrap().0.ends_with("3 repaired"));

        let mut done = push("done");
        done.total = 10;
        assert_eq!(status_for(&done).unwrap(), ("All 10 files are intact. Nothing needed repairing.".into(), Tone::Ok));
        done.repaired = 2;
        assert_eq!(status_for(&done).unwrap(), ("Repaired 2 of 10 files.".into(), Tone::Ok));
        done.failed = 1;
        assert_eq!(status_for(&done).unwrap().1, Tone::Warn);
        done.cancelled = true;
        assert_eq!(status_for(&done).unwrap().0, "Repair stopped after fixing 2 files.");
        done.repaired = 0;
        assert_eq!(status_for(&done).unwrap().0, "Repair stopped.");
        done.error = Some("offline".into());
        assert_eq!(status_for(&done).unwrap(), ("Repair failed: offline".into(), Tone::Error));
        assert_eq!(start_error(&StartError::Code("BUSY".into())), "A repair is already running.");
        assert_eq!(start_error(&StartError::Code("GAME_RUNNING".into())), "Trove is running from this install. Close the game, then repair.");
    }

    #[test]
    fn an_early_done_is_not_overwritten_by_the_start_answer() {
        crate::i18n::set_language("en_US");
        let mut r = Repair::default();
        r.begin();
        let mut done = push("done");
        done.error = Some("offline".into());
        assert!(r.progress(&done));
        r.started(Ok(()));
        assert_eq!(r.phase, Phase::Idle);
        assert_eq!(r.status.as_ref().unwrap().1, Tone::Error);
    }

    #[test]
    fn cancelling_keeps_its_line_until_done() {
        crate::i18n::set_language("en_US");
        let mut r = Repair::default();
        r.begin();
        r.started(Ok(()));
        r.cancel();
        let mut p = push("progress");
        (p.checked, p.total) = (5, 10);
        r.progress(&p);
        assert_eq!(r.status.as_ref().unwrap().0, "Stopping…");
        assert_eq!(r.fraction(), 0.5);
    }

    #[test]
    fn install_choice_survives_a_reload() {
        let a = Install { name: "A".into(), path: "a".into() };
        let b = Install { name: "B".into(), path: "b".into() };
        let mut r = Repair::default();
        r.set_installs(vec![a.clone(), b.clone()]);
        assert_eq!(r.path, "a");
        r.path = "b".into();
        r.set_installs(vec![a.clone(), b]);
        assert_eq!(r.path, "b");
        r.set_installs(vec![a]);
        assert_eq!(r.path, "a");
    }
}
