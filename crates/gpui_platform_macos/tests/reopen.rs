// Added to bcui by Mykola Burakov; not part of GPUI.

//! Opens a running app again, the way AppKit tells its delegate. AppKit runs on
//! the main thread only, so there is no test harness, and quitting ends the
//! process: the outcome is the exit code.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod support;

#[cfg(target_os = "macos")]
fn main() {
    if !support::lists_its_test("reopen") {
        macos::main();
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use gpui::{App, Application, AsyncApp};
    use gpui_platform_macos::MacPlatform;
    use objc2::{
        class, msg_send,
        runtime::{AnyObject, Bool},
    };
    use std::{cell::Cell, rc::Rc, time::Duration};

    /// Long enough for AppKit to hide the app.
    const SETTLE: Duration = Duration::from_millis(300);

    fn open_again(has_visible_windows: bool) {
        // SAFETY: called on the main thread, with the types AppKit declares.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = msg_send![app, delegate];
            let _: Bool = msg_send![
                delegate,
                applicationShouldHandleReopen: app,
                hasVisibleWindows: Bool::new(has_visible_windows)
            ];
        }
    }

    pub fn main() {
        let reopened = Rc::new(Cell::new(0));
        let app = Application::with_platform(Rc::new(MacPlatform::new(false)));
        app.on_reopen({
            let reopened = reopened.clone();
            move |_| reopened.set(reopened.get() + 1)
        });
        app.run(move |cx: &mut App| {
            cx.spawn(async move |cx: &mut AsyncApp| {
                cx.background_executor().timer(SETTLE).await;
                open_again(false);
                assert_eq!(reopened.take(), 1, "no window on screen");

                cx.update(|cx| cx.hide());
                cx.background_executor().timer(SETTLE).await;
                open_again(true);
                assert_eq!(reopened.take(), 1, "the app is behind another one");

                println!("test reopen ... ok");
                std::process::exit(0);
            })
            .detach();
        });
    }
}
