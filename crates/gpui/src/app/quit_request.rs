// Added to bcui by Mykola Burakov; not part of GPUI.

//! Quitting that is asked for from outside the app: from the Dock, by another
//! program, or by logging out.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use crate::App;

/// How often a request that found the app busy looks whether it is free again.
const RETRY_INTERVAL: Duration = Duration::from_millis(50);

/// Who asks a running app to quit. See [`App::on_quit_requested`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuitRequest {
    /// This app alone has to quit: Quit in the Dock's menu, or another program.
    App,
    /// The person logs out, restarts or shuts down the computer.
    SessionEnd,
}

impl App {
    /// Registers the answer to a request to quit that comes from outside the
    /// app. The app quits if `callback` returns true. Otherwise it goes on
    /// running, and a request that ends the session stops the log out, the
    /// restart or the shutdown; `callback` then asks the person whatever there
    /// is to ask and calls [`App::quit`] itself.
    ///
    /// Without a callback every request is granted. [`App::quit`] never asks,
    /// and a second registration replaces the first.
    ///
    /// The system wants its answer at once. While it holds the app, as with a
    /// native menu open, the answer is no, and `callback` runs as soon as the
    /// app is free: if it returns true then, the app quits after all.
    ///
    /// Only macOS asks so far.
    pub fn on_quit_requested(&self, callback: impl FnMut(QuitRequest, &mut App) -> bool + 'static) {
        let app = self.this.clone();
        let foreground_executor = self.foreground_executor.clone();
        let background_executor = self.background_executor.clone();
        let callback = Rc::new(RefCell::new(callback));
        let waiting = Rc::new(Cell::new(false));

        self.platform.on_quit_requested(Box::new(move |request| {
            let Some(cell) = app.upgrade() else {
                return true;
            };
            if let Ok(mut cx) = cell.try_borrow_mut() {
                return cx.update(|cx| (callback.borrow_mut())(request, cx));
            }
            if waiting.replace(true) {
                return false;
            }

            let app = app.clone();
            let background_executor = background_executor.clone();
            let callback = callback.clone();
            let waiting = waiting.clone();
            foreground_executor
                .spawn(async move {
                    loop {
                        background_executor.timer(RETRY_INTERVAL).await;
                        let Some(cell) = app.upgrade() else {
                            return;
                        };
                        let Ok(mut cx) = cell.try_borrow_mut() else {
                            continue;
                        };
                        waiting.set(false);
                        if cx.update(|cx| (callback.borrow_mut())(request, cx)) {
                            cx.quit();
                        }
                        return;
                    }
                })
                .detach();
            false
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TestAppContext;

    /// Registers an answer that can be changed, and returns it with the
    /// requests it was given.
    fn answer_with(
        cx: &mut TestAppContext,
        answer: bool,
    ) -> (Rc<Cell<bool>>, Rc<RefCell<Vec<QuitRequest>>>) {
        let answer = Rc::new(Cell::new(answer));
        let requests = Rc::new(RefCell::new(Vec::new()));
        cx.update(|cx| {
            let (answer, requests) = (answer.clone(), requests.clone());
            cx.on_quit_requested(move |request, _| {
                requests.borrow_mut().push(request);
                answer.get()
            });
        });
        (answer, requests)
    }

    #[gpui::test]
    fn an_app_without_an_answer_quits(cx: &mut TestAppContext) {
        assert!(cx.simulate_quit_request(QuitRequest::App));
        assert!(cx.simulate_quit_request(QuitRequest::SessionEnd));
    }

    #[gpui::test]
    fn the_callback_decides_and_knows_who_asks(cx: &mut TestAppContext) {
        let (answer, requests) = answer_with(cx, false);
        assert!(!cx.simulate_quit_request(QuitRequest::App));
        answer.set(true);
        assert!(cx.simulate_quit_request(QuitRequest::SessionEnd));
        assert_eq!(
            *requests.borrow(),
            [QuitRequest::App, QuitRequest::SessionEnd]
        );
    }

    #[gpui::test]
    fn what_the_callback_changes_is_seen_at_once(cx: &mut TestAppContext) {
        struct Asked;
        impl crate::Global for Asked {}

        cx.update(|cx| {
            cx.on_quit_requested(|_, cx| {
                cx.defer(|cx| cx.set_global(Asked));
                false
            })
        });
        assert!(!cx.simulate_quit_request(QuitRequest::App));
        cx.update(|cx| assert!(cx.has_global::<Asked>()));
    }

    #[gpui::test]
    fn a_request_to_a_busy_app_waits_and_is_asked_once(cx: &mut TestAppContext) {
        let (_, requests) = answer_with(cx, false);
        let system = cx.clone();
        cx.update(|_| {
            assert!(!system.simulate_quit_request(QuitRequest::App));
            assert!(!system.simulate_quit_request(QuitRequest::App));
        });
        assert!(requests.borrow().is_empty(), "the app was busy");

        cx.executor().advance_clock(RETRY_INTERVAL);
        assert_eq!(*requests.borrow(), [QuitRequest::App]);

        cx.executor().advance_clock(RETRY_INTERVAL * 4);
        assert_eq!(requests.borrow().len(), 1, "nothing asks again");
        assert!(!cx.simulate_quit_request(QuitRequest::App));
        assert_eq!(requests.borrow().len(), 2, "the next request is new");
    }

    #[gpui::test]
    fn a_busy_app_quits_once_it_is_free_and_agrees(cx: &mut TestAppContext) {
        let (_, requests) = answer_with(cx, true);
        let system = cx.clone();
        cx.update(|_| assert!(!system.simulate_quit_request(QuitRequest::App)));
        assert_eq!(cx.quit_count(), 0);

        cx.executor().advance_clock(RETRY_INTERVAL);
        assert_eq!(requests.borrow().len(), 1);
        assert_eq!(cx.quit_count(), 1);
    }
}
