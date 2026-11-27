mod hand;

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::{cairo, gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const TAP_DURATION: Duration = Duration::from_millis(150);

#[derive(Default)]
struct Pointer {
    cursor: Cell<Option<(f64, f64)>>,
    tap: Cell<Option<Instant>>,
}

fn run(daemon: bool) -> Result<(), Box<dyn std::error::Error>> {
    gdk::set_allowed_backends("wayland");
    gtk::init()?;
    if !gtk4_layer_shell::is_supported() {
        return Err("the Wayland compositor does not support wlr-layer-shell".into());
    }
    let display = gdk::Display::default().ok_or("no Wayland display")?;
    let css = gtk::CssProvider::new();
    css.load_from_data("window.tinyhand { background: transparent; box-shadow: none; }");
    gtk::style_context_add_provider_for_display(
        &display,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let window = gtk::Window::builder().decorated(false).build();
    window.add_css_class("tinyhand");
    window.init_layer_shell();
    window.set_namespace(Some("tinyhand"));
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_exclusive_zone(-1);
    window.set_respect_close(true);
    // shortcut: one overlay on the compositor's chosen output, create one per output for multi-monitor.
    for edge in [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left] {
        window.set_anchor(edge, true);
    }

    let area = gtk::DrawingArea::new();
    area.set_cursor_from_name(Some("none"));
    window.set_child(Some(&area));
    let pointer = Rc::new(Pointer::default());
    let mut png = &include_bytes!("../assets/hand_lavender.png")[..];
    let image = cairo::ImageSurface::create_from_png(&mut png)?;
    let drawing = Rc::clone(&pointer);
    area.set_draw_func(move |_, cr, width, height| {
        if let Some(cursor) = drawing.cursor.get() {
            let press = drawing.tap.get().map_or(0.0, |start| {
                1.0 - (start.elapsed().as_secs_f64() / TAP_DURATION.as_secs_f64()).min(1.0)
            });
            if let Err(err) = hand::draw(cr, &image, width, height, cursor, press) {
                eprintln!("tinyhand: cannot draw hand: {err}");
            }
        }
    });

    let motion = gtk::EventControllerMotion::new();
    let moving = Rc::clone(&pointer);
    let track = move |motion: &gtk::EventControllerMotion, x, y| {
        moving.cursor.set(Some((x, y)));
        if let Some(area) = motion.widget() {
            area.queue_draw();
        }
    };
    motion.connect_enter(track.clone());
    motion.connect_motion(track);
    let leaving = Rc::clone(&pointer);
    motion.connect_leave(move |motion| {
        leaving.cursor.set(None);
        if let Some(area) = motion.widget() {
            area.queue_draw();
        }
    });
    area.add_controller(motion);

    let click = gtk::GestureClick::new();
    let tapping = Rc::clone(&pointer);
    click.connect_pressed(move |click, _, x, y| {
        let Some(area) = click.widget() else {
            return;
        };
        tapping.cursor.set(Some((x, y)));
        if tapping.tap.replace(Some(Instant::now())).is_none() {
            let tapping = Rc::clone(&tapping);
            area.add_tick_callback(move |area, _| {
                area.queue_draw();
                if tapping
                    .tap
                    .get()
                    .is_some_and(|start| start.elapsed() < TAP_DURATION)
                {
                    glib::ControlFlow::Continue
                } else {
                    tapping.tap.set(None);
                    glib::ControlFlow::Break
                }
            });
        }
        area.queue_draw();
    });
    area.add_controller(click);

    let loop_ = glib::MainLoop::new(None, false);
    window.connect_unmap(move |_| pointer.cursor.set(None));
    let closing = loop_.clone();
    window.connect_close_request(move |window| {
        if daemon {
            window.set_visible(false);
        } else {
            closing.quit();
        }
        glib::Propagation::Stop
    });

    let toggle = window.clone();
    glib_unix::unix_signal_add_local(libc::SIGUSR1, move || {
        toggle.set_visible(!toggle.is_visible());
        glib::ControlFlow::Continue
    });
    for signal in [libc::SIGINT, libc::SIGTERM] {
        let stopping = loop_.clone();
        glib_unix::unix_signal_add_local(signal, move || {
            stopping.quit();
            glib::ControlFlow::Break
        });
    }
    window.set_visible(!daemon);
    loop_.run();
    window.destroy();
    Ok(())
}

fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let daemon = match args.as_slice() {
        [] => false,
        [arg] if arg == "--daemon" => true,
        [arg] if arg == "--help" || arg == "-h" => {
            println!(
                "Usage: tinyhand [--daemon]\nStarts visible unless --daemon is passed. Send SIGUSR1 to toggle."
            );
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("Usage: tinyhand [--daemon]");
            return ExitCode::FAILURE;
        }
    };
    match run(daemon) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tinyhand: {err}");
            ExitCode::FAILURE
        }
    }
}
