//! The app's look: its stylesheet, and the dark colours laid over it
//! while the window is dark, by the owner's choice or the system's.

use works_core::Appearance;

/// Makes the window light, dark, or as the desktop is set. The dark
/// colours follow by themselves, through the notice `install` asked
/// for.
pub fn show(choice: Appearance) {
    adw::StyleManager::default().set_color_scheme(match choice {
        Appearance::System => adw::ColorScheme::Default,
        Appearance::Light => adw::ColorScheme::ForceLight,
        Appearance::Dark => adw::ColorScheme::ForceDark,
    });
}

pub fn install() {
    relm4::set_global_css(include_str!("style.css"));
    let dark = gtk::CssProvider::new();
    dark.load_from_string(include_str!("style-dark.css"));
    let follow = move |manager: &adw::StyleManager| {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        if manager.is_dark() {
            gtk::style_context_add_provider_for_display(
                &display,
                &dark,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        } else {
            gtk::style_context_remove_provider_for_display(&display, &dark);
        }
    };
    let manager = adw::StyleManager::default();
    follow(&manager);
    manager.connect_dark_notify(follow);
}
