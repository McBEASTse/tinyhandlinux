use std::time::{Duration, Instant};

use gtk::{gdk, gsk, prelude::*};

type Point = (f64, f64);
const FADE: f64 = 0.35;

#[derive(Debug, PartialEq, Eq)]
pub enum Release {
    Tap,
    Stroke,
    Cancelled,
}

#[derive(Default)]
pub struct Ink {
    live: Option<Stroke>,
    done: Vec<(gsk::StrokeNode, Instant)>,
    pub fading: bool,
}

struct Stroke {
    points: Vec<Point>,
    arrow: bool,
    width: f32,
    color: gdk::RGBA,
}

impl Stroke {
    fn node(&self) -> Option<gsk::StrokeNode> {
        stroke(&self.points, self.arrow, self.width, &self.color)
    }
}

impl Ink {
    pub fn is_held(&self) -> bool {
        self.live.is_some()
    }

    pub fn begin(&mut self, start: Point, width: f32, color: gdk::RGBA) {
        self.live = Some(Stroke {
            points: vec![start],
            arrow: false,
            width,
            color,
        });
    }

    pub fn extend(&mut self, at: Point, arrow: bool) -> bool {
        let Some(stroke) = &mut self.live else {
            return false;
        };
        let last = stroke.points[stroke.points.len() - 1];
        let threshold = if stroke.points.len() == 1 { 5.0 } else { 1.5 };
        let moved = (at.0 - last.0).hypot(at.1 - last.1) >= threshold;
        if moved {
            // Bound the live path cost during unusually long drags.
            if stroke.points.len() == 2048 {
                stroke.points = stroke.points.iter().step_by(2).copied().collect();
            }
            stroke.points.push(at);
        }
        let changed = moved || stroke.arrow != arrow;
        stroke.arrow = arrow;
        changed && stroke.points.len() > 1
    }

    pub fn finish(&mut self) -> Release {
        let Some(stroke) = self.live.take() else {
            return Release::Cancelled;
        };
        if stroke.points.len() == 1 {
            return Release::Tap;
        }
        let Some(node) = stroke.node() else {
            return Release::Cancelled;
        };
        // shortcut: keep at most 128 strokes until a persistent annotation canvas is needed.
        if self.done.len() == 128 {
            self.done.remove(0);
        }
        self.done.push((node, Instant::now()));
        Release::Stroke
    }

    pub fn cancel(&mut self) {
        self.live = None;
    }

    pub fn clear(&mut self) {
        self.cancel();
        self.done.clear();
    }

    pub fn tick(&mut self, delay: Duration) -> bool {
        self.done
            .retain(|(_, at)| opacity(at.elapsed(), delay) > 0.0);
        self.fading = self.done.iter().any(|(_, at)| at.elapsed() >= delay);
        self.fading
    }

    pub fn snapshot(&self, snapshot: &gtk::Snapshot, delay: Duration) {
        for (node, at) in &self.done {
            let alpha = opacity(at.elapsed(), delay);
            if alpha >= 1.0 {
                snapshot.append_node(node);
            } else if alpha > 0.0 {
                snapshot.append_node(gsk::OpacityNode::new(node, alpha));
            }
        }
        if let Some(node) = self.live.as_ref().and_then(Stroke::node) {
            snapshot.append_node(node);
        }
    }
}

fn opacity(age: Duration, delay: Duration) -> f32 {
    if delay.is_zero() {
        1.0
    } else {
        (1.0 - age.saturating_sub(delay).as_secs_f64() / FADE).max(0.0) as f32
    }
}

fn stroke(points: &[Point], arrow: bool, width: f32, color: &gdk::RGBA) -> Option<gsk::StrokeNode> {
    let [(x, y), rest @ ..] = points else {
        return None;
    };
    let &(end_x, end_y) = rest.last()?;
    let path = gsk::PathBuilder::new();
    path.move_to(*x as f32, *y as f32);
    for &(x, y) in rest {
        path.line_to(x as f32, y as f32);
    }
    if arrow {
        let &(x, y) = points
            .iter()
            .rev()
            .skip(1)
            .find(|&&(x, y)| (end_x - x).hypot(end_y - y) >= 9.0)
            .unwrap_or(&points[points.len() - 2]);
        let angle = (end_y - y).atan2(end_x - x);
        let size = f64::from(width * 3.2).max(14.0);
        for offset in [-0.45, 0.45] {
            let (sin, cos) = (angle + offset).sin_cos();
            path.move_to((end_x - cos * size) as f32, (end_y - sin * size) as f32);
            path.line_to(end_x as f32, end_y as f32);
        }
    }
    let path = path.to_path();
    let stroke = gsk::Stroke::new(width);
    stroke.set_line_cap(gsk::LineCap::Round);
    stroke.set_line_join(gsk::LineJoin::Round);
    let bounds = path.stroke_bounds(&stroke)?;
    let fill = gsk::ColorNode::new(color, &bounds);
    Some(gsk::StrokeNode::new(fill, &path, &stroke))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_do_not_draw_and_fade_starts_after_delay() {
        let mut ink = Ink::default();
        ink.begin((0.0, 0.0), 5.0, gdk::RGBA::WHITE);
        assert!(ink.is_held());
        assert!(!ink.extend((2.0, 0.0), false));
        assert_eq!(ink.finish(), Release::Tap);
        assert!(!ink.is_held());
        ink.begin((0.0, 0.0), 5.0, gdk::RGBA::WHITE);
        assert!(ink.extend((20.0, 20.0), true));
        assert!(ink.is_held());
        assert_eq!(ink.finish(), Release::Stroke);
        assert!(!ink.is_held());
        ink.begin((0.0, 0.0), 5.0, gdk::RGBA::WHITE);
        ink.cancel();
        assert_eq!(ink.finish(), Release::Cancelled);
        let delay = Duration::from_secs(3);
        assert_eq!(opacity(delay, delay), 1.0);
        assert_eq!(opacity(Duration::from_secs(4), delay), 0.0);
        assert_eq!(opacity(Duration::from_secs(4), Duration::ZERO), 1.0);
    }
}
