use gtk::cairo::{self, Context, ImageSurface};

// shortcut: landmarks are measured from hand_lavender.png, measure at load time if more hands are added.
const TIP_X: f64 = 475.0;
const TIP_Y: f64 = 119.0;
const WRIST: f64 = 685.0;
const ROD_X: f64 = 526.0;
const ROD_END: f64 = 1457.0;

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

pub fn draw(
    cr: &Context,
    image: &ImageSurface,
    width: i32,
    height: i32,
    cursor: (f64, f64),
    press: f64,
) -> Result<(), cairo::Error> {
    let pose = pose(f64::from(width), f64::from(height), cursor, press);
    cr.save()?;
    cr.translate(cursor.0, cursor.1);
    cr.rotate(pose.angle);

    // Keep the finger at the drawing origin; stretch only the rod below the wrist.
    let x = -TIP_X * pose.scale;
    let mut y = -TIP_Y * pose.scale;
    for (source_y, source_height, height) in [
        (0.0, WRIST, WRIST * pose.scale),
        (WRIST, ROD_END - WRIST, pose.rod_len),
    ] {
        cr.save()?;
        cr.rectangle(x, y, f64::from(image.width()) * pose.scale, height);
        cr.clip();
        cr.translate(x, y);
        cr.scale(pose.scale, height / source_height);
        cr.set_source_surface(image, 0.0, -source_y)?;
        cr.paint()?;
        cr.restore()?;
        y += height;
    }
    cr.restore()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::cairo::Format;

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
        let mut png = &include_bytes!("../assets/hand_lavender.png")[..];
        let image = ImageSurface::create_from_png(&mut png).unwrap();
        for press in [0.0, 1.0] {
            let mut output = ImageSurface::create(Format::ARgb32, 800, 600).unwrap();
            let cr = Context::new(&output).unwrap();
            draw(&cr, &image, 800, 600, (400.0, 300.0), press).unwrap();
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
