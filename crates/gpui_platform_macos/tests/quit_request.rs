// Added to bcui by Mykola Burakov; not part of GPUI.

//! Asks a running app to quit, with the Apple events the Dock and the system
//! send. AppKit runs on the main thread only, so there is no test harness, and
//! it ends the process itself: the outcome is the exit code.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod support;

#[cfg(target_os = "macos")]
fn main() {
    if !support::lists_its_test("quit_request") {
        macos::main();
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use gpui::{App, Application, AsyncApp, QuitRequest};
    use gpui_platform_macos::MacPlatform;
    use objc2::{class, msg_send, runtime::AnyObject};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Duration,
    };

    const fn code(name: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*name)
    }

    /// Long enough for the event loop to handle an event.
    const SETTLE: Duration = Duration::from_millis(300);

    /// Why the app has to quit, in the two forms a quit event can say it.
    enum Reason {
        Enumerator(&'static [u8; 4]),
        TypeCode(&'static [u8; 4]),
    }

    /// Queues a quit Apple event for this process.
    fn send_quit(reason: Option<Reason>) {
        const AUTO_GENERATE_RETURN_ID: i16 = -1;
        const ANY_TRANSACTION_ID: i32 = 0;
        const SEND_NO_REPLY: usize = 1;
        const TIMEOUT_SECONDS: f64 = 1.0;
        // SAFETY: documented Foundation methods with the types they declare.
        unsafe {
            let descriptor = class!(NSAppleEventDescriptor);
            let target: *mut AnyObject =
                msg_send![descriptor, descriptorWithProcessIdentifier: std::process::id() as i32];
            let event: *mut AnyObject = msg_send![
                descriptor,
                appleEventWithEventClass: code(b"aevt"),
                eventID: code(b"quit"),
                targetDescriptor: target,
                returnID: AUTO_GENERATE_RETURN_ID,
                transactionID: ANY_TRANSACTION_ID
            ];
            if let Some(reason) = reason {
                let reason: *mut AnyObject = match reason {
                    Reason::Enumerator(name) => {
                        msg_send![descriptor, descriptorWithEnumCode: code(name)]
                    }
                    Reason::TypeCode(name) => {
                        msg_send![descriptor, descriptorWithTypeCode: code(name)]
                    }
                };
                let _: () = msg_send![
                    event,
                    setAttributeDescriptor: reason,
                    forKeyword: code(b"why?")
                ];
            }
            let mut error: *mut AnyObject = std::ptr::null_mut();
            let _: *mut AnyObject = msg_send![
                event,
                sendEventWithOptions: SEND_NO_REPLY,
                timeout: TIMEOUT_SECONDS,
                error: &mut error
            ];
            if let Some(error) = error.as_ref() {
                let code: isize = msg_send![error, code];
                eprintln!("the quit event was not sent: error {code}");
                std::process::exit(1);
            }
        }
    }

    /// Terminates the app the way AppKit's own Quit menu item does.
    fn terminate() {
        // SAFETY: called on the main thread, where the app runs.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, terminate: std::ptr::null_mut::<AnyObject>()];
        }
    }

    pub fn main() {
        Application::with_platform(Rc::new(MacPlatform::new(false))).run(|cx: &mut App| {
            let requests = Rc::new(RefCell::new(Vec::new()));
            let answer = Rc::new(Cell::new(false));
            let finished = Rc::new(Cell::new(false));

            cx.on_quit_requested({
                let (requests, answer) = (requests.clone(), answer.clone());
                move |request, _| {
                    requests.borrow_mut().push(request);
                    answer.get()
                }
            });
            cx.on_app_quit({
                let finished = finished.clone();
                move |_| {
                    if !finished.get() {
                        eprintln!("the app quit although its answer was no");
                        std::process::exit(1);
                    }
                    println!("test quit_request ... ok");
                    async {}
                }
            })
            .detach();

            cx.spawn(async move |cx: &mut AsyncApp| {
                let settle = async |cx: &mut AsyncApp| {
                    cx.background_executor().timer(SETTLE).await;
                };
                settle(cx).await;

                send_quit(None);
                settle(cx).await;
                assert_eq!(requests.take(), [QuitRequest::App], "from the Dock");

                send_quit(Some(Reason::Enumerator(b"logo")));
                settle(cx).await;
                assert_eq!(requests.take(), [QuitRequest::SessionEnd], "logging out");

                send_quit(Some(Reason::TypeCode(b"rsdn")));
                settle(cx).await;
                assert_eq!(requests.take(), [QuitRequest::SessionEnd], "shutting down");

                cx.update(|_| {
                    terminate();
                    assert!(requests.borrow().is_empty(), "the app is busy");
                });
                settle(cx).await;
                assert_eq!(requests.take(), [QuitRequest::App], "asked once free");

                finished.set(true);
                answer.set(true);
                send_quit(None);
                settle(cx).await;
                eprintln!("the app went on although its answer was yes");
                std::process::exit(1);
            })
            .detach();
        });
    }
}
