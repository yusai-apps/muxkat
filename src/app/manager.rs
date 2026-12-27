use super::WindowManager;
use std::cell::RefCell;

thread_local! {
    static MANAGER: RefCell<WindowManager> = RefCell::default();
}

pub fn read<R>(f: impl FnOnce(&WindowManager) -> R) -> R {
    MANAGER.with_borrow(f)
}

pub fn snapshot() -> WindowManager {
    read(Clone::clone)
}

pub fn store(manager: WindowManager) {
    MANAGER.set(manager);
}
