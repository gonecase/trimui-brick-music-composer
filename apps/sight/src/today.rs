//! Practice beyond the course's own order: the list for today, and the weekly cold read.

use crate::app::{Mode, Trainer, NOT_WRITTEN};
use crate::coach::{self, Task};
use crate::course::{self, STEPS, UNITS};
use crate::drills::Kind;
use crate::facts;
use crate::progress::{day, Entry};
use crate::view::{dialog, fit, Metrics};
use brick_core::{ui, ui_bold, Button, Canvas};
use satb::view::draw_ui_with_music as text;

/// A line of today's list.
#[derive(Clone, Debug)]
pub struct Item {
    pub task: Task,
    pub title: String,
    pub why: String,
    pub done: bool,
}

/// The list of one day.
#[derive(Clone, Debug, Default)]
pub struct Today {
    day: i64,
    pub items: Vec<Item>,
    /// Chosen line, while the list is on screen.
    pub row: Option<usize>,
}

impl Trainer {
    /// Show the list; a new one on a new day, or when everything is done.
    pub(crate) fn open_today(&mut self) {
        let now = satb::library::now();
        let t = &self.today;
        if t.day != day(now) || t.items.iter().all(|i| i.done) {
            // a place that was chosen by hand counts too
            let here = self.current_place();
            let tasks = coach::session(&self.progress, now).into_iter().map(|t| match t {
                Task::Course(_) => Task::Course(here),
                t => t,
            });
            let p = &self.progress;
            let items = tasks.map(|task| Item { task, title: task.title(), why: task.why(p, now), done: false }).collect();
            self.today = Today { day: day(now), items, row: None };
        }
        // the lesson may have been read, or another one chosen, without the list
        let here = Task::Course(self.current_place());
        let why = here.why(&self.progress, now);
        for i in self.today.items.iter_mut().filter(|i| !i.done && matches!(i.task, Task::Course(_))) {
            (i.task, i.title, i.why) = (here, here.title(), why.clone());
        }
        self.menu = None;
        let next = self.today.items.iter().position(|i| !i.done).unwrap_or(0);
        self.today.row = Some(next);
    }

    pub(crate) fn today_input(&mut self, b: Button) {
        let Some(row) = self.today.row else { return };
        match b {
            Button::Up => self.today.row = Some(row.saturating_sub(1)),
            Button::Down => self.today.row = Some((row + 1).min(self.today.items.len().saturating_sub(1))),
            Button::A | Button::Start => {
                self.today.row = None;
                if let Some(i) = self.today.items.get(row) {
                    self.begin(i.task);
                }
            }
            Button::B | Button::Menu | Button::Fn1 | Button::Select => self.today.row = None,
            _ => {}
        }
    }

    fn begin(&mut self, task: Task) {
        let other = self.task.is_some();
        self.leave();
        if let Task::Flash(_) = task {
            if other {
                // the music on screen belonged to the task before
                self.new_piece();
            }
            return self.open_drill(Kind::Find, Some(task));
        }
        self.task = Some(task);
        self.new_piece();
        self.message = "Start: read it".into();
    }

    /// Tick off the task that was just done, and show what is next.
    pub(crate) fn task_done(&mut self, task: Task) {
        if let Some(i) = self.today.items.iter_mut().find(|i| i.task == task && !i.done) {
            i.done = true;
        }
        if self.progress.failed {
            // on the score, where it can be seen
            self.message = NOT_WRITTEN.into();
        } else if self.today.items.iter().all(|i| i.done) {
            self.message = "All done for today. Well read!".into();
        } else {
            self.open_today();
        }
    }

    /// Back to the course or free practice.
    pub(crate) fn leave(&mut self) {
        self.task = None;
        self.cold = None;
    }

    // ---- cold read -------------------------------------------------------

    /// One piece at your level, one try, and a score that can be compared over months.
    pub(crate) fn start_cold(&mut self) {
        let wait = coach::cold_wait(&self.progress);
        if wait > 0 {
            self.message = format!("First read {wait} more {}", if wait == 1 { "piece" } else { "pieces" });
            return;
        }
        self.menu = None;
        self.task = None;
        self.cold = Some(coach::cold_level(&self.progress));
        self.new_piece();
        self.message = "One try, no listening. Start when ready".into();
    }

    /// Buttons before the test starts.
    pub(crate) fn cold_input(&mut self, b: Button) {
        match b {
            Button::Start => self.start(Mode::Read),
            Button::B | Button::Menu | Button::Select => {
                self.leave();
                self.new_piece();
                self.message = "Test left, nothing counted".into();
            }
            _ => self.message = "Start: begin the test. B: leave it".into(),
        }
    }

    /// Write down the result. Bars that were not reached count as missed.
    pub(crate) fn cold_done(&mut self) {
        let Some(level) = self.cold else { return };
        let of = self.piece.bars.len() as u32;
        let right = (0..self.read.len()).filter(|&b| self.read[b] && !self.missed[b]).count() as u32;
        let rating = match right * 100 / of.max(1) {
            90.. => 2,
            70.. => 3,
            50.. => 4,
            _ => 5,
        };
        let e = Entry {
            track: coach::COLD.into(),
            level,
            after: 0.0,
            rating,
            marked: true,
            facts: facts::count(&self.piece, &self.read, &self.missed),
            right,
            of,
            ..self.entry()
        };
        self.progress.add(e);
        self.leave();
        self.new_piece();
        self.message = format!("{right} of {of} bars right");
        if self.progress.failed {
            self.message = format!("{}. {NOT_WRITTEN}", self.message);
        } else {
            self.stats = Some(crate::view::COLD_PAGE);
        }
    }

    /// When the next test is due, for the menu.
    pub(crate) fn cold_when(&self) -> String {
        let now = satb::library::now();
        match (coach::cold_wait(&self.progress), coach::cold_next(&self.progress, now)) {
            (0, Some(t)) if t > now => match (t - now).div_ceil(coach::DAY) {
                1 => "due tomorrow".into(),
                d => format!("due in {d} days"),
            },
            (0, _) => "due now".into(),
            (1, _) => "after 1 more piece".into(),
            (n, _) => format!("after {n} more pieces"),
        }
    }

    // ---- tempo -----------------------------------------------------------

    /// Tempo at which the unit counts as fluent.
    pub(crate) fn target(&self) -> Option<u32> {
        self.lesson.map(|at| coach::target_tempo(at.unit, self.piece.meter))
    }
}

pub(crate) fn draw(e: &Trainer, c: &mut Canvas, m: &Metrics) {
    let Some(sel) = e.today.row else { return };
    let t = e.theme();
    let (x, _, w, _) = m.dialog();
    let (top, bottom) = dialog(c, t, m, m.dialog(), "Today, about 10 minutes", "A start  B close");
    let items = &e.today.items;
    // two lines for each, smaller if the text is large
    let row_h = ((bottom - top) / items.len().max(1) as f32).min(m.line_h * 2.4);
    let px = m.px.min(row_h / 3.1);
    for (i, item) in items.iter().enumerate() {
        let y = top + i as f32 * row_h;
        if i == sel {
            c.rect(x + 16.0, y - 2.0, w - 32.0, row_h - 6.0, t.panel.mix(t.voices[2], 0.3));
        }
        let (cx, cy, r) = (x + 28.0 + px * 0.6, y + row_h * 0.45, px * 0.42);
        c.circle(cx, cy, r, if item.done { t.voices[3] } else { t.line });
        if !item.done {
            c.circle(cx, cy, r - 3.0, if i == sel { t.panel.mix(t.voices[2], 0.3) } else { t.panel });
        }
        let left = cx + px * 1.1;
        let room = x + w - 32.0 - left;
        let size = {
            let w = ui_bold().measure(px, &item.title);
            if w > room { px * room / w } else { px }
        };
        let title = if item.done { t.dim } else { t.ink };
        c.draw_text(ui_bold(), size, left, y + row_h * 0.04, title, &item.title);
        let size = fit(c, px * 0.9, room, &item.why);
        text(c, left, y + row_h * 0.47, size, t.dim, &item.why);
    }
    if items.is_empty() {
        c.draw_text(ui(), m.px, x + 28.0, top, t.dim, "Nothing for today.");
    }
}

/// Name of what is on screen, for the header; none for the course and free practice.
pub(crate) fn title(e: &Trainer) -> Option<String> {
    if e.cold.is_some() {
        return Some("Cold read".into());
    }
    match e.task? {
        Task::Weak(tag) => {
            let name = tag.name();
            let mut c = name.chars();
            Some(c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()))
        }
        Task::Review(at) => Some(format!("Review {} {}", UNITS[at.unit].id, STEPS[at.step].name())),
        Task::Easy(at) => Some(format!("Easy {} {}", UNITS[at.unit].id, STEPS[at.step].name())),
        Task::Course(_) | Task::Flash(_) => None,
    }
}

/// Track in the history for a task.
pub(crate) fn track_of(task: Option<Task>) -> &'static str {
    task.and_then(Task::track).unwrap_or(course::TRACK)
}
