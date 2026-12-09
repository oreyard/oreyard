//! A small chart of readings over the last minutes, newest at the right edge: one line per
//! series, filled underneath, with breaks where there was no reading.

use gpui::{
    Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Window, canvas, fill, point, prelude::*,
    px, size,
};

pub struct Line {
    /// Oldest first; `None` where there's nothing to draw (the server wasn't running).
    pub values: Vec<Option<f32>>,
    pub color: Hsla,
    /// The colour under the line.
    pub fill: Hsla,
}

/// `max`: the value at the top. `slots`: how many readings fit across. The chart fills the
/// box it's put in; lines are drawn in order, so the last is on top.
pub fn chart(lines: Vec<Line>, max: f32, slots: usize, grid: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(&lines, max, slots, grid, bounds, window),
    )
    .size_full()
}

fn paint(
    lines: &[Line],
    max: f32,
    slots: usize,
    grid: Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let (left, top) = (bounds.origin.x, bounds.origin.y);
    let (width, height) = (bounds.size.width, bounds.size.height);
    let bottom = top + height;
    // Lines across at a quarter, half and three quarters.
    for quarter in 1..4 {
        let at = top + height * (quarter as f32 / 4.);
        window.paint_quad(fill(
            Bounds::new(point(left, at), size(width, px(1.))),
            grid,
        ));
    }
    let step = width / (slots.max(2) - 1) as f32;
    for line in lines {
        let shown = line.values.len().min(slots);
        let first_slot = slots - shown;
        let mut run: Vec<Point<Pixels>> = Vec::new();
        for (index, value) in line.values[line.values.len() - shown..].iter().enumerate() {
            match value {
                Some(value) => {
                    let x = left + step * (first_slot + index) as f32;
                    let y = bottom - height * (value / max.max(f32::EPSILON)).clamp(0., 1.);
                    run.push(point(x, y));
                }
                None => {
                    draw_run(&run, line, bottom, window);
                    run.clear();
                }
            }
        }
        draw_run(&run, line, bottom, window);
    }
}

/// One unbroken stretch of a line, and the colour under it.
fn draw_run(run: &[Point<Pixels>], line: &Line, bottom: Pixels, window: &mut Window) {
    let (Some(first), Some(last)) = (run.first(), run.last()) else {
        return;
    };
    if run.len() < 2 {
        return;
    }
    let mut area = PathBuilder::fill();
    area.move_to(point(first.x, bottom));
    for &corner in run {
        area.line_to(corner);
    }
    area.line_to(point(last.x, bottom));
    area.close();
    if let Ok(path) = area.build() {
        window.paint_path(path, line.fill);
    }
    let mut stroke = PathBuilder::stroke(px(1.5));
    stroke.move_to(*first);
    for &corner in &run[1..] {
        stroke.line_to(corner);
    }
    if let Ok(path) = stroke.build() {
        window.paint_path(path, line.color);
    }
}
