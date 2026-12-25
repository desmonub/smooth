//! Where the islands go: side by side, the whole row in the middle of the screen.

use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x -= gap + p.w;
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// Columns and rows for `n` things in a compact block, no wider than `most`, with rows as even as they get.
pub fn block(n: usize, most: usize) -> (usize, usize) {
    let rows = n.div_ceil(most).max(1);
    (n.div_ceil(rows).max(1), rows)
}

/// The mark at the edge of a scrolled list: how far down it is and how tall. It is as much of the
/// `view` as the view is of the `total`, but never too small to take hold of.
pub fn scroll_mark(view: f32, total: f32, scroll: f32) -> (f32, f32) {
    let h = (view * view / total.max(1.0)).max(24.0).min(view);
    let limit = (total - view).max(1.0);
    ((view - h) * (scroll / limit).clamp(0.0, 1.0), h)
}
/// How far the list is scrolled when the mark has been dragged to `y`.
pub fn scroll_at(view: f32, total: f32, y: f32) -> f32 {
    let (_, h) = scroll_mark(view, total, 0.0);
    (y / (view - h).max(1.0)).clamp(0.0, 1.0) * (total - view).max(0.0)
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Which of these widths something on the bar may have, given from the widest to the narrowest: the
/// first that fits into the room the others leave, or the narrowest.
pub fn widest(widths: &[f32], room: f32) -> usize {
    widths.iter().position(|w| *w <= room).unwrap_or(widths.len().saturating_sub(1))
}

/// How many columns of at least `least` stand next to each other.
pub fn columns(w: f32, least: f32, gap: f32) -> usize {
    (((w + gap) / (least + gap)).floor() as usize).max(1)
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn a_dragged_mark_and_its_list_agree() {
        for (view, total) in [(480.0, 960.0), (480.0, 40_000.0), (100.0, 101.0)] {
            assert_eq!(scroll_mark(view, total, 0.0).0, 0.0);
            let (y, h) = scroll_mark(view, total, total - view);
            assert!((y + h - view).abs() < 1e-3 && h >= 24.0, "the last row and the bottom of the track");
            for part in [0.0, 0.3, 1.0] {
                let scroll = (total - view) * part;
                assert!((scroll_at(view, total, scroll_mark(view, total, scroll).0) - scroll).abs() < 0.05);
            }
            // The pointer may go on past both ends.
            assert_eq!((scroll_at(view, total, -500.0), scroll_at(view, total, 9000.0)), (0.0, total - view));
        }
        assert_eq!(scroll_at(480.0, 300.0, 50.0), 0.0, "nothing to scroll");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn a_block_leaves_no_ragged_end() {
        assert_eq!([0, 1, 5, 6, 7, 10, 11, 23].map(|n| block(n, 5)), [(1, 1), (1, 1), (5, 1), (3, 2), (4, 2), (5, 2), (4, 3), (5, 5)]);
    }
    #[test]
    fn what_can_be_narrower_takes_what_fits() {
        let w = [150.0, 120.0, 90.0, 50.0];
        assert_eq!([200.0, 150.0, 149.0, 90.0, 50.0, 10.0, -300.0].map(|room| widest(&w, room)), [0, 0, 1, 2, 3, 3, 3]);
        assert_eq!((widest(&[50.0], 0.0), widest(&[], 100.0)), (0, 0));
    }
    #[test]
    fn a_grid_fills_its_width() {
        assert_eq!([598.0, 552.0, 551.0, 414.0, 100.0, 0.0].map(|w| columns(w, 132.0, 8.0)), [4, 4, 3, 3, 1, 1]);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
}
