//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island, Tray};
use smooth_core::layout::{fit_apps, grow, row, widest, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps` and `ctx.tray`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let icons = crate::views::quick::tray(st).len();
    // The background icons start as an arrow, so they give way before anything else has to.
    ctx.tray = 0;
    let mut items: Vec<_> = order.iter().filter(|i| **i != Island::Tray || icons > 0).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    // A large shelf is only as wide as all the apps leave it.
    if let Some(k) = items.iter().position(|i| i.kind == Island::Shelf) {
        let others: f32 = items.iter().filter(|i| !matches!(i.kind, Island::Apps | Island::Shelf)).map(|i| i.w + GAP).sum();
        let widths = bar::shelf_widths(st, sh);
        items[k].w = widths[widest(&widths, ctx.w - MARGIN * 2.0 - others - GAP - 10.0 - bar::SLOT * (n + 1) as f32)];
    }
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    if st.cfg.tray() != Tray::Quick {
        let free = ctx.w - MARGIN * 2.0 + GAP - items.iter().map(|i| i.w + GAP).sum::<f32>();
        if let Some(i) = items.iter_mut().find(|i| i.kind == Island::Tray) {
            ctx.tray = fit_apps(icons, bar::TRAY_SLOT, bar::TRAY_END * 2.0, i.w + free).min(crate::views::quick::outside(st));
            i.w = bar::size(st, sh, *ctx, Island::Tray).0;
        }
    }
    let mut placed = row(&items, ctx.w, GAP);
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let inset = MARGIN + bar::pill_height(st) + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        (Ctx { apps: 0, tray: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        // However many are pinned, everything else keeps its place on the bar.
        let many = islands(&st, &sh, &mut ctx, None);
        assert!(ctx.tray > 4 && many.len() == shown.len() && many.iter().all(|(_, r)| r.x >= MARGIN && r.right() <= ctx.w - MARGIN + 1.0));
        // All of them on the bar anyway: those that are pinned come first there, in their order.
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(crate::views::quick::tray_row(&st)[28..], [29, 0]);
        st.cfg.put_tray(Tray::Bar);
        islands(&st, &sh, &mut ctx, None);
        assert_eq!((crate::views::quick::outside(&st), crate::views::quick::tray_row(&st)[..2].to_vec()), (30, vec![1, 2]));
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn a_large_shelf_gives_way_first() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = vec![Island::Memory, Island::Status, Island::Pill, Island::Apps, Island::Batteries, Island::Shelf];
        st.tasks = (0..7).map(|i| smooth_core::tasks::Task { id: i.to_string(), windows: vec![], pinned: true }).collect();
        for i in 0..5 {
            st.stash.shelve(smooth_core::stash::StashKind::Files(vec![i.to_string()]), 0);
        }
        let on = |st: &State, w: f32| {
            let mut ctx = screen(w, 768.0).0;
            let v = islands(st, &sh, &mut ctx, None);
            (v.iter().find(|i| i.0 == Island::Shelf).map(|i| i.1.w), v.iter().map(|i| i.0).filter(|i| *i != Island::Shelf).collect::<Vec<_>>(), ctx.apps)
        };
        for over in [false, true] {
            st.over = over;
            st.cfg.home.shelf_size = Default::default();
            let small = on(&st, 1920.0).0.unwrap();
            let before: Vec<_> = (900..1920).step_by(8).map(|w| (w as f32, on(&st, w as f32))).collect();
            st.cfg.home.shelf_size = smooth_core::config::ShelfSize::Large;
            assert!(on(&st, 1920.0).0.unwrap() > small + 60.0);
            for (w, b) in before {
                let l = on(&st, w);
                assert_eq!((&l.1, l.2), (&b.1, b.2), "the others are what they were on {w}");
                assert!(l.2 == 7 || l.0.is_none_or(|w| w == small), "no app is put away for it on {w}");
            }
        }
    }
    #[test]
    fn a_large_shelf_stays_on_the_screen() {
        use crate::state::{Tab, What};
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1280.0, 600.0), (600.0, 1024.0)] {
            let (ctx, mut st) = screen(w, h);
            st.cfg.home.shelf_size = smooth_core::config::ShelfSize::Large;
            st.tab = Tab::Shelf;
            for i in 0..60 {
                let (panel, pill) = (crate::views::size(&st, &sh, ctx, &What::Widget(Island::Shelf)), crate::views::size(&st, &sh, ctx, &What::Home));
                assert!(panel.0 <= w - 24.0 && panel.1 <= h - 90.0 && pill.1 <= h - 24.0, "{panel:?} {pill:?} with {i} on {w}x{h}");
                st.stash.shelve(smooth_core::stash::StashKind::Files(vec![i.to_string()]), 0);
            }
        }
    }
    #[test]
    fn background_icons_shrink_before_anything_else_gives_way() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = vec![Island::Status, Island::Pill, Island::Apps, Island::Memory, Island::Batteries, Island::Shelf];
        let app = |i: usize| smooth_core::tasks::Task { id: i.to_string(), windows: vec![], pinned: true };
        st.tasks = (0..8).map(app).collect();
        let place = |st: &State, w: f32| {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(st, &sh, &mut ctx, None);
            assert!(v.iter().all(|(i, r)| r.x >= MARGIN && r.right() <= w - MARGIN + 1.0 || i.fixed()), "{v:?} on {w}");
            (ctx, v)
        };
        st.cfg.put_tray(Tray::Bar);
        assert!(place(&st, 1920.0).1.iter().all(|i| i.0 != Island::Tray), "no icons, no island");
        st.tray = vec![smooth_platform::tray::Icon::made_up("", smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![0; 4] }); 10];
        let mut seen = std::collections::BTreeSet::new();
        for w in (900..2000).step_by(3).map(|w| w as f32) {
            // Behind the arrow it is the same small thing, however many there are.
            st.cfg.put_tray(Tray::Arrow);
            let (least, arrow) = place(&st, w);
            assert!(least.tray == 0 && arrow.iter().all(|(i, r)| *i != Island::Tray || r.w == bar::H));
            // On the bar they only take what everything else leaves over.
            st.cfg.put_tray(Tray::Bar);
            let (ctx, v) = place(&st, w);
            assert_eq!((ctx.apps, v.iter().map(|i| i.0).collect::<Vec<_>>()), (least.apps, arrow.iter().map(|i| i.0).collect()), "on {w}");
            seen.insert(ctx.tray);
        }
        // Never nine: the arrow does not stand for a single icon that would fit in its place.
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7, 8, 10]);
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
