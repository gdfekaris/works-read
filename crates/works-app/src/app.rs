//! The window.

use adw::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};
use works_sandbox::Enforced;

/// Which of the limits the app puts on itself at startup the kernel
/// enforces. The Flatpak sandbox holds either way; these are a second
/// wall, and the owner is told when part of it is missing.
pub struct Protections {
    pub files: Enforced,
    pub sockets: bool,
}

impl Protections {
    /// What is missing, for the notice; empty when everything holds.
    fn missing(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        match self.files {
            Enforced::Fully => {}
            // Kernels before Landlock ABI 4 limit files but not ports.
            Enforced::Partly => missing.push("the limit on network ports"),
            Enforced::Not => missing.push("the limits on changing files and on network ports"),
        }
        if !self.sockets {
            missing.push("the filter on kinds of network connection");
        }
        missing
    }

    /// The notice to show, or none when everything holds.
    fn notice(&self) -> Option<String> {
        let missing = self.missing();
        (!missing.is_empty()).then(|| {
            format!(
                "This system does not support some of the app's own protections: {}. \
                 The Flatpak sandbox still applies.",
                missing.join(" and ")
            )
        })
    }
}

/// Whether the app found what it needs to begin.
pub enum Start {
    Ready,
    /// The data folder could not be made or protected; the text says why
    /// and what to try.
    NoDataFolder(String),
}

/// `problem` in full for the owner: what went wrong and, when there is
/// one, what to try.
pub fn explain(problem: &works_core::Error) -> String {
    match problem.next_step() {
        Some(step) => format!("{problem} {step}"),
        None => problem.to_string(),
    }
}

/// What the window is started with.
pub struct Init {
    pub protections: Protections,
    pub start: Start,
}

pub struct App;

impl SimpleComponent for App {
    type Init = Init;
    type Input = ();
    type Output = ();
    type Root = adw::ApplicationWindow;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder()
            .title("works-read")
            .default_width(820)
            .default_height(700)
            .build()
    }

    fn init(
        init: Self::Init,
        window: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let notice = adw::Banner::builder()
            .button_label("_Dismiss")
            .use_markup(false)
            .build();
        if let Some(text) = init.protections.notice() {
            notice.set_title(&text);
            notice.set_revealed(true);
        }
        notice.connect_button_clicked(|banner| banner.set_revealed(false));

        // Text that came from the system, such as a folder's path, is
        // shown as it is, never read as markup.
        let page = match init.start {
            Start::Ready => adw::StatusPage::builder()
                .icon_name("accessories-dictionary-symbolic")
                .title("No Entries Yet")
                .description("Everything you finish reading will be listed here.")
                .build(),
            Start::NoDataFolder(why) => adw::StatusPage::builder()
                .icon_name("dialog-error-symbolic")
                .title("The Reading List Cannot Be Opened")
                .description(gtk::glib::markup_escape_text(&why))
                .build(),
        };
        page.set_vexpand(true);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&notice);
        content.append(&page);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&content));
        window.set_content(Some(&view));

        ComponentParts {
            model: App,
            widgets: (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_is_told_only_what_the_system_lacks() {
        let all = Protections {
            files: Enforced::Fully,
            sockets: true,
        };
        assert_eq!(all.notice(), None);
        let no_ports = Protections {
            files: Enforced::Partly,
            sockets: true,
        };
        let text = no_ports.notice().unwrap();
        assert!(text.contains("the limit on network ports."), "{text}");
        assert!(text.contains("Flatpak sandbox still applies"));
        let neither = Protections {
            files: Enforced::Not,
            sockets: false,
        };
        let text = neither.notice().unwrap();
        assert!(
            text.contains("changing files and on network ports and the filter"),
            "{text}"
        );
    }

    #[test]
    fn a_problem_is_explained_with_its_next_step() {
        let dir = std::env::temp_dir().join(format!("works-app-{}", std::process::id()));
        std::fs::write(&dir, "a file where a folder should be").unwrap();
        let problem = works_core::paths::DataDir::open(&dir.join("inside")).unwrap_err();
        let text = explain(&problem);
        assert!(
            text.starts_with("The app could not make its data folder"),
            "{text}"
        );
        std::fs::remove_file(dir).unwrap();
    }
}
