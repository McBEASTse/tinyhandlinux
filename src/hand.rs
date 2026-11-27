use std::cell::OnceCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::ObjectSubclassIsExt};

use crate::config::PointerSide;
use crate::{Pointer, RELEASE_DURATION};

fn press_amount(held: bool, released_ago: Option<Duration>) -> f64 {
    if held {
        1.0
    } else {
        released_ago.map_or(0.0, |age| {
            1.0 - age.div_duration_f64(RELEASE_DURATION).min(1.0)
        })
    }
}

struct Style {
    id: &'static str,
    title: &'static str,
    color: &'static str,
    left: f64,
    top: f64,
    wrist: f64,
    rod_left: f64,
    tip_x: f64,
    tip_y: f64,
    rod_x: f64,
    hand: &'static [u8],
    rod: &'static [u8],
}

macro_rules! style {
    ($id:literal, $title:expr, $color:expr, $left:expr, $top:expr, $wrist:expr, $rod_left:expr,
     $tip_x:expr, $tip_y:expr, $rod_x:expr) => {
        Style {
            id: $id,
            title: $title,
            color: $color,
            left: $left,
            top: $top,
            wrist: $wrist,
            rod_left: $rod_left,
            tip_x: $tip_x,
            tip_y: $tip_y,
            rod_x: $rod_x,
            hand: include_bytes!(concat!($id, "_hand.png")),
            rod: include_bytes!(concat!($id, "_rod.png")),
        }
    };
}

static STYLES: &[Style] = include!("../assets/styles/catalog.in");

pub fn style_ids() -> impl Iterator<Item = &'static str> {
    STYLES.iter().map(|style| style.id).chain(["laser"])
}

pub fn titles() -> impl Iterator<Item = &'static str> {
    STYLES.iter().map(|style| style.title).chain(["Laser dot"])
}

pub fn adjacent_hand(id: &str, step: isize) -> &'static str {
    let count = STYLES.len() as isize;
    let index = STYLES
        .iter()
        .position(|style| style.id == id)
        .map_or(if step < 0 { 0 } else { -1 }, |i| i as isize);
    STYLES[(index + step).rem_euclid(count) as usize].id
}

glib::wrapper! {
    pub struct Hand(ObjectSubclass<imp::Hand>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Hand {
    pub(super) fn new(pointer: Rc<Pointer>) -> Self {
        let widget: Self = glib::Object::new();
        assert!(widget.imp().state.set(pointer).is_ok());
        widget
    }
}

mod imp {
    use gtk::{
        gdk, glib, graphene, gsk,
        prelude::{SnapshotExt, WidgetExt},
        subclass::prelude::*,
    };

    use super::{OnceCell, Pointer, Rc, press_amount};

    #[derive(Default)]
    pub struct Hand {
        pub(super) state: OnceCell<Rc<Pointer>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Hand {
        const NAME: &'static str = "TinyHandSprites";
        type Type = super::Hand;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Hand {}

    impl WidgetImpl for Hand {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(pointer) = self.state.get() else {
                return;
            };
            let ink = pointer.ink.borrow();
            ink.snapshot(snapshot, pointer.fade);
            let Some(cursor) = pointer.cursor.get() else {
                // Wayland needs an initial buffer before it can deliver pointer events.
                snapshot.append_node(gsk::ColorNode::new(
                    &gdk::RGBA::new(0.0, 0.0, 0.0, 0.0),
                    &graphene::Rect::new(0.0, 0.0, 1.0, 1.0),
                ));
                return;
            };
            let press = press_amount(
                ink.is_held(),
                pointer.released_at.get().map(|released| released.elapsed()),
            );
            let widget = self.obj();
            pointer.visual.borrow().snapshot(
                snapshot,
                (widget.width(), widget.height()),
                cursor,
                press,
                pointer.config.pointer_size,
                pointer.side.get(),
            );
        }
    }
}

struct Sprites {
    style: &'static Style,
    hand: gdk::Texture,
    rod: gdk::Texture,
}

impl Sprites {
    fn load(style: &'static Style) -> Result<Self, glib::Error> {
        Ok(Self {
            style,
            hand: gdk::Texture::from_bytes(&glib::Bytes::from_static(style.hand))?,
            rod: gdk::Texture::from_bytes(&glib::Bytes::from_static(style.rod))?,
        })
    }

    fn nodes(
        &self,
        (width, height): (i32, i32),
        cursor: (f64, f64),
        press: f64,
        size: f64,
        side: PointerSide,
    ) -> [gsk::TransformNode; 2] {
        let style = self.style;
        let width = f64::from(width);
        let mut transform = gsk::Transform::new()
            .translate(&graphene::Point::new(cursor.0 as f32, cursor.1 as f32));
        let aim = if side == PointerSide::Left {
            transform = transform.scale(-1.0, 1.0);
            (width - cursor.0, cursor.1)
        } else {
            cursor
        };
        let pose = style.pose(width, f64::from(height), aim, press, size);
        let transform = transform.rotate(pose.angle.to_degrees() as f32);
        let node = |texture: &gdk::Texture, left, top, height: f64| {
            let bounds = graphene::Rect::new(
                ((left - style.tip_x) * pose.scale) as f32,
                ((top - style.tip_y) * pose.scale) as f32,
                (f64::from(texture.width()) * pose.scale) as f32,
                height as f32,
            );
            gsk::TransformNode::new(gsk::TextureNode::new(texture, &bounds), Some(&transform))
        };
        // Keep separate bounds so GTK can track damage for the hand and rod independently.
        [
            node(
                &self.hand,
                style.left,
                style.top,
                f64::from(self.hand.height()) * pose.scale,
            ),
            node(&self.rod, style.rod_left, style.wrist, pose.rod_len),
        ]
    }
}

pub struct Visual(Option<Sprites>);

impl Visual {
    pub fn load(id: &str) -> Result<Self, Box<dyn std::error::Error>> {
        if id == "laser" {
            return Ok(Self(None));
        }
        let style = STYLES
            .iter()
            .find(|s| s.id == id)
            .ok_or("unknown hand style")?;
        Ok(Self(Some(Sprites::load(style)?)))
    }

    pub fn id(&self) -> &'static str {
        self.0.as_ref().map_or("laser", |s| s.style.id)
    }

    pub fn color(&self) -> &'static str {
        self.0.as_ref().map_or("#FF3B30", |s| s.style.color)
    }

    fn snapshot(
        &self,
        snapshot: &gtk::Snapshot,
        dimensions: (i32, i32),
        cursor: (f64, f64),
        press: f64,
        size: f64,
        side: PointerSide,
    ) {
        if let Some(sprites) = &self.0 {
            for node in sprites.nodes(dimensions, cursor, press, size, side) {
                snapshot.append_node(node);
            }
        } else {
            let r = (f64::from(dimensions.1) * 0.0038 * size / 0.13).max(4.0) as f32
                * (1.0 + 0.2 * press as f32);
            let center = graphene::Point::new(cursor.0 as f32, cursor.1 as f32);
            snapshot.append_radial_gradient(
                &graphene::Rect::new(center.x() - 3.0 * r, center.y() - 3.0 * r, 6.0 * r, 6.0 * r),
                &center,
                3.0 * r,
                3.0 * r,
                0.0,
                1.0,
                &[
                    gsk::ColorStop::new(0.0, gdk::RGBA::new(1.0, 0.86, 0.82, 1.0)),
                    gsk::ColorStop::new(0.33, gdk::RGBA::new(1.0, 0.23, 0.19, 0.96)),
                    gsk::ColorStop::new(1.0, gdk::RGBA::new(1.0, 0.23, 0.19, 0.0)),
                ],
            );
        }
    }
}

struct Pose {
    scale: f64,
    rod_len: f64,
    angle: f64,
}

impl Style {
    fn pose(&self, width: f64, height: f64, (x, y): (f64, f64), press: f64, size: f64) -> Pose {
        let grip_x = (x + 0.30 * width).clamp(0.15 * width, 1.05 * width);
        let (dx, dy) = (grip_x - x, 1.12 * height - y);
        let hand_height = self.wrist - self.tip_y;
        let scale = size * height * (1.0 - 0.06 * press) / hand_height;
        let offset = (self.rod_x - self.tip_x) * scale;
        let reach = (dx * dx + dy * dy - offset * offset).max(0.0).sqrt();
        let rod_len = (reach - hand_height * scale).max(0.05 * height);
        let angle = dy.atan2(dx) - (hand_height * scale + rod_len).atan2(offset);
        Pose {
            scale,
            rod_len,
            angle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::cairo::{Context, Format, ImageSurface};

    #[test]
    fn every_bundled_style_has_valid_crops() {
        for style in STYLES {
            let sprites = Sprites::load(style).unwrap_or_else(|err| panic!("{}: {err}", style.id));
            assert_eq!(style.top + f64::from(sprites.hand.height()), style.wrist);
            assert!(
                (style.left..style.left + f64::from(sprites.hand.width())).contains(&style.tip_x)
            );
            assert!(
                (style.rod_left..style.rod_left + f64::from(sprites.rod.width()))
                    .contains(&style.rod_x)
            );
            assert!(style.tip_y < style.wrist);
        }
    }

    #[test]
    fn hand_points_at_cursor_across_screen() {
        let style = &STYLES[0];
        for cursor in [(0.0, 0.0), (960.0, 540.0), (1920.0, 1080.0)] {
            let pose = style.pose(1920.0, 1080.0, cursor, 0.0, 0.13);
            let (sin, cos) = pose.angle.sin_cos();
            let along = (style.wrist - style.tip_y) * pose.scale + pose.rod_len;
            let offset = (style.rod_x - style.tip_x) * pose.scale;
            let (rod_x, rod_y) = (offset * cos - along * sin, offset * sin + along * cos);
            let (x, y) = cursor;
            let (dx, dy) = ((x + 576.0).clamp(288.0, 2016.0) - x, 1209.6 - y);
            assert!((rod_x * dy - rod_y * dx).abs() < 1e-8);
            assert!(rod_y > 0.0 && pose.rod_len >= 54.0);
        }
    }

    #[test]
    fn wheel_wraps_hands_and_leaves_laser_in_either_direction() {
        let first = STYLES[0].id;
        let last = STYLES.last().unwrap().id;
        assert_eq!(adjacent_hand(first, -1), last);
        assert_eq!(adjacent_hand(last, 1), first);
        assert_eq!(adjacent_hand("laser", -1), last);
        assert_eq!(adjacent_hand("laser", 1), first);
    }

    #[test]
    fn left_side_mirrors_the_rod_and_hand_about_the_cursor() {
        let sprites = Sprites::load(&STYLES[0]).unwrap();
        let right = sprites.nodes((800, 600), (300.0, 200.0), 0.0, 0.13, PointerSide::Right);
        let left = sprites.nodes((800, 600), (500.0, 200.0), 0.0, 0.13, PointerSide::Left);
        for (right, left) in right.iter().zip(&left) {
            for point in [
                graphene::Point::new(0.0, 0.0),
                graphene::Point::new(10.0, 250.0),
            ] {
                let r = right.transform().transform_point(&point);
                let l = left.transform().transform_point(&point);
                assert!((r.x() + l.x() - 800.0).abs() < 0.001);
                assert!((r.y() - l.y()).abs() < 0.001);
            }
        }
    }

    #[test]
    fn held_pointer_stays_fully_pressed_until_release() {
        assert_eq!(press_amount(true, Some(RELEASE_DURATION * 10)), 1.0);
        assert_eq!(press_amount(false, Some(Duration::ZERO)), 1.0);
        assert_eq!(press_amount(false, Some(RELEASE_DURATION / 2)), 0.5);
        assert_eq!(press_amount(false, Some(RELEASE_DURATION * 2)), 0.0);
        assert_eq!(press_amount(false, None), 0.0);
    }

    #[test]
    fn finger_is_drawn_at_cursor_even_during_tap() {
        let style = &STYLES[0];
        let sprites = Sprites::load(style).unwrap();
        assert_eq!(style.top + f64::from(sprites.hand.height()), style.wrist);
        for press in [0.0, 1.0] {
            let mut output = ImageSurface::create(Format::ARgb32, 800, 600).unwrap();
            let cr = Context::new(&output).unwrap();
            for node in sprites.nodes((800, 600), (400.0, 300.0), press, 0.13, PointerSide::Right) {
                node.as_ref().draw(&cr);
            }
            drop(cr);
            let stride = output.stride() as usize;
            let pixels = output.data().unwrap();
            assert_eq!(pixels[..4], [0; 4]);
            assert!((298..305).any(|y| {
                pixels[y * stride + 398 * 4..y * stride + 403 * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|&p| u32::from_ne_bytes(p) >> 24 > 128)
            }));
        }
    }
}
