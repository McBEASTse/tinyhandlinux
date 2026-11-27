use std::cell::OnceCell;
use std::rc::Rc;

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::ObjectSubclassIsExt};

use crate::{Pointer, TAP_DURATION};

// shortcut: landmarks and crop origins are in the original PNG coordinates; add per-style metadata for more hands.
const TIP_X: f64 = 475.0;
const TIP_Y: f64 = 119.0;
const WRIST: f64 = 685.0;
const ROD_X: f64 = 526.0;
const HAND_LEFT: f64 = 336.0;
const HAND_TOP: f64 = 112.0;
const ROD_LEFT: f64 = 444.0;

glib::wrapper! {
    pub struct Hand(ObjectSubclass<imp::Hand>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Hand {
    pub(super) fn new(pointer: Rc<Pointer>) -> Result<Self, glib::Error> {
        let sprites = Sprites::load()?;
        let widget: Self = glib::Object::new();
        assert!(widget.imp().state.set((sprites, pointer)).is_ok());
        Ok(widget)
    }
}

mod imp {
    use gtk::{
        gdk, glib, graphene, gsk,
        prelude::{SnapshotExt, WidgetExt},
        subclass::prelude::*,
    };

    use super::{OnceCell, Pointer, Rc, Sprites, TAP_DURATION};

    #[derive(Default)]
    pub struct Hand {
        pub(super) state: OnceCell<(Sprites, Rc<Pointer>)>,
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
            let Some((sprites, pointer)) = self.state.get() else {
                return;
            };
            let Some(cursor) = pointer.cursor.get() else {
                // Wayland needs an initial buffer before it can deliver pointer events.
                snapshot.append_node(gsk::ColorNode::new(
                    &gdk::RGBA::new(0.0, 0.0, 0.0, 0.0),
                    &graphene::Rect::new(0.0, 0.0, 1.0, 1.0),
                ));
                return;
            };
            let press = pointer.tap.get().map_or(0.0, |start| {
                1.0 - (start.elapsed().as_secs_f64() / TAP_DURATION.as_secs_f64()).min(1.0)
            });
            let widget = self.obj();
            for node in sprites.nodes(widget.width(), widget.height(), cursor, press) {
                snapshot.append_node(node);
            }
        }
    }
}

struct Sprites {
    hand: gdk::Texture,
    rod: gdk::Texture,
}

impl Sprites {
    fn load() -> Result<Self, glib::Error> {
        Ok(Self {
            hand: gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
                "../assets/lavender_hand.png"
            )))?,
            rod: gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
                "../assets/lavender_rod.png"
            )))?,
        })
    }

    fn nodes(
        &self,
        width: i32,
        height: i32,
        cursor: (f64, f64),
        press: f64,
    ) -> [gsk::TransformNode; 2] {
        let pose = pose(f64::from(width), f64::from(height), cursor, press);
        let transform = gsk::Transform::new()
            .translate(&graphene::Point::new(cursor.0 as f32, cursor.1 as f32))
            .rotate(pose.angle.to_degrees() as f32);
        let node = |texture: &gdk::Texture, left, top, height: f64| {
            let bounds = graphene::Rect::new(
                ((left - TIP_X) * pose.scale) as f32,
                ((top - TIP_Y) * pose.scale) as f32,
                (f64::from(texture.width()) * pose.scale) as f32,
                height as f32,
            );
            gsk::TransformNode::new(gsk::TextureNode::new(texture, &bounds), Some(&transform))
        };
        // Keep separate bounds so GTK can track damage for the hand and rod independently.
        [
            node(
                &self.hand,
                HAND_LEFT,
                HAND_TOP,
                f64::from(self.hand.height()) * pose.scale,
            ),
            node(&self.rod, ROD_LEFT, WRIST, pose.rod_len),
        ]
    }
}

struct Pose {
    scale: f64,
    rod_len: f64,
    angle: f64,
}

fn pose(width: f64, height: f64, (x, y): (f64, f64), press: f64) -> Pose {
    let grip_x = (x + 0.30 * width).clamp(0.15 * width, 1.05 * width);
    let (dx, dy) = (grip_x - x, 1.12 * height - y);
    let scale = 0.13 * height * (1.0 - 0.06 * press) / (WRIST - TIP_Y);
    let offset = (ROD_X - TIP_X) * scale;
    let reach = (dx * dx + dy * dy - offset * offset).max(0.0).sqrt();
    let rod_len = (reach - (WRIST - TIP_Y) * scale).max(0.05 * height);
    let angle = dy.atan2(dx) - ((WRIST - TIP_Y) * scale + rod_len).atan2(offset);
    Pose {
        scale,
        rod_len,
        angle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::cairo::{Context, Format, ImageSurface};

    #[test]
    fn hand_points_at_cursor_across_screen() {
        for cursor in [(0.0, 0.0), (960.0, 540.0), (1920.0, 1080.0)] {
            let pose = pose(1920.0, 1080.0, cursor, 0.0);
            let (sin, cos) = pose.angle.sin_cos();
            let along = (WRIST - TIP_Y) * pose.scale + pose.rod_len;
            let offset = (ROD_X - TIP_X) * pose.scale;
            let (rod_x, rod_y) = (offset * cos - along * sin, offset * sin + along * cos);
            let (x, y) = cursor;
            let (dx, dy) = ((x + 576.0).clamp(288.0, 2016.0) - x, 1209.6 - y);
            assert!((rod_x * dy - rod_y * dx).abs() < 1e-8);
            assert!(rod_y > 0.0 && pose.rod_len >= 54.0);
        }
    }

    #[test]
    fn finger_is_drawn_at_cursor_even_during_tap() {
        let sprites = Sprites::load().unwrap();
        assert_eq!(HAND_TOP + f64::from(sprites.hand.height()), WRIST);
        for press in [0.0, 1.0] {
            let mut output = ImageSurface::create(Format::ARgb32, 800, 600).unwrap();
            let cr = Context::new(&output).unwrap();
            for node in sprites.nodes(800, 600, (400.0, 300.0), press) {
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
