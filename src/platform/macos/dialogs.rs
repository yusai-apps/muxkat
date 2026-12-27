use super::frame_window::{Handle, activate_app};
use muxkat_shared::core::branding;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::*;
use objc2_foundation::{NSString, NSURL, ns_string};

fn message(text: &str) -> Option<Retained<NSAlert>> {
    let mtm = MainThreadMarker::new()?;
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(branding::APP_NAME));
    alert.setInformativeText(&NSString::from_str(text));
    activate_app(mtm);
    Some(alert)
}

pub fn alert(_: Option<Handle>, text: &str) {
    if let Some(alert) = message(text) {
        alert.runModal();
    }
}

pub fn confirm(_: Handle, question: &str) -> bool {
    let Some(alert) = message(question) else {
        return false;
    };
    // The first button answers to Return by default, which is too easy to press by accident.
    let yes = alert.addButtonWithTitle(ns_string!("Yes"));
    yes.setKeyEquivalent(ns_string!(""));
    let no = alert.addButtonWithTitle(ns_string!("No"));
    no.setKeyEquivalent(ns_string!("\r"));
    alert.runModal() == NSAlertFirstButtonReturn
}

pub fn pick_app() -> Option<String> {
    let panel = NSOpenPanel::openPanel(MainThreadMarker::new()?);
    panel.setCanChooseFiles(true);
    panel.setAllowsMultipleSelection(false);
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(ns_string!("/Applications"))));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let path = panel.URLs().firstObject()?.path()?;
    Some(path.to_string())
}
