use super::frame_window::Handle;
use muxkat_shared::core::menu::MenuItem;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{NSEvent, NSMenu, NSMenuItem};
use objc2_foundation::{NSObject, NSString};
use std::cell::Cell;

define_class!(
    // SAFETY: NSObject has no subclassing requirements and this type does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MuxkatMenuChoice"]
    #[ivars = Cell<Option<usize>>]
    struct Choice;

    unsafe impl NSObjectProtocol for Choice {}

    impl Choice {
        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            self.ivars().set(usize::try_from(item.tag()).ok());
        }
    }
);

impl Choice {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::default());
        unsafe { msg_send![super(this), init] }
    }
}

pub fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    target: Option<&AnyObject>,
    key: &str,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    unsafe { item.setTarget(target) };
    item
}

/// Adds the items to a menu. Each one is tagged with its index.
pub fn fill<A>(menu: &NSMenu, items: &[MenuItem<A>], target: &AnyObject, action: Sel) {
    let mtm = menu.mtm();
    menu.setAutoenablesItems(false);
    for (i, entry) in items.iter().enumerate() {
        if entry.starts_group {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        // An `&` marks the access key on Windows. macOS has none.
        let label = entry.label.replace('&', "");
        let row = item(mtm, &label, Some(action), Some(target), "");
        row.setTag(i as isize);
        row.setEnabled(entry.enabled);
        menu.addItem(&row);
    }
}

/// Shows a menu at the pointer. Returns the chosen action, or `None` if the user dismissed it.
pub fn show<A: Clone>(_: Handle, items: &[MenuItem<A>]) -> Result<Option<A>, String> {
    let mtm = MainThreadMarker::new().ok_or("Menus belong to the main thread.")?;
    let (menu, choice) = (NSMenu::new(mtm), Choice::new(mtm));
    fill(&menu, items, &choice, sel!(choose:));
    menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    let chosen = choice.ivars().get().and_then(|i| items.get(i));
    Ok(chosen.map(|item| item.action.clone()))
}
