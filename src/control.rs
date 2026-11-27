use gtk::{gio, glib, prelude::*};

const ID: &str = "app.tinyhand.Linux";

pub fn state_path() -> std::path::PathBuf {
    glib::user_runtime_dir().join("tinyhandlinux-state.json")
}

pub fn register(action: Option<&gio::SimpleAction>) -> Result<gio::Application, glib::Error> {
    let app = gio::Application::new(
        Some(ID),
        if action.is_some() {
            gio::ApplicationFlags::empty()
        } else {
            gio::ApplicationFlags::IS_LAUNCHER
        },
    );
    if let Some(action) = action {
        app.add_action(action);
    }
    app.register(gio::Cancellable::NONE)?;
    Ok(app)
}

pub fn send(command: &str) -> Result<(), Box<dyn std::error::Error>> {
    activate(&register(None)?, command)
}

fn activate(app: &gio::Application, command: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !app.is_remote() || !app.has_action("command") {
        return Err("TinyHand is not ready; start the user service first".into());
    }
    app.activate_action("command", Some(&command.to_variant()));
    if let Some(connection) = app.dbus_connection() {
        connection.flush_sync(gio::Cancellable::NONE)?;
    }
    Ok(())
}

pub fn service_toggle() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(app) = register(None)
        && app.is_remote()
    {
        return activate(&app, "service-toggle");
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none_or(|display| display.is_empty()) {
        return Err("start TinyHand from a Wayland session (WAYLAND_DISPLAY is unset)".into());
    }
    for args in [
        ["import-environment", "WAYLAND_DISPLAY"],
        ["start", "tinyhandlinux.service"],
    ] {
        if !std::process::Command::new("systemctl")
            .arg("--user")
            .args(args)
            .status()?
            .success()
        {
            return Err(format!("systemctl --user {} {} failed", args[0], args[1]).into());
        }
    }
    send("on")
}

pub fn valid(command: &str) -> bool {
    match command {
        "on" | "off" | "toggle" | "clear" | "passthrough" | "sound on" | "sound off"
        | "sound toggle" => true,
        _ => command
            .strip_prefix("style ")
            .is_some_and(|id| crate::hand::style_ids().any(|known| id == known)),
    }
}

pub fn uri_command(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("tinyhand://")?;
    let command = match rest.split_once('/') {
        Some((action @ ("style" | "sound"), arg)) => format!("{action} {arg}"),
        None if rest == "sound" => "sound toggle".into(),
        None => rest.into(),
        _ => return None,
    };
    valid(&command).then_some(command)
}

#[cfg(test)]
mod tests {
    #[test]
    fn links_use_the_same_action_allowlist_as_the_cli() {
        assert_eq!(
            super::uri_command("tinyhand://style/laser").as_deref(),
            Some("style laser")
        );
        assert!(super::uri_command("tinyhand://style/../../laser").is_none());
        assert!(super::uri_command("tinyhand://on?extra").is_none());
    }
}
