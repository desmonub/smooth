//! The pill's main panel: music, timer, things kept, the day.
use super::bar::{greeting, music_color};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::Color;
use smooth_core::config::Shelf;
use smooth_core::date::{clock, countdown, minutes};
use smooth_core::i18n::{capital, long_date, month, tr, weekday_short};
use smooth_core::layout::columns;
use smooth_core::stash::{Stash, StashItem, StashKind};
use smooth_core::{rect, Rect};

const W: f32 = 456.0;
const PAD: f32 = 18.0;
const LIST: f32 = 186.0;
/// How things stand on the shelf.
const COLS: usize = 4;
/// The same on a large one: its own panel, how wide a thing is at least and how high, and what is below them.
pub const LARGE_W: f32 = 640.0;
const TILE: (f32, f32) = (132.0, 142.0);
const TILE_GAP: f32 = 8.0;
/// The light behind a tile reaches this far around its picture, which itself stands in line with the title.
const TILE_PAD: f32 = 8.0;
const FOOT: f32 = 34.0;

fn tabs(st: &State) -> Vec<Tab> {
    let h = &st.cfg.home;
    [(h.stash, Tab::Stash), (st.cfg.shelf() == Shelf::Pill, Tab::Shelf), (h.todo, Tab::Todo), (h.notifications, Tab::Notes)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// The tab on show; the chosen one may have been switched off.
fn tab(st: &State) -> Option<Tab> {
    let t = tabs(st);
    t.iter().copied().find(|x| *x == st.tab).or(t.first().copied())
}
fn weeks(st: &State) -> usize {
    if !st.month {
        return 1;
    }
    let first = smooth_core::date::Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}
fn agenda_height(st: &State) -> f32 {
    let n = st.agenda(st.day).len();
    if n == 0 {
        40.0
    } else {
        n.min(4) as f32 * 40.0
    }
}

/// How high the list is. A large shelf takes two rows, if the screen has the room.
fn list_height(st: &State, ctx: Ctx) -> f32 {
    if tab(st) != Some(Tab::Shelf) || !st.cfg.large_shelf() {
        return LIST;
    }
    let free = ctx.h - 24.0 - height(st);
    LIST + (large_height(st, W - 2.0 * PAD).min(2.0 * TILE.1 + 14.0 + FOOT) - LIST).min(free).max(0.0)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (W, (height(st) - LIST + list_height(st, ctx)).min(ctx.h - 24.0))
}
fn height(st: &State) -> f32 {
    let h = &st.cfg.home;
    let mut y = PAD + 50.0 + 12.0;
    if h.media && st.track.is_some() {
        y += 116.0 + 10.0;
    }
    if h.timer {
        y += 52.0 + 10.0;
    }
    if tab(st).is_some() {
        y += 36.0 + 10.0 + LIST + 10.0;
    }
    if h.calendar {
        y += 34.0 + 22.0 + weeks(st) as f32 * 40.0 + 8.0 + agenda_height(st) + 8.0 + 40.0 + PAD - 4.0;
    }
    y
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let h = &st.cfg.home;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(50.0);
    a.cut_top(12.0);
    let set = head.cut_right(36.0);
    ui.icon_button(set.center(34.0, 34.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    if let Some(r) = st.update.newer() {
        let b = head.cut_right(36.0).center(30.0, 30.0);
        ui.p.fill(b, 15.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 14.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &r.version.to_string()), 15.0, Act::Open(What::Update));
        head.cut_right(8.0);
    }
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 30.0, 600) + 6.0;
    ui.right(&time, head.cut_right(w), 30.0, 600, c.text);
    head.cut_right(10.0);
    ui.text(&greeting(st), rect(head.x, head.y + 2.0, head.w, 26.0), 19.0, 600, c.text);
    ui.text(&capital(&long_date(st.today())), rect(head.x, head.y + 28.0, head.w, 18.0), 12.5, 400, c.dim);

    if h.media && st.track.is_some() {
        media(ui, a.cut_top(116.0));
        a.cut_top(10.0);
    }
    if h.timer {
        timer(ui, a.cut_top(52.0));
        a.cut_top(10.0);
    }
    if let Some(on) = tab(st) {
        let items: Vec<_> = tabs(st)
            .into_iter()
            .map(|t| {
                let (name, n) = match t {
                    Tab::Stash => (tr("Stash"), 0),
                    Tab::Shelf => (tr("Shelf"), st.stash.shelf().count()),
                    Tab::Todo => (tr("To do"), st.todos.iter().filter(|t| !t.done).count()),
                    Tab::Notes => (tr("Notifications"), st.unread()),
                };
                (if n > 0 { format!("{name}  {n}") } else { name.to_string() }, t == on, Act::Tab(t))
            })
            .collect();
        ui.segments(a.cut_top(36.0), &items);
        a.cut_top(10.0);
        let mut list = a.cut_top(list_height(st, ui.ctx));
        a.cut_top(10.0);
        if on == Tab::Todo {
            ui.field(list.cut_bottom(36.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
            list.cut_bottom(6.0);
        }
        let rows = rows(st, on);
        if on == Tab::Shelf {
            shelf(ui, list);
        } else if rows == 0 {
            match on {
                Tab::Stash => ui.empty(list, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
                Tab::Shelf => {}
                Tab::Todo => ui.empty(list, g::TODO, tr("All done"), tr("Write down what you must not forget")),
                Tab::Notes if st.notes_denied => {
                    ui.empty(rect(list.x, list.y, list.w, list.h - 40.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
                    let b = rect(list.cx() - 80.0, list.bottom() - 44.0, 160.0, 32.0);
                    ui.button(b, None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
                }
                Tab::Notes => ui.empty(list, g::BELL, tr("No notifications"), tr("Enjoy the quiet")),
            }
        } else {
            let extra = if on == Tab::Todo { 0.0 } else { 34.0 };
            ui.out.body = Some((list, rows as f32 * row_height(on) + extra));
        }
    }
    if h.calendar {
        calendar(ui, a);
    }
}

fn media(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st);
    ui.p.fill_gradient(r, 18.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.07))], true);
    let mut a = r.inset(12.0, 12.0);
    let cover = a.cut_left(92.0);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 13.0, 1.0),
        None => {
            ui.p.fill(cover, 13.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(44.0, 44.0));
        }
    }
    a.cut_left(14.0);
    let mut top = a.cut_top(40.0);
    if t.sources > 1 {
        let b = top.cut_right(30.0);
        ui.icon_button(rect(b.x, b.y, 28.0, 28.0), g::CAST, tr("Another player"), Act::Media(smooth_platform::media::Cmd::Other));
    }
    ui.text(&t.title, rect(top.x, top.y, top.w, 21.0), 14.5, 600, c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(top.x, top.y + 20.0, top.w, 18.0), 12.5, 400, c.dim);
    let mut keys = a.cut_bottom(32.0);
    let now = t.now();
    if t.duration > 0.0 {
        let line = rect(a.x, a.y + 3.0, a.w, 14.0);
        let bar = rect(line.x, line.cy() - 2.0, line.w, 4.0);
        let v = (now / t.duration) as f32;
        ui.p.fill(bar, 2.0, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, tint);
        if t.can_seek {
            ui.p.circle(bar.x + bar.w * v, bar.cy(), 5.0, tint.mix(c.text, 0.3));
            let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            s.role = Role::Slider;
            s.glow = None;
            s.value = v;
        }
        let w = 56.0;
        ui.text(&countdown(now as i64), keys.cut_left(w), 11.5, 400, c.dim);
        ui.right(&countdown(t.duration as i64), keys.cut_right(w), 11.5, 400, c.dim);
    }
    use smooth_platform::media::Cmd;
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
}

pub(super) fn transport_keys(
    ui: &mut Ui,
    keys: Rect,
    playing: bool,
    prev: Option<smooth_platform::media::Cmd>,
    toggle: Option<smooth_platform::media::Cmd>,
    next: Option<smooth_platform::media::Cmd>,
) {
    let c = ui.c;
    let m = keys.center(128.0, 32.0);
    let [p, k, n] = [0.0, 48.0, 96.0].map(|x| rect(m.x + x, m.y, 32.0, 32.0));
    if let Some(cmd) = prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(cmd));
    }
    if let Some(cmd) = toggle {
        ui.p.circle(k.cx(), k.cy(), 16.0, c.text);
        let ink = if c.dark { smooth_core::color::rgb(0x111114) } else { smooth_core::color::Color::WHITE };
        ui.p.icon(if playing { g::PAUSE } else { g::PLAY }, k, 14.0, ink);
        ui.spot(k, if playing { tr("Pause") } else { tr("Play") }, 16.0, Act::Media(cmd));
    }
    if let Some(cmd) = next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(cmd));
    }
}

fn timer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(10.0, 9.0);
    if let Some(t) = &st.timer {
        let left = t.left().as_secs_f32();
        let ring = a.cut_left(34.0);
        ui.p.ring(ring.cx(), ring.cy(), 13.0, 3.2, left / t.total.max(1) as f32, c.accent, c.track);
        a.cut_left(10.0);
        ui.text(&countdown(left.ceil() as i64), a.cut_left(86.0), 20.0, 600, c.text);
        ui.icon_button(a.cut_right(34.0), g::CLOSE, tr("End"), Act::TimerStop);
        a.cut_right(4.0);
        let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(a.cut_right(34.0), gl, l, Act::TimerPause);
        ui.text(if t.focus { tr("Focus: alerts are quiet") } else { tr("Timer") }, a, 12.5, 400, c.dim);
        return;
    }
    let focus = a.cut_right(118.0);
    let m = st.cfg.home.focus_minutes;
    ui.button(focus, Some(g::FOCUS), &format!("{} {m}", tr("Focus")), Kind::Primary, Act::Focus);
    a.cut_right(8.0);
    for n in [15, 5] {
        ui.button(a.cut_right(if n > 9 { 62.0 } else { 55.0 }), None, &format!("{n} min"), Kind::Normal, Act::Timer(n * 60)).label = format!("{} {n} min", tr("Timer"));
        a.cut_right(6.0);
    }
    ui.spot(a, tr("Set a timer"), 10.0, Act::Field(Field::Timer)).role = Role::Field;
    ui.p.icon(g::TIMER, a.cut_left(20.0), 15.0, c.dim);
    a.cut_left(6.0);
    ui.edit(a, Field::Timer, tr("Timer: 1h 30…"), 13.0);
}

fn rows(st: &State, t: Tab) -> usize {
    match t {
        Tab::Stash => st.stash.copied().count(),
        Tab::Shelf => st.stash.shelf().count().div_ceil(COLS),
        Tab::Todo => st.todos.len(),
        Tab::Notes => st.notes.len(),
    }
}
fn row_height(t: Tab) -> f32 {
    match t {
        Tab::Stash => 46.0,
        Tab::Shelf => 90.0,
        Tab::Todo => 36.0,
        Tab::Notes => 62.0,
    }
}
pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        _ => smooth_core::i18n::plural((s / 86400) as u64, "day", "days", ["dzień", "dni", "dni"]),
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = tab(st) else { return };
    let mut a = ui.p.area();
    let h = row_height(t);
    match t {
        Tab::Stash => {
            for i in st.stash.copied() {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let title = super::clips::title(i);
                let sub = if matches!(i.kind, StashKind::Code { .. }) { super::clips::about(i) } else { String::new() };
                let s = ui.spot(hit, &format!("{}: {title}", tr("Copy")), 12.0, Act::StashCopy(i.id));
                s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
                s.take = Some(i.id);
                r.cut_left(6.0);
                super::clips::tile(ui, i, r.cut_left(34.0).center(34.0, 34.0), 9.0);
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::StashDelete(i.id));
                if i.pinned {
                    ui.p.icon(g::PIN, r.cut_right(20.0), 12.0, c.accent);
                }
                ui.right(&ago(st, i.at), r.cut_right(58.0), 11.5, 400, c.faint);
                r.cut_right(8.0);
                if sub.is_empty() {
                    ui.text(&title, r, 13.0, 400, c.text);
                } else {
                    ui.text(&title, rect(r.x, r.y + 5.0, r.w, 20.0), 14.0, 600, c.text);
                    ui.text(&sub, rect(r.x, r.y + 24.0, r.w, 16.0), 11.5, 400, c.dim);
                }
            }
            let [more, clear] = a.center(a.w.min(340.0), 28.0).columns(2, 8.0)[..] else { return };
            ui.button(more, None, tr("Show everything"), Kind::Quiet, Act::Open(What::Clips));
            ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
        }
        Tab::Shelf => shelf_body(ui),
        Tab::Todo => {
            for (i, t) in st.todos.iter().enumerate() {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let s = ui.spot(hit, &t.text, 10.0, Act::TodoDone(i));
                s.role = Role::Toggle(t.done);
                r.cut_left(8.0);
                let b = r.cut_left(20.0).center(18.0, 18.0);
                if t.done {
                    ui.p.fill(b, 6.0, c.accent);
                    ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
                } else {
                    ui.p.stroke(b, 6.0, 1.6, c.faint);
                }
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
                ui.text(&t.text, r, 13.0, 400, if t.done { c.faint } else { c.text });
            }
        }
        Tab::Notes => {
            for n in &st.notes {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                ui.spot(hit, &format!("{}: {}. {}", n.app, n.title, n.body), 12.0, Act::NoteOpen(n.id));
                r.cut_left(8.0);
                ui.sender(n, r.cut_left(34.0).center(32.0, 32.0));
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
                ui.right(&ago(st, n.at), rect(r.right() - 60.0, r.y + 8.0, 56.0, 16.0), 11.5, 400, c.faint);
                ui.text(&n.title, rect(r.x, r.y + 6.0, r.w - 64.0, 20.0), 13.0, 600, c.text);
                let body = if n.body.is_empty() { n.app.clone() } else { n.body.replace('\n', " ") };
                ui.p.text(&body, rect(r.x, r.y + 25.0, r.w, 32.0), smooth_compose::TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
            }
            ui.button(a.center(170.0, 28.0), None, tr("Clear everything"), Kind::Quiet, Act::NotesClear);
        }
    }
}

/// Everything on the shelf, or the place to drop it. The pill and the island show the same one.
pub fn shelf(ui: &mut Ui, list: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.cfg.large_shelf() {
        return large(ui, list);
    }
    let height = shelf_height(st);
    if st.over || height == 0.0 {
        ui.p.fill(list, 16.0, if st.over { c.accent.alpha(0.14) } else { c.well });
        ui.p.stroke(list, 16.0, if st.over { 1.6 } else { 1.0 }, if st.over { c.accent } else { c.line });
    }
    if height > 0.0 {
        ui.out.body = Some((list.inset(3.0, 3.0), height));
    } else if st.over {
        ui.empty(list, g::SHELF, tr("Let go to keep it here"), "");
    } else {
        ui.empty(list, g::SHELF, tr("Drop files here"), tr("Drag them out anytime, click to open or copy"));
    }
}
/// How much room all of it takes; nothing when it is empty.
pub fn shelf_height(st: &State) -> f32 {
    match rows(st, Tab::Shelf) {
        0 => 0.0,
        n => n as f32 * row_height(Tab::Shelf) + 34.0,
    }
}
pub fn shelf_body(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    let all: Vec<&StashItem> = st.stash.shelf().collect();
    if st.cfg.large_shelf() {
        let n = columns(a.w, TILE.0, TILE_GAP);
        for row in all.chunks(n) {
            for (i, r) in row.iter().zip(a.cut_top(TILE.1).columns(n, TILE_GAP)) {
                large_tile(ui, i, r.inset(0.0, 1.0));
            }
        }
        return;
    }
    for row in all.chunks(COLS) {
        for (i, r) in row.iter().zip(a.cut_top(row_height(Tab::Shelf)).columns(COLS, 2.0)) {
            shelved(ui, i, r.inset(1.0, 1.0));
        }
    }
    let files = all.iter().filter(|i| matches!(i.kind, StashKind::Files(_))).count();
    let cells = a.center(a.w.min(340.0), 28.0).columns(if files > 1 { 2 } else { 1 }, 8.0);
    if files > 1 {
        // A click copies them, a drag takes them along.
        ui.button(cells[0], None, tr("Copy or drag all files"), Kind::Quiet, Act::StashCopy(Stash::WHOLE_SHELF)).take = Some(Stash::WHOLE_SHELF);
    }
    if let Some(r) = cells.last() {
        ui.button(r.center(r.w.min(166.0), 28.0), None, tr("Clear the shelf"), Kind::Quiet, Act::ShelfClear);
    }
}

/// How much room all of a large shelf takes in a panel this wide.
pub fn large_height(st: &State, w: f32) -> f32 {
    match st.stash.shelf().count() {
        0 => 240.0,
        n => n.div_ceil(columns(w + 2.0 * TILE_PAD, TILE.0, TILE_GAP)) as f32 * TILE.1 + 14.0 + FOOT,
    }
}
/// The large shelf: previews, and below them what can be done with all of it.
fn large(ui: &mut Ui, mut list: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (n, over) = (st.stash.shelf().count(), st.over);
    let foot = if n > 0 { list.cut_bottom(FOOT) } else { list };
    if n > 0 {
        list.cut_bottom(8.0);
        list = list.inset(-TILE_PAD, 0.0);
    }
    if over || n == 0 {
        ui.p.fill(list, 18.0, if over { c.accent.alpha(0.14) } else { c.well });
        ui.p.stroke(list, 18.0, if over { 2.0 } else { 1.0 }, if over { c.accent } else { c.line });
    }
    if n == 0 {
        let a = list.center(list.w - 40.0, 104.0);
        ui.p.icon(g::SHELF, rect(a.x, a.y, a.w, 44.0), 38.0, if over { c.accent } else { c.faint });
        ui.center(if over { tr("Let go to keep it here") } else { tr("Drop files here") }, rect(a.x, a.y + 54.0, a.w, 24.0), 16.0, 600, c.text);
        ui.center(if over { "" } else { tr("Drag them out anytime, click to open or copy") }, rect(a.x, a.y + 80.0, a.w, 20.0), 12.5, 400, c.dim);
        return;
    }
    ui.out.body = Some((list.inset(0.0, 3.0), n.div_ceil(columns(list.w, TILE.0, TILE_GAP)) as f32 * TILE.1));
    if over {
        let foot = foot.inset(-TILE_PAD, 0.0);
        ui.p.fill(foot, 14.0, c.accent);
        return ui.center(tr("Let go to keep it here"), foot, 13.0, 600, c.on_accent);
    }
    let files = st.stash.shelf().filter(|i| matches!(i.kind, StashKind::Files(_))).count();
    let mut foot = foot;
    if files > 1 {
        // A click copies them, a drag takes them along.
        let all = tr("Copy or drag all files");
        let w = (ui.p.measure(all, 13.0, 600) + 36.0).max(foot.w / 2.0);
        ui.button(foot.cut_left(w), None, all, Kind::Normal, Act::StashCopy(Stash::WHOLE_SHELF)).take = Some(Stash::WHOLE_SHELF);
    }
    ui.button(foot, None, tr("Clear the shelf"), Kind::Quiet, Act::ShelfClear);
}
fn large_tile(ui: &mut Ui, i: &StashItem, r: Rect) {
    let c = ui.c;
    let title = spot(ui, i, r, 16.0);
    // The words themselves are in the picture already.
    let name = match super::clips::about(i) {
        _ if !matches!(i.kind, StashKind::Text(_)) || i.link().is_some() || i.color().is_some() => title,
        a if a.is_empty() => tr("Text").into(),
        a => a,
    };
    let (w, two) = (r.w - 14.0, 33.0);
    let h = ui.p.height(&name, 12.0, 400, w);
    if let Some(s) = ui.out.spots.last_mut().filter(|_| h > two) {
        s.tip = Some(name.clone());
    }
    let a = rect(r.x + TILE_PAD, r.y + TILE_PAD, r.w - 2.0 * TILE_PAD, 88.0);
    let x = rect(a.right() - 25.0, a.y + 3.0, 22.0, 22.0);
    ui.spot(x, tr("Take off the shelf"), 11.0, Act::StashDelete(i.id));
    // Out of sight there is nothing to load either.
    if !ui.p.sees(r) {
        return;
    }
    super::clips::preview(ui, i, a, 11.0);
    // On a picture it needs a ground of its own.
    let on = i.face().is_some_and(|p| ui.st.icon(&format!("preview:{p}")).is_some());
    if on {
        ui.p.fill(x, 11.0, Color::BLACK.alpha(0.5));
    }
    ui.p.icon(g::CLOSE, x, 9.0, if on { Color::WHITE } else { c.dim });
    ui.p.text(&name, rect(r.x + 7.0, a.bottom() + 7.0, w, h.min(two)), smooth_compose::TextStyle { size: 12.0, weight: 400, align: Align::Center, color: c.text, wrap: true });
}

/// One thing on the shelf: its picture and its name.
fn shelved(ui: &mut Ui, i: &StashItem, r: Rect) {
    let title = spot(ui, i, r, 13.0);
    super::clips::tile(ui, i, rect(r.cx() - 24.0, r.y + 9.0, 48.0, 48.0), 11.0);
    ui.center(&title, rect(r.x + 6.0, r.bottom() - 26.0, r.w - 12.0, 18.0), 11.5, 400, ui.c.text);
    ui.p.icon(g::CLOSE, rect(r.right() - 23.0, r.y + 3.0, 20.0, 20.0), 9.0, ui.c.faint);
    ui.spot(rect(r.right() - 23.0, r.y + 3.0, 20.0, 20.0), tr("Take off the shelf"), 10.0, Act::StashDelete(i.id));
}
/// Makes a place on the shelf behave: open or copy, menu, drag. Returns its name.
fn spot(ui: &mut Ui, i: &StashItem, r: Rect, radius: f32) -> String {
    let title = super::clips::title(i);
    let (what, act) = match &i.kind {
        StashKind::Files(_) => (tr("Open"), Act::ShelfOpen(i.id)),
        _ => (tr("Copy"), Act::StashCopy(i.id)),
    };
    let s = ui.spot(r, &format!("{what}: {title}"), radius, act);
    s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
    s.take = Some(i.id);
    title
}

fn calendar(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let monday = st.cfg.general.week_starts_monday;
    let today = st.today();
    let mut head = a.cut_top(34.0);
    let step = |n: i64| Act::Day(if st.month { st.day.add_months(n as i32) } else { st.day.add(n * 7) });
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Later"), step(1));
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Earlier"), step(-1));
    if st.day != today {
        ui.button(head.cut_right(68.0).inset(2.0, 3.0), None, tr("Today"), Kind::Normal, Act::Day(today));
    }
    let title = format!("{} {}", month(st.day.m), st.day.y);
    let w = ui.p.measure(&title, 14.0, 600) + 34.0;
    let mut t = head.cut_left(w);
    ui.spot(t.inset(-4.0, 3.0), tr("Whole month"), 9.0, Act::Month).role = Role::Toggle(st.month);
    ui.p.icon(g::DOWN, t.cut_right(20.0), 10.0, c.dim);
    ui.text(&title, t, 14.0, 600, c.text);

    let first = if st.month { smooth_core::date::Date::new(st.day.y, st.day.m, 1) } else { st.day }.week_start(monday);
    let names = a.cut_top(22.0).columns(7, 4.0);
    for (i, r) in names.into_iter().enumerate() {
        ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 11.5, 400, c.faint);
    }
    for week in 0..weeks(st) {
        for (i, r) in a.cut_top(40.0).inset(0.0, 1.0).columns(7, 4.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let on = d == st.day;
            let q = r.center(36.0, 36.0);
            if on {
                ui.p.fill(q, 12.0, c.accent);
            } else if d == today {
                ui.p.stroke(q, 12.0, 1.5, c.accent);
            }
            let col = if on {
                c.on_accent
            } else if st.month && d.m != st.day.m {
                c.faint
            } else {
                c.text
            };
            ui.center(&d.d.to_string(), rect(q.x, q.y - 1.0, q.w, q.h - 4.0), 13.5, 600, col);
            for k in 0..st.agenda(d).len().min(3) {
                let n = st.agenda(d).len().min(3) as f32;
                ui.p.circle(q.cx() + (k as f32 - (n - 1.0) / 2.0) * 5.0, q.bottom() - 6.5, 1.7, if on { c.on_accent } else { c.accent });
            }
            ui.spot(q, &long_date(d), 12.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
    a.cut_top(8.0);
    let list = st.agenda(st.day);
    if list.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.dim);
    }
    for (i, (start, end, title, place, own)) in list.iter().take(4).enumerate() {
        let mut r = a.cut_top(40.0).inset(0.0, 2.0);
        ui.p.fill(r, 11.0, c.card);
        let all_day = end - start >= 86400 || minutes(*start) == 0 && (own.is_some() || end > start && minutes(*end) == 0);
        let past = if all_day { st.day < today } else { *end.max(start) < st.now };
        ui.p.fill(rect(r.x + 7.0, r.y + 8.0, 3.0, r.h - 16.0), 1.5, if past { c.faint } else { c.accent });
        r.cut_left(18.0);
        let when = if all_day { tr("All day").to_string() } else { clock(minutes(*start), st.h24()) };
        ui.text(&when, r.cut_left(62.0), 12.5, 600, c.dim);
        if let Some(k) = own {
            ui.icon_button(r.cut_right(32.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::EventDelete(*k));
        }
        if i == 3 && list.len() > 4 {
            ui.right(&format!("+{}", list.len() - 4), r.cut_right(34.0).inset(6.0, 0.0), 12.0, 600, c.dim);
        }
        let w = ui.p.measure(title, 13.0, 400).min(r.w);
        ui.text(title, r, 13.0, 400, if past { c.dim } else { c.text });
        if !place.is_empty() && r.w - w > 60.0 {
            ui.text(place, rect(r.x + w + 10.0, r.y, r.w - w - 18.0, r.h), 12.0, 400, c.faint);
        }
    }
    a.cut_top(8.0);
    let hint = if st.day == today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
    ui.field(a.cut_top(40.0), Field::Agenda, hint, Some(g::ADD), 13.0);
}
