/// Terminals and coding agents animate a symbol in front of the title while they work, which would
/// change the name several times a second.
pub fn steady_title(title: &str) -> &str {
    let is_symbol = |c: char| c.is_whitespace() || ('\u{2190}'..='\u{2bff}').contains(&c);
    title.trim_start_matches(is_symbol).trim_end()
}

/// What a title says beyond the app's own name, which most apps append to it.
pub fn window_name<'a>(title: &'a str, app: &str) -> Option<&'a str> {
    let title = steady_title(title);
    let name = [" - ", " \u{2013} ", " \u{2014} ", " | "]
        .iter()
        .filter_map(|separator| title.rsplit_once(separator))
        .find(|(_, last)| names_app(last, app))
        .map_or(title, |(name, _)| name.trim_end());
    (!name.is_empty() && !names_app(name, app)).then_some(name)
}

/// A tab or tile's heading and the smaller line under it. The window's own name leads when its app
/// has several windows, because the app's name would not tell them apart.
pub fn window_labels<'a>(
    app: &'a str,
    title: Option<&'a str>,
    several: bool,
) -> (&'a str, Option<&'a str>) {
    match title.and_then(|title| window_name(title, app)) {
        Some(window) if several => (window, Some(app)),
        window => (app, window),
    }
}

fn names_app(text: &str, app: &str) -> bool {
    // Edge puts a zero-width space inside its own name.
    let plain = |s: &str| s.replace('\u{200b}', "").trim().to_lowercase();
    let (text, app) = (plain(text), plain(app));
    text == app || (!app.is_empty() && text.ends_with(&format!(" {app}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_named_by_what_its_title_adds_to_the_app() {
        for (title, app, expected) in [
            (
                "Disable Copilot \u{2014} Claude",
                "Claude",
                Some("Disable Copilot"),
            ),
            (
                "main.rs - muxkat - Visual Studio Code",
                "Visual Studio Code",
                Some("main.rs - muxkat"),
            ),
            (
                "Docs - Work - Microsoft\u{200b} Edge",
                "Microsoft Edge",
                Some("Docs - Work"),
            ),
            ("Rust \u{2014} Mozilla Firefox", "Firefox", Some("Rust")),
            ("Reset - Password", "Word", Some("Reset - Password")),
            ("C:\\Projects", "Terminal", Some("C:\\Projects")),
            (
                "\u{3010}重要\u{3011}会議",
                "Notion",
                Some("\u{3010}重要\u{3011}会議"),
            ),
            ("ChatGPT", "ChatGPT", None),
            ("", "Slack", None),
        ] {
            assert_eq!(window_name(title, app), expected, "{title}");
        }
    }

    #[test]
    fn an_animated_status_symbol_does_not_change_the_name() {
        for symbol in ["", "\u{2733} ", "\u{2802} ", "\u{2810} ", "\u{25cf} "] {
            let title = format!("{symbol}Fix the parser");
            assert_eq!(window_name(&title, "Terminal"), Some("Fix the parser"));
        }
        assert_eq!(window_name("\u{2733} ", "Terminal"), None);
    }

    #[test]
    fn the_window_name_leads_only_when_the_app_has_several_windows() {
        let title = Some("Inbox - Chrome");
        let labels = |title, several| window_labels("Chrome", title, several);
        assert_eq!(labels(title, true), ("Inbox", Some("Chrome")));
        assert_eq!(labels(title, false), ("Chrome", Some("Inbox")));
        assert_eq!(labels(Some("Chrome"), true), ("Chrome", None));
        assert_eq!(labels(None, true), ("Chrome", None));
    }
}
