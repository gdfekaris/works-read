//! For looking at the window during development, without the owner's
//! real list: the app is pointed at a made-up one, does a few things
//! it is told to, saves a picture of its window, and quits.
//!
//! Compiled only with the `preview` feature, which no released build
//! has. Everything is told through the environment:
//!
//! - `WORKS_READ_PREVIEW_DATA`: the folder of the made-up list.
//! - `WORKS_READ_PREVIEW_DO`: what to do first, separated by commas:
//!   `search:words`, `select:N` (the Nth entry shown, from 0),
//!   `group:N`, `order:N`, `review`, `trash`, `delete`, `add`, `edit`,
//!   `chosen`, `all`, `sort`, `save`, `keep`, `key`, `usekey`,
//!   `appearance:WORD` (system, light, or dark, as the menu sets it),
//!   `filter:WHAT` (see below), `person:N` (the list narrowed to
//!   whoever is first credited on the Nth entry shown),
//!   `draft:FILE;FILE`, `needkey`, `needpass`,
//!   `suggested`, `used`, `size:WxH`.
//!   `dark` asks for the dark look.
//! - `WORKS_READ_PREVIEW_CSS`: a stylesheet to lay over the app's own,
//!   for trying a look. It must be inside the data folder too.
//! - `WORKS_READ_PREVIEW_PNG`: where to save the picture. It must be
//!   inside the data folder, the only place the app may write.

use std::path::PathBuf;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use relm4::ComponentSender;

use crate::app::{App, Msg};
use crate::filters::Filter;

pub fn data_folder() -> Option<PathBuf> {
    std::env::var_os("WORKS_READ_PREVIEW_DATA").map(PathBuf::from)
}

/// Saves a picture of a widget as it is drawn.
fn save(widget: &impl IsA<gtk::Widget>, renderer: &gtk::gsk::Renderer, path: &std::path::Path) {
    let widget = widget.as_ref();
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(
        &snapshot,
        f64::from(widget.width()),
        f64::from(widget.height()),
    );
    let Some(node) = snapshot.to_node() else {
        eprintln!("preview: nothing was drawn for {}", path.display());
        return;
    };
    if let Err(problem) = renderer.render_texture(&node, None).save_to_png(path) {
        eprintln!("preview: {problem}");
    }
}

/// Carries out the steps asked for, then saves the picture and quits.
pub fn after_start(window: &adw::ApplicationWindow, sender: &ComponentSender<App>) {
    let steps = std::env::var("WORKS_READ_PREVIEW_DO").unwrap_or_default();
    let picture = std::env::var_os("WORKS_READ_PREVIEW_PNG").map(PathBuf::from);
    if let Some(path) = std::env::var_os("WORKS_READ_PREVIEW_CSS") {
        match std::fs::read_to_string(&path) {
            Ok(css) => {
                let provider = gtk::CssProvider::new();
                provider.load_from_string(&css);
                gtk::style_context_add_provider_for_display(
                    &gtk::prelude::WidgetExt::display(window),
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_USER,
                );
            }
            Err(problem) => eprintln!("preview: the stylesheet could not be read: {problem}"),
        }
    }
    let mut wait = 600;
    for step in steps.split(',').filter(|step| !step.is_empty()) {
        let (what, value) = step.split_once(':').unwrap_or((step, ""));
        if what == "size" {
            if let Some((w, h)) = value.split_once('x')
                && let (Ok(w), Ok(h)) = (w.parse(), h.parse())
            {
                window.set_default_size(w, h);
            }
            continue;
        }
        if what == "dark" {
            adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
            continue;
        }
        let message = match what {
            "search" => Some(Msg::Search(value.to_owned())),
            "appearance" => value.parse().ok().map(Msg::Appearance),
            "review" => Some(Msg::Filter(Filter::Review(true))),
            // A filter, as chosen in the panel: `filter:kind=film`,
            // `format=audiobook`, `category=Travel`, `rating=4` (0 for
            // not rated), `year=2020`, `nodesc`, `nocat`, `clear`.
            "filter" => {
                let (what, word) = value.split_once('=').unwrap_or((value, ""));
                let filter = match what {
                    "kind" => word.parse().ok().map(|kind| Filter::Kind(Some(kind))),
                    "format" => word.parse().ok().map(|format| Filter::Format(Some(format))),
                    "category" => Some(Filter::Category(Some(word.to_owned()))),
                    "rating" => (word.parse().ok())
                        .and_then(crate::filters::rated)
                        .map(|rated| Filter::Rating(Some(rated))),
                    "year" => (word.parse().ok())
                        .and_then(|year| works_core::Year::new(year).ok())
                        .map(|year| Filter::Year(Some(year))),
                    "nodesc" => Some(Filter::NoDescription(true)),
                    "nocat" => Some(Filter::NoCategories(true)),
                    "clear" => Some(Filter::Clear),
                    _ => None,
                };
                filter.map(Msg::Filter)
            }
            "trash" => Some(Msg::ShowTrash),
            "delete" => Some(Msg::DeleteSelected),
            "chosen" => Some(Msg::ShowPage(crate::app::Page::Chosen)),
            "all" => Some(Msg::ChosenAddShown),
            "sort" => Some(Msg::ChosenSort),
            "add" => Some(Msg::Add),
            "edit" => Some(Msg::Edit),
            "save" => Some(Msg::FormSave),
            "keep" => Some(Msg::FormKeepAsWritten),
            "end" => Some(Msg::PreviewFormEnd),
            // A made-up suggestion on the open form, as the model's
            // answer would show; `used` also takes both parts of it.
            // The form asking for the key, as when the button is
            // pressed with none in use. Never the button itself, which
            // could send a request.
            "needkey" => Some(Msg::PreviewNeedKey(false)),
            "needpass" => Some(Msg::PreviewNeedKey(true)),
            "suggested" => Some(Msg::PreviewSuggested(false)),
            "used" => Some(Msg::PreviewSuggested(true)),
            "publishers" => Some(Msg::ShowPage(crate::app::Page::Publishers)),
            "people" => Some(Msg::ShowPage(crate::app::Page::People)),
            "categories" => Some(Msg::ShowPage(crate::app::Page::Categories)),
            "export" => Some(Msg::ShowPage(crate::app::Page::Export)),
            "key" => Some(Msg::ShowPage(crate::app::Page::Key)),
            // A draft made up here, over the pictures at the paths
            // given, to see the review screen without asking a model.
            "draft" => Some(Msg::PreviewDraft(
                value.split(';').map(std::path::PathBuf::from).collect(),
            )),
            // A made-up key, to see the page as it is with one in use.
            "usekey" => works_keys::ApiKey::new("preview-only".to_owned()).map(Msg::KeyUse),
            "group" => value.parse().ok().map(Msg::PreviewGroup),
            "order" => value.parse().ok().map(Msg::PreviewOrder),
            "select" => value.parse().ok().map(Msg::PreviewSelect),
            "person" => value.parse().ok().map(Msg::PreviewPerson),
            _ => None,
        };
        if let Some(message) = message {
            let sender = sender.clone();
            glib::timeout_add_local_once(Duration::from_millis(wait), move || {
                sender.input(message);
            });
            wait += 400;
        }
    }
    let Some(picture) = picture else { return };
    let window = window.clone();
    glib::timeout_add_local_once(Duration::from_millis(wait + 900), move || {
        let Some(renderer) = window.renderer() else {
            eprintln!("preview: the window has nothing to draw with");
            return window.close();
        };
        // A dialog covers the window, and is what there is to see.
        match window.visible_dialog() {
            Some(dialog) => save(&dialog, &renderer, &picture),
            None => save(&window, &renderer, &picture),
        }
        window.close();
    });
}
