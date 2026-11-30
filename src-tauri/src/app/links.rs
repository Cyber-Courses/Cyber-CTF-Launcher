//! Opening a link in the system's browser (or the app registered for its scheme): the sign-in's
//! page, a VM's console that opens as a URL; and a folder in its file manager (the logs, the
//! shared folder). A unit test never opens one: the links and folders it would have opened are
//! kept for it to read, and it can make the opening fail.

use crate::AppHandle;

/// Opens `url` with the app the system has for it.
///
/// # Errors
///
/// No app took it (no browser, a scheme nothing handles): the opener's reason.
#[cfg(not(test))]
pub fn open(app: &AppHandle, url: &str) -> std::result::Result<(), String> {
    use tauri_plugin_opener::OpenerExt as _;
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// A test's opening of `url`: kept for the test, or failed as the test asked.
#[cfg(test)]
pub fn open(_app: &AppHandle, url: &str) -> std::result::Result<(), String> {
    testing::open(url)
}

/// Opens the folder `path` in the system's file manager.
///
/// # Errors
///
/// No file manager took it: the opener's reason.
#[cfg(not(test))]
pub fn open_path(path: &std::path::Path) -> std::result::Result<(), String> {
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| e.to_string())
}

/// A test's opening of folder `path`: kept for the test (as its path), or failed as asked.
#[cfg(test)]
pub fn open_path(path: &std::path::Path) -> std::result::Result<(), String> {
    testing::open(&path.display().to_string())
}

#[cfg(test)]
pub use testing::{fail_opening, opened};

/// What a test's links went to, per test thread.
#[cfg(test)]
mod testing {
    use std::cell::RefCell;

    thread_local! {
        static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static FAILING: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Keeps `url` as opened, unless the test made opening fail.
    pub(super) fn open(url: &str) -> std::result::Result<(), String> {
        if let Some(why) = FAILING.with(|f| f.borrow().clone()) {
            return Err(why);
        }
        OPENED.with(|o| o.borrow_mut().push(url.to_owned()));
        Ok(())
    }

    /// The links this test thread opened, oldest first.
    pub fn opened() -> Vec<String> {
        OPENED.with(|o| o.borrow().clone())
    }

    /// Makes this test thread's openings fail with `why` (none: they work again).
    pub fn fail_opening(why: Option<&str>) {
        FAILING.with(|f| *f.borrow_mut() = why.map(str::to_owned));
    }
}
