mod config;
mod control;
mod hand;
mod ink;
mod palette;
mod preferences;
mod sound;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use config::{Config, PointerSide, ScrollStyles, Shortcut};
use gtk::{cairo, gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use preferences::Preferences;

const RELEASE_DURATION: Duration = Duration::from_millis(150);
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Pointer {
    cursor: Cell<Option<(f64, f64)>>,
    released_at: Cell<Option<Instant>>,
    ink: RefCell<ink::Ink>,
    ink_color: RefCell<String>,
    passthrough: Cell<bool>,
    fade: Duration,
    visual: RefCell<hand::Visual>,
    side: Cell<PointerSide>,
    hand_sound: Cell<bool>,
    tap_sound: Cell<&'static str>,
    player: sound::Player,
    config: Config,
}

struct Overlay {
    window: gtk::Window,
    area: hand::Hand,
    pointer: Rc<Pointer>,
    preferences: RefCell<Preferences>,
    toolbar: gtk::Box,
    menu_at: Rc<Cell<Option<(i32, i32)>>>,
    styles: gtk::DropDown,
    mute: gtk::Button,
    side: gtk::Button,
}

impl Overlay {
    fn activate(&self, command: &str) -> Result {
        match command {
            "on" => self.window.set_visible(true),
            "off" => self.window.set_visible(false),
            "toggle" => self.window.set_visible(!self.window.is_visible()),
            "clear" => {
                self.pointer.ink.borrow_mut().clear();
                self.area.queue_draw();
            }
            "passthrough" => {
                if self.window.is_visible() {
                    self.set_passthrough(!self.pointer.passthrough.get());
                }
            }
            "sound on" | "sound off" | "sound toggle" => {
                let previous = self.pointer.hand_sound.get();
                let on = match command {
                    "sound on" => true,
                    "sound off" => false,
                    _ => !previous,
                };
                if on != previous {
                    self.pointer.hand_sound.set(on);
                    self.remember(|prefs| prefs.hand_sound = Some(on));
                }
            }
            _ => {
                let id = command.strip_prefix("style ").ok_or("unknown action")?;
                if self.pointer.visual.borrow().id() != id {
                    *self.pointer.visual.borrow_mut() = hand::Visual::load(id)?;
                    self.area.queue_draw();
                    self.remember(|prefs| prefs.style = Some(id.to_owned()));
                }
                self.window.set_visible(true);
            }
        }
        self.refresh();
        Ok(())
    }

    fn remember(&self, update: impl FnOnce(&mut Preferences)) {
        let mut preferences = self.preferences.borrow_mut();
        update(&mut preferences);
        if let Err(err) = preferences.save() {
            eprintln!("tinyhand: cannot save preferences: {err}");
        }
    }

    fn refresh(&self) {
        let id = self.pointer.visual.borrow().id();
        let selected = hand::style_ids().position(|s| s == id).unwrap() as u32;
        if self.styles.selected() != selected {
            self.styles.set_selected(selected);
        }
        let sound_on = self.pointer.hand_sound.get();
        self.mute
            .set_label(if sound_on { "Mute" } else { "Unmute" });
        if sound_on && self.window.is_visible() && !self.pointer.passthrough.get() {
            self.pointer.player.prepare(self.pointer.tap_sound.get());
        } else {
            self.pointer.player.stop();
        }
        self.side.set_label(match self.pointer.side.get() {
            PointerSide::Right => "From right",
            PointerSide::Left => "From left",
        });
        let styles: Vec<_> = hand::style_ids().zip(hand::titles()).map(|(id, title)| {
            serde_json::json!({"id": id, "name": title, "type": if id == "laser" { "laser" } else { "hand" }})
        }).collect();
        let state = serde_json::json!({
            "pid": std::process::id(),
            "active": self.window.is_visible(),
            "style": id,
            "soundOn": sound_on,
            "tapSound": self.pointer.tap_sound.get(),
            "inkColor": self.pointer.ink_color.borrow().as_str(),
            "pointerSide": self.pointer.side.get().label(),
            "passthrough": self.pointer.passthrough.get(),
            "styles": styles,
        });
        if let Err(err) =
            glib::file_set_contents(control::state_path(), state.to_string().as_bytes())
        {
            eprintln!("tinyhand: cannot write state: {err}");
        }
    }

    fn toggle_menu(&self, at: Option<(f64, f64)>) {
        if self.pointer.config.toolbar || self.pointer.passthrough.get() {
            return;
        }
        if self.toolbar.is_visible() {
            self.hide_menu();
        } else {
            let center = (
                f64::from(self.area.width()) / 2.0,
                f64::from(self.area.height()) / 2.0,
            );
            let (x, y) = at.or(self.pointer.cursor.get()).unwrap_or(center);
            self.menu_at.set(Some((x.round() as i32, y.round() as i32)));
            self.toolbar.set_visible(true);
            self.styles.grab_focus();
        }
    }

    fn hide_menu(&self) {
        self.menu_at.set(None);
        self.toolbar.set_visible(false);
    }

    fn set_passthrough(&self, on: bool) {
        self.pointer.passthrough.set(on);
        self.window.set_keyboard_mode(if on {
            KeyboardMode::None
        } else {
            KeyboardMode::Exclusive
        });
        if let Some(surface) = self.window.surface() {
            let empty = cairo::Region::create();
            surface.set_input_region(on.then_some(&empty));
            // The input region needs a Wayland commit even if the hidden menu does not redraw.
            surface.queue_render();
        }
        self.hide_menu();
        self.toolbar.set_visible(self.pointer.config.toolbar && !on);
        if on {
            self.pointer.cursor.set(None);
            self.pointer.ink.borrow_mut().cancel();
            self.area.queue_draw();
        }
    }
}

fn menu_position(cursor: i32, menu: i32, screen: i32) -> i32 {
    const GAP: i32 = 12;
    let origin = if cursor <= screen - menu - GAP {
        cursor + GAP
    } else {
        cursor - GAP - menu
    };
    origin.clamp(0, (screen - menu).max(0))
}

fn connect_pointer(area: &hand::Hand, pointer: &Rc<Pointer>) {
    let motion = gtk::EventControllerMotion::new();
    let moving = Rc::clone(pointer);
    let track = move |motion: &gtk::EventControllerMotion, x, y| {
        if moving.passthrough.get() {
            return;
        }
        let position = Some((x, y));
        if moving.cursor.replace(position) != position
            && let Some(area) = motion.widget()
        {
            area.queue_draw();
        }
    };
    motion.connect_enter(track.clone());
    motion.connect_motion(track);
    let leaving = Rc::clone(pointer);
    motion.connect_leave(move |motion| {
        leaving.cursor.set(None);
        if let Some(area) = motion.widget() {
            area.queue_draw();
        }
    });
    area.add_controller(motion);

    let drag = gtk::GestureDrag::new();
    drag.set_button(pointer.config.keys.pointer_button);
    let tapping = Rc::clone(pointer);
    drag.connect_drag_begin(move |drag, x, y| {
        let Some(area) = drag.widget() else { return };
        if tapping.passthrough.get() {
            return;
        }
        let ink_color = tapping.ink_color.borrow();
        let color = if ink_color.as_str() == "match" {
            tapping.visual.borrow().color()
        } else {
            &ink_color
        };
        let color = gdk::RGBA::parse(color).unwrap_or(gdk::RGBA::WHITE);
        tapping
            .ink
            .borrow_mut()
            .begin((x, y), (area.height() as f32 * 0.0055).max(3.0), color);
        tapping.cursor.set(Some((x, y)));
        area.queue_draw();
    });
    let drawing = Rc::clone(pointer);
    let arrow = config::modifier(&drawing.config.keys.arrow);
    let update = move |drag: &gtk::GestureDrag, dx, dy| {
        let (Some((x, y)), Some(area)) = (drag.start_point(), drag.widget()) else {
            return;
        };
        let arrow = arrow.is_some_and(|mask| drag.current_event_state().contains(mask));
        let at = (x + dx, y + dy);
        if drawing.ink.borrow_mut().extend(at, arrow) {
            drawing.cursor.set(Some(at));
            area.queue_draw();
        }
    };
    drag.connect_drag_update(update.clone());
    let drawing = Rc::clone(pointer);
    drag.connect_drag_end(move |drag, dx, dy| {
        update(drag, dx, dy);
        let release = drawing.ink.borrow_mut().finish();
        if release == ink::Release::Cancelled {
            return;
        }
        let Some(area) = drag.widget() else { return };
        if drawing.released_at.replace(Some(Instant::now())).is_none() {
            let drawing = Rc::clone(&drawing);
            area.add_tick_callback(move |area, _| {
                area.queue_draw();
                if drawing
                    .released_at
                    .get()
                    .is_some_and(|start| start.elapsed() < RELEASE_DURATION)
                {
                    glib::ControlFlow::Continue
                } else {
                    drawing.released_at.set(None);
                    glib::ControlFlow::Break
                }
            });
        }
        area.queue_draw();
        if release == ink::Release::Tap {
            if drawing.hand_sound.get() && !drawing.passthrough.get() {
                drawing.player.play();
            }
            return;
        }
        if drawing.fade.is_zero() {
            return;
        }
        let area = area.downgrade();
        let drawing = Rc::clone(&drawing);
        glib::timeout_add_local_once(drawing.fade + Duration::from_millis(1), move || {
            let Some(area) = area.upgrade() else { return };
            let start = {
                let mut ink = drawing.ink.borrow_mut();
                !ink.fading && ink.tick(drawing.fade)
            };
            if !start {
                area.queue_draw();
                return;
            }
            area.add_tick_callback(move |area, _| {
                area.queue_draw();
                if drawing.ink.borrow_mut().tick(drawing.fade) {
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });
        });
    });
    let drawing = Rc::clone(pointer);
    drag.connect_cancel(move |drag, _| {
        drawing.ink.borrow_mut().cancel();
        if let Some(area) = drag.widget() {
            area.queue_draw();
        }
    });
    area.add_controller(drag);
}

fn run(daemon: bool) -> Result {
    let mut config = Config::load()?;
    let preferences = Preferences::load();
    preferences.apply(&mut config);
    gdk::set_allowed_backends("wayland");
    gtk::init()?;
    if !gtk4_layer_shell::is_supported() {
        return Err("the Wayland compositor does not support wlr-layer-shell".into());
    }
    let display = gdk::Display::default().ok_or("no Wayland display")?;
    let css = gtk::CssProvider::new();
    css.load_from_string(
        "window.tinyhand { background: transparent; box-shadow: none; }
        .tinyhand-toolbar { background: @theme_bg_color; padding: 6px; border-radius: 10px; }",
    );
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
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    window.set_exclusive_zone(-1);
    window.set_respect_close(true);
    // shortcut: one overlay on the compositor's chosen output, create one per output for multi-monitor.
    for edge in [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left] {
        window.set_anchor(edge, true);
    }

    let exit = Shortcut::parse(&config.keys.exit)?;
    let clear = Shortcut::parse(&config.keys.clear)?;
    let menu_key = Shortcut::parse(&config.keys.menu)?;
    let sound_index = sound::choices()
        .position(|(id, _)| id == config.tap_sound)
        .expect("validated tap sound");
    let tap_sound = sound::choices().nth(sound_index).unwrap().0;
    let pointer = Rc::new(Pointer {
        visual: RefCell::new(hand::Visual::load(&config.style)?),
        side: Cell::new(config.pointer_side),
        fade: Duration::from_secs_f64(config.fade_seconds),
        hand_sound: Cell::new(config.hand_sound),
        tap_sound: Cell::new(tap_sound),
        ink_color: RefCell::new(config.ink_color.clone()),
        config,
        cursor: Cell::default(),
        released_at: Cell::default(),
        ink: RefCell::default(),
        passthrough: Cell::default(),
        player: sound::Player::default(),
    });
    let area = hand::Hand::new(Rc::clone(&pointer));
    area.set_cursor_from_name(Some("none"));
    connect_pointer(&area, &pointer);

    let layer = gtk::Overlay::new();
    layer.set_child(Some(&area));
    let pinned = pointer.config.toolbar;
    let toolbar = gtk::Box::new(
        if pinned {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        },
        6,
    );
    toolbar.add_css_class("tinyhand-toolbar");
    toolbar.set_cursor_from_name(Some("default"));
    if pinned {
        toolbar.set_halign(gtk::Align::Center);
        toolbar.set_valign(gtk::Align::End);
        toolbar.set_margin_bottom(18);
    }
    toolbar.set_visible(pinned);
    let menu_at = Rc::new(Cell::new(None));
    let anchor = Rc::clone(&menu_at);
    layer.connect_get_child_position(move |layer, child| {
        let (x, y) = anchor.get()?;
        let width = child
            .measure(gtk::Orientation::Horizontal, -1)
            .1
            .min(layer.width());
        let height = child
            .measure(gtk::Orientation::Vertical, width)
            .1
            .min(layer.height());
        Some(gdk::Rectangle::new(
            menu_position(x, width, layer.width()),
            menu_position(y, height, layer.height()),
            width,
            height,
        ))
    });
    let names: Vec<_> = hand::titles().collect();
    let styles = gtk::DropDown::from_strings(&names);
    styles.set_tooltip_text(Some("Pointer style"));
    let sound_names: Vec<_> = sound::choices().map(|(_, name)| name).collect();
    let tap_sounds = gtk::DropDown::from_strings(&sound_names);
    tap_sounds.set_tooltip_text(Some("Tap sound"));
    tap_sounds.set_selected(sound_index as u32);
    let side = gtk::Button::new();
    side.set_tooltip_text(Some("Switch the side the hand comes from"));
    let mute = gtk::Button::new();
    let clear_button = gtk::Button::with_label("Clear");
    let hide_button = gtk::Button::with_label("Hide");
    let close_button = gtk::Button::with_label("Exit");
    toolbar.append(&styles);
    toolbar.append(&tap_sounds);
    toolbar.append(&mute);
    toolbar.append(&side);
    toolbar.append(&clear_button);
    if !pinned {
        toolbar.append(&hide_button);
    }
    toolbar.append(&close_button);
    layer.add_overlay(&toolbar);
    window.set_child(Some(&layer));
    let overlay = Rc::new(Overlay {
        window,
        area,
        pointer,
        preferences: RefCell::new(preferences),
        toolbar,
        menu_at,
        styles,
        mute,
        side,
    });
    let weak = Rc::downgrade(&overlay);
    let (ink_colors, ink_popup) =
        palette::menu(&overlay.pointer.ink_color.borrow(), move |color| {
            if let Some(overlay) = weak.upgrade()
                && overlay.pointer.ink_color.borrow().as_str() != color
            {
                overlay.pointer.ink_color.replace(color.to_owned());
                overlay.remember(|prefs| prefs.ink_color = Some(color.to_owned()));
                overlay.refresh();
            }
        });
    overlay
        .toolbar
        .insert_child_after(&ink_colors, Some(&overlay.side));

    let menu_button = overlay.pointer.config.keys.menu_button();
    if !pinned && menu_button != 0 {
        let click = gtk::GestureClick::new();
        click.set_button(menu_button);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&overlay);
        click.connect_pressed(move |gesture, _, x, y| {
            if let Some(overlay) = weak.upgrade() {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                overlay.toggle_menu(Some((x, y)));
            }
        });
        layer.add_controller(click);
    }
    let scroll_mode = overlay.pointer.config.scroll_styles;
    if scroll_mode != ScrollStyles::Inactive {
        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        let weak = Rc::downgrade(&overlay);
        scroll.connect_scroll(move |_, _, dy| {
            if let Some(overlay) = weak.upgrade()
                && let Some(step) = scroll_mode.step(dy)
                && !overlay.pointer.passthrough.get()
            {
                let id = hand::adjacent_hand(overlay.pointer.visual.borrow().id(), step);
                if let Err(err) = overlay.activate(&format!("style {id}")) {
                    eprintln!("tinyhand: {err}");
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        overlay.area.add_controller(scroll);
    }

    let weak = Rc::downgrade(&overlay);
    overlay.styles.connect_selected_notify(move |menu| {
        if let Some(overlay) = weak.upgrade()
            && let Some(id) = hand::style_ids().nth(menu.selected() as usize)
            && overlay.pointer.visual.borrow().id() != id
        {
            let _ = overlay.activate(&format!("style {id}"));
        }
    });
    let weak = Rc::downgrade(&overlay);
    tap_sounds.connect_selected_notify(move |menu| {
        if let Some(overlay) = weak.upgrade()
            && let Some((id, _)) = sound::choices().nth(menu.selected() as usize)
        {
            overlay.pointer.tap_sound.set(id);
            overlay.remember(|prefs| prefs.tap_sound = Some(id.to_owned()));
            overlay.refresh();
        }
    });
    let weak = Rc::downgrade(&overlay);
    overlay.side.connect_clicked(move |_| {
        if let Some(overlay) = weak.upgrade() {
            let side = match overlay.pointer.side.get() {
                PointerSide::Right => PointerSide::Left,
                PointerSide::Left => PointerSide::Right,
            };
            overlay.pointer.side.set(side);
            overlay.remember(|prefs| prefs.pointer_side = Some(side));
            overlay.area.queue_draw();
            overlay.refresh();
        }
    });
    let weak = Rc::downgrade(&overlay);
    hide_button.connect_clicked(move |_| {
        if let Some(overlay) = weak.upgrade() {
            overlay.hide_menu();
        }
    });
    for (button, command) in [
        (&overlay.mute, "sound toggle"),
        (&clear_button, "clear"),
        (&close_button, "off"),
    ] {
        let weak = Rc::downgrade(&overlay);
        button.connect_clicked(move |_| {
            if let Some(overlay) = weak.upgrade() {
                let _ = overlay.activate(command);
            }
        });
    }
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&overlay);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if ink_popup.is_mapped() {
            return glib::Propagation::Proceed;
        }
        if let Some(overlay) = weak.upgrade() {
            if !pinned && menu_key.is_some_and(|s| s.matches(key, modifiers)) {
                overlay.toggle_menu(None);
                return glib::Propagation::Stop;
            }
            for (shortcut, command) in [(exit, "off"), (clear, "clear")] {
                if shortcut.is_some_and(|s| s.matches(key, modifiers)) {
                    let _ = overlay.activate(command);
                    return glib::Propagation::Stop;
                }
            }
        }
        glib::Propagation::Proceed
    });
    overlay.window.add_controller(keys);

    let loop_ = glib::MainLoop::new(None, false);
    let weak = Rc::downgrade(&overlay);
    overlay.window.connect_unmap(move |_| {
        if let Some(overlay) = weak.upgrade() {
            overlay.pointer.cursor.set(None);
            overlay.pointer.ink.borrow_mut().clear();
            overlay.pointer.player.stop();
            overlay.set_passthrough(false);
        }
    });
    let weak = Rc::downgrade(&overlay);
    let closing = loop_.clone();
    overlay.window.connect_close_request(move |_| {
        if daemon {
            if let Some(overlay) = weak.upgrade() {
                let _ = overlay.activate("off");
            }
        } else {
            closing.quit();
        }
        glib::Propagation::Stop
    });
    let toggle = Rc::clone(&overlay);
    glib_unix::unix_signal_add_local(libc::SIGUSR1, move || {
        let _ = toggle.activate("toggle");
        glib::ControlFlow::Continue
    });
    for signal in [libc::SIGINT, libc::SIGTERM] {
        let stopping = loop_.clone();
        glib_unix::unix_signal_add_local(signal, move || {
            stopping.quit();
            glib::ControlFlow::Break
        });
    }
    let action = gio::SimpleAction::new("command", Some(glib::VariantTy::STRING));
    let dispatch = Rc::clone(&overlay);
    let stopping = loop_.clone();
    action.connect_activate(move |_, value| {
        let Some(command) = value.and_then(glib::Variant::str) else {
            return;
        };
        let command = if command == "service-toggle" {
            if dispatch.window.is_visible() {
                stopping.quit();
                return;
            }
            "on"
        } else {
            command
        };
        if control::valid(command)
            && let Err(err) = dispatch.activate(command)
        {
            eprintln!("tinyhand: {err}");
        }
    });
    let app = control::register(Some(&action))?;
    if app.is_remote() || app.dbus_connection().is_none() {
        return Err("TinyHand needs a user D-Bus session and only one instance can run".into());
    }
    overlay.activate(if daemon { "off" } else { "on" })?;
    loop_.run();
    overlay.window.destroy();
    let _ = std::fs::remove_file(control::state_path());
    Ok(())
}

fn entry() -> Result {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => run(false),
        [arg] if arg == "--daemon" => run(true),
        [arg] if arg == "service-toggle" => control::service_toggle(),
        [arg] if arg == "--print-config" => {
            let mut config = Config::default();
            config.keys.menu_button = Some(config.keys.menu_button());
            print!("{}", toml::to_string_pretty(&config)?);
            Ok(())
        }
        [arg] if arg == "--check-config" => {
            Config::load()?;
            println!("TinyHand configuration is valid.");
            Ok(())
        }
        [arg, format] if arg == "--bindings" && matches!(format.as_str(), "conf" | "lua") => {
            print!("{}", Config::load()?.bindings(format == "lua")?);
            Ok(())
        }
        [arg] if arg == "status" => {
            let _app = control::register(None)?;
            println!("{}", std::fs::read_to_string(control::state_path())?);
            Ok(())
        }
        [arg] if arg == "list-styles" => {
            for (id, title) in hand::style_ids().zip(hand::titles()) {
                println!("{id}\t{title}");
            }
            Ok(())
        }
        [arg] if matches!(arg.as_str(), "--version" | "-V") => {
            println!("tinyhandlinux {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [arg] if matches!(arg.as_str(), "--help" | "-h") => {
            println!(
                "Usage: tinyhandlinux [--daemon | --version | --print-config | --check-config | --bindings conf|lua]
       tinyhandlinux on|off|toggle|service-toggle|clear|passthrough|status|list-styles
       tinyhandlinux style <id> | sound on|off|toggle | tinyhand://<action>"
            );
            Ok(())
        }
        [uri] if uri.starts_with("tinyhand://") => {
            let command = control::uri_command(uri).ok_or("unknown TinyHand link")?;
            control::send(&command)
        }
        _ => {
            let command = args.join(" ");
            if !control::valid(&command) {
                return Err("unknown command (see tinyhandlinux --help)".into());
            }
            control::send(&command)
        }
    }
}

fn main() -> std::process::ExitCode {
    match entry() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tinyhand: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn floating_menu_stays_on_screen() {
        assert_eq!(super::menu_position(100, 200, 800), 112);
        assert_eq!(super::menu_position(780, 200, 800), 568);
        assert_eq!(super::menu_position(10, 200, 100), 0);
    }
}
