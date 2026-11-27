use std::rc::Rc;

use gtk::prelude::*;

const PRESETS: [(&str, &str); 25] = [
    ("Match pointer", "match"),
    ("Black", "#000000"),
    ("Charcoal", "#36454F"),
    ("Gray", "#808080"),
    ("Silver", "#C0C0C0"),
    ("White", "#FFFFFF"),
    ("Red", "#E53935"),
    ("Crimson", "#B91C3C"),
    ("Coral", "#FF7F50"),
    ("Orange", "#F97316"),
    ("Amber", "#FFBF00"),
    ("Yellow", "#FDE047"),
    ("Lime", "#A3E635"),
    ("Green", "#22C55E"),
    ("Forest green", "#166534"),
    ("Mint", "#6EE7B7"),
    ("Teal", "#0D9488"),
    ("Cyan", "#06B6D4"),
    ("Sky blue", "#38BDF8"),
    ("Blue", "#2563EB"),
    ("Navy", "#1E3A8A"),
    ("Violet", "#7C3AED"),
    ("Lavender", "#C4B5FD"),
    ("Pink", "#EC4899"),
    ("Brown", "#92400E"),
];

fn hex(text: &str) -> Option<&str> {
    let text = text.trim();
    let digits = text.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(text)
}

pub fn menu(current: &str, update: impl Fn(&str) + 'static) -> (gtk::MenuButton, gtk::Popover) {
    let update = Rc::new(update);
    let palette = gtk::ListBox::new();
    for (index, (name, value)) in PRESETS.iter().enumerate() {
        let label = gtk::Label::new(Some(name));
        label.set_xalign(0.0);
        label.set_margin_top(4);
        label.set_margin_bottom(4);
        palette.append(&label);
        if value.eq_ignore_ascii_case(current) {
            palette.select_row(palette.row_at_index(index as i32).as_ref());
        }
    }
    let colors = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(210)
        .child(&palette)
        .build();
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("#RRGGBB"));
    if current != "match" {
        entry.set_text(current);
    }
    let label = gtk::Label::with_mnemonic("_Custom hex color");
    label.set_mnemonic_widget(Some(&entry));
    label.set_xalign(0.0);
    let apply = gtk::Button::with_label("Apply");
    apply.set_sensitive(hex(&entry.text()).is_some());
    let weak_apply = apply.downgrade();
    entry.connect_changed(move |entry| {
        if let Some(apply) = weak_apply.upgrade() {
            apply.set_sensitive(hex(&entry.text()).is_some());
        }
    });

    let submit = {
        let palette = palette.downgrade();
        let update = Rc::clone(&update);
        move |entry: &gtk::Entry| {
            if let Some(color) = hex(&entry.text()) {
                update(&color.to_ascii_uppercase());
                if let Some(palette) = palette.upgrade() {
                    palette.unselect_all();
                }
            }
        }
    };
    entry.connect_activate(submit.clone());
    let weak_entry = entry.downgrade();
    apply.connect_clicked(move |_| {
        if let Some(entry) = weak_entry.upgrade() {
            submit(&entry);
        }
    });
    let text = entry.clone();
    palette.connect_row_activated(move |_, row| {
        let (_, color) = PRESETS[row.index() as usize];
        update(color);
        text.set_text(if color == "match" { "" } else { color });
        text.grab_focus();
    });

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&label);
    content.append(&entry);
    content.append(&apply);
    content.append(&colors);
    let popup = gtk::Popover::new();
    popup.set_child(Some(&content));
    let button = gtk::MenuButton::new();
    button.set_label("Ink color");
    button.set_popover(Some(&popup));
    (button, popup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_hex_and_presets_are_valid_ink_colors() {
        assert_eq!(hex(" #12aB9F "), Some("#12aB9F"));
        for value in ["", "red", "#123", "#12ZZ9F", "#1234567"] {
            assert!(hex(value).is_none());
        }
        assert_eq!(PRESETS[0].1, "match");
        for (index, &(name, value)) in PRESETS.iter().enumerate().skip(1) {
            assert_eq!(hex(value), Some(value), "{name}");
            assert!(crate::config::valid_ink_color(value), "{name}");
            assert!(!PRESETS[..index].iter().any(|preset| preset.1 == value));
        }
    }
}
