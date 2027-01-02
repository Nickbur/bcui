// Added to bcui by Mykola Burakov; not part of GPUI.

//! Shows Win32 windows as native views of a GPUI window, and checks where they end up and which
//! window gets the mouse and the keyboard.
//!
//! The tests send the messages that user input causes instead of making the input, so they leave
//! the mouse and the keyboard of whoever runs them alone. Each test runs an app of its own, which
//! takes the thread it is on. A failed assertion ends the process, because the app runs inside a
//! window procedure.

#![cfg(target_os = "windows")]

use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use futures::channel::oneshot;
use gpui::{
    App, Application, AsyncApp, Bounds, Context, FocusHandle, Focusable as _, KeyBinding,
    NativeView, Pixels, Render, Window, WindowBounds, WindowHandle, WindowOptions, actions, div,
    point, prelude::*, px, size,
};
use gpui_platform_windows::WindowsPlatform;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{ClientToScreen, GetWindowRgnBox, RGN_ERROR, ScreenToClient, ValidateRect},
        UI::{
            Input::KeyboardAndMouse::{
                GetFocus, GetKeyboardState, IsWindowEnabled, SetFocus, SetKeyboardState,
                VIRTUAL_KEY, VK_F5, VK_F6, VK_PACKET, VK_SHIFT,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

actions!(native_views_test, [Reserved, Ordinary]);

/// The class of the windows that the tests show as native views.
const VIEW_CLASS: PCWSTR = w!("bcui test view");

/// How long a test waits for something before it fails.
const PATIENCE: Duration = Duration::from_secs(10);

thread_local! {
    /// The keys that the windows of this thread received.
    static KEYS: RefCell<Vec<(HWND, VIRTUAL_KEY)>> = const { RefCell::new(Vec::new()) };
    /// How often the windows of this thread were asked to paint.
    static PAINTS: Cell<usize> = const { Cell::new(0) };
}

unsafe extern "system" fn view_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_KEYDOWN => KEYS.with_borrow_mut(|keys| keys.push((hwnd, VIRTUAL_KEY(wparam.0 as u16)))),
        WM_PAINT => PAINTS.set(PAINTS.get() + 1),
        _ => {}
    }
    // SAFETY: The message is passed on as it came.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates a window on this thread. Without a parent it is hidden.
fn create_window(parent: Option<HWND>) -> HWND {
    let class = WNDCLASSW {
        lpfnWndProc: Some(view_procedure),
        lpszClassName: VIEW_CLASS,
        ..Default::default()
    };
    let style = match parent {
        Some(_) => WS_CHILD | WS_VISIBLE,
        None => WS_POPUP,
    };
    // SAFETY: The class has a procedure that lives as long as the process. Registering it again
    // changes nothing.
    unsafe {
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            VIEW_CLASS,
            None,
            style,
            0,
            0,
            1000,
            1000,
            parent,
            None,
            None::<HINSTANCE>,
            None,
        )
    }
    .expect("creating a window")
}

/// Creates a window on a thread that handles its messages until the process ends.
async fn create_window_on_another_thread(cx: &mut AsyncApp, parent: Option<HWND>) -> HWND {
    let parent = parent.map(|parent| parent.0 as usize);
    let (sender, mut receiver) = oneshot::channel();
    thread::spawn(move || {
        let window = create_window(parent.map(|parent| HWND(parent as _)));
        sender.send(window.0 as usize).expect("the test waits");
        let mut msg = MSG::default();
        // SAFETY: `msg` is a live local.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            // SAFETY: As above.
            unsafe { DispatchMessageW(&msg) };
        }
    });
    // Windows tells the parent of its new child, so this thread has to go on handling messages.
    let mut window = None;
    until(cx, "a window of another thread", |_| {
        window = receiver.try_recv().expect("the other thread made a window");
        window.is_some()
    })
    .await;
    HWND(window.expect("the wait is over") as _)
}

/// Waits until `is_so`, which it asks between the app's own work.
async fn until(cx: &mut AsyncApp, what: &str, mut is_so: impl FnMut(&mut AsyncApp) -> bool) {
    let started = Instant::now();
    while !is_so(cx) {
        assert!(started.elapsed() < PATIENCE, "waited in vain: {what}");
        cx.background_executor()
            .timer(Duration::from_millis(5))
            .await;
    }
}

fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

struct ShownView {
    view: NativeView,
    area: Bounds<Pixels>,
    clip: Bounds<Pixels>,
}

/// The content of the GPUI window: native views from back to front, and an element that can cover
/// a part of them.
struct Page {
    views: Vec<ShownView>,
    cover: Option<Bounds<Pixels>>,
    other_focus: FocusHandle,
    reserved: usize,
    ordinary: usize,
    renders: usize,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let place = |area: Bounds<Pixels>| {
            div()
                .absolute()
                .left(area.left())
                .top(area.top())
                .w(area.size.width)
                .h(area.size.height)
        };
        div()
            .size_full()
            .relative()
            .on_action(cx.listener(|this, _: &Reserved, _, _| this.reserved += 1))
            .on_action(cx.listener(|this, _: &Ordinary, _, _| this.ordinary += 1))
            .child(div().track_focus(&self.other_focus))
            .children(self.views.iter().map(|shown| {
                let mut inside = shown.area;
                inside.origin -= shown.clip.origin;
                place(shown.clip)
                    .overflow_hidden()
                    .child(place(inside).child(shown.view.clone()))
            }))
            .children(self.cover.map(|cover| place(cover).occlude()))
    }
}

/// The GPUI window of a test.
#[derive(Clone, Copy)]
struct Stage {
    page: WindowHandle<Page>,
    hwnd: HWND,
    scale: f32,
}

/// Opens a GPUI window and runs `test` with it.
fn run(test: impl AsyncFnOnce(Stage, &mut AsyncApp) + 'static) {
    let finished = Rc::new(Cell::new(false));
    let platform = WindowsPlatform::new(false).expect("starting the platform");
    Application::with_platform(Rc::new(platform)).run({
        let finished = finished.clone();
        move |cx: &mut App| {
            cx.bind_keys([
                KeyBinding::new("f5", Reserved, None),
                KeyBinding::new("f6", Ordinary, None),
            ]);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(area(100., 100., 400., 300.))),
                focus: false,
                ..Default::default()
            };
            let page = cx.open_window(options, |_, cx| {
                cx.new(|cx| Page {
                    views: Vec::new(),
                    cover: None,
                    other_focus: cx.focus_handle(),
                    reserved: 0,
                    ordinary: 0,
                    renders: 0,
                })
            });
            cx.spawn(async move |cx: &mut AsyncApp| {
                let page = page.await.expect("opening a window");
                let stage = page
                    .update(cx, |_, window, _| {
                        let handle = HasWindowHandle::window_handle(window)
                            .expect("the window has a handle");
                        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                            panic!("a window of Windows has a Win32 handle");
                        };
                        Stage {
                            page,
                            hwnd: HWND(handle.hwnd.get() as _),
                            scale: window.scale_factor(),
                        }
                    })
                    .expect("the window is open");
                test(stage, cx).await;
                finished.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
    });
    assert!(finished.get(), "the app quit before the test was over");
}

impl Stage {
    fn update<R>(
        &self,
        cx: &mut AsyncApp,
        update: impl FnOnce(&mut Page, &mut Window, &mut Context<Page>) -> R,
    ) -> R {
        self.page
            .update(cx, |page, window, cx| {
                cx.notify();
                update(page, window, cx)
            })
            .expect("the window is open")
    }

    /// Waits until the page has been rendered once more, and its frame drawn.
    async fn next_frame(&self, cx: &mut AsyncApp) {
        let before = self.update(cx, |page, _, _| page.renders);
        until(cx, "another frame", |cx| {
            self.page
                .read_with(cx, |page, _| page.renders > before)
                .expect("the window is open")
        })
        .await;
    }

    fn attach(&self, cx: &mut AsyncApp, hwnd: HWND) -> Result<NativeView> {
        let view = NonNull::new(hwnd.0).expect("a window has a handle");
        // SAFETY: `hwnd` is a live window that the test never destroys.
        self.update(cx, |_, window, cx| unsafe {
            NativeView::new(view, window, cx)
        })
    }

    /// Makes a native view and waits until the window shows it.
    async fn show_view(&self, cx: &mut AsyncApp, area: Bounds<Pixels>) -> HWND {
        let hwnd = create_window(None);
        let view = self.attach(cx, hwnd).expect("attaching the view");
        assert_eq!(self.placement(hwnd), None, "hidden until it is painted");
        self.update(cx, |page, _, _| {
            page.views.push(ShownView {
                view,
                area,
                clip: area,
            });
        });
        self.until_placed(cx, hwnd, Some(area)).await;
        hwnd
    }

    /// An area in device pixels.
    fn device(&self, area: Bounds<Pixels>) -> RECT {
        let scaled = |length: Pixels| (f32::from(length) * self.scale).round() as i32;
        RECT {
            left: scaled(area.left()),
            top: scaled(area.top()),
            right: scaled(area.right()),
            bottom: scaled(area.bottom()),
        }
    }

    /// Where a window is in the GPUI window, if it shows.
    fn placement(&self, hwnd: HWND) -> Option<RECT> {
        let mut rect = RECT::default();
        // SAFETY: These read window handles and write to live locals.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return None;
            }
            GetWindowRect(hwnd, &mut rect).expect("the window is alive");
        }
        let [left, top] = self.from_screen(rect.left, rect.top);
        let [right, bottom] = self.from_screen(rect.right, rect.bottom);
        Some(RECT {
            left,
            top,
            right,
            bottom,
        })
    }

    async fn until_placed(&self, cx: &mut AsyncApp, hwnd: HWND, area: Option<Bounds<Pixels>>) {
        let expected = area.map(|area| self.device(area));
        until(cx, &format!("a view at {expected:?}"), |_| {
            self.placement(hwnd) == expected
        })
        .await;
    }

    fn from_screen(&self, x: i32, y: i32) -> [i32; 2] {
        let mut position = POINT { x, y };
        // SAFETY: `position` is a live local.
        assert!(unsafe { ScreenToClient(self.hwnd, &mut position) }.as_bool());
        [position.x, position.y]
    }

    /// A position in the GPUI window, in device pixels.
    fn position(&self, x: f32, y: f32) -> POINT {
        POINT {
            x: (x * self.scale) as i32,
            y: (y * self.scale) as i32,
        }
    }

    /// The frontmost window inside the GPUI window at a position.
    fn front_at(&self, x: f32, y: f32) -> HWND {
        // SAFETY: This only reads the window handle.
        unsafe { ChildWindowFromPointEx(self.hwnd, self.position(x, y), CWP_SKIPINVISIBLE) }
    }

    /// Asks a view whether the mouse at a position is its own, as Windows does.
    fn takes_mouse(&self, view: HWND, x: f32, y: f32) -> bool {
        let mut position = self.position(x, y);
        // SAFETY: `position` is a live local, and the message carries no pointers.
        let answer = unsafe {
            assert!(ClientToScreen(self.hwnd, &mut position).as_bool());
            SendMessageW(view, WM_NCHITTEST, None, Some(packed(position)))
        };
        match answer.0 {
            answer if answer == HTCLIENT as isize => true,
            answer if answer == HTTRANSPARENT as isize => false,
            answer => panic!("an unexpected part of the view: {answer}"),
        }
    }

    /// Tells the GPUI window of something that happened to a window inside it.
    fn notify_parent(&self, event: u32, x: f32, y: f32) {
        // SAFETY: The message carries no pointers.
        unsafe {
            SendMessageW(
                self.hwnd,
                WM_PARENTNOTIFY,
                Some(WPARAM(event as usize)),
                Some(packed(self.position(x, y))),
            )
        };
    }

    fn focus_view(&self, cx: &mut AsyncApp, index: usize) {
        self.update(cx, |page, window, cx| {
            let handle = page.views[index].view.focus_handle(cx);
            window.focus(&handle, cx);
        });
    }

    fn focus_page(&self, cx: &mut AsyncApp) {
        self.update(cx, |page, window, cx| window.focus(&page.other_focus, cx));
    }

    /// Puts the GPUI window where the mouse is, above every other window.
    fn move_under_cursor(&self, x: f32, y: f32) {
        let inside = self.position(x, y);
        let mut frame = RECT::default();
        let mut cursor = POINT::default();
        let mut client = POINT::default();
        // SAFETY: These read window handles and write to live locals.
        unsafe {
            GetCursorPos(&mut cursor).expect("there is a cursor");
            GetWindowRect(self.hwnd, &mut frame).expect("the window is alive");
            assert!(ClientToScreen(self.hwnd, &mut client).as_bool());
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                cursor.x - inside.x - (client.x - frame.left),
                cursor.y - inside.y - (client.y - frame.top),
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .expect("moving the window");
        }
    }
}

fn packed(position: POINT) -> LPARAM {
    LPARAM(((position.y as u16 as isize) << 16) | position.x as u16 as isize)
}

/// The window of this thread that has the keyboard.
fn focused() -> HWND {
    // SAFETY: This has no requirements.
    unsafe { GetFocus() }
}

fn give_keyboard_to(hwnd: HWND) {
    // SAFETY: `hwnd` is a live window of this thread.
    unsafe { SetFocus(Some(hwnd)) }.expect("moving the keyboard");
}

fn press(hwnd: HWND, key: VIRTUAL_KEY) {
    // SAFETY: The message carries no pointers.
    unsafe { PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(1)) }
        .expect("posting a key");
}

fn received(hwnd: HWND, key: VIRTUAL_KEY) -> bool {
    KEYS.with_borrow(|keys| keys.contains(&(hwnd, key)))
}

#[test]
fn a_view_is_where_its_element_is() {
    run(async |stage, cx| {
        let view = stage.show_view(cx, area(40., 20., 120., 80.)).await;
        // SAFETY: These only read the window handle.
        unsafe {
            assert_eq!(GetParent(view).ok(), Some(stage.hwnd));
            let style = GetWindowLongPtrW(view, GWL_STYLE) as u32;
            assert_eq!(style & (WS_CHILD | WS_POPUP).0, WS_CHILD.0);
        }

        let moved = area(80., 60., 200., 100.);
        stage.update(cx, |page, _, _| {
            page.views[0].area = moved;
            page.views[0].clip = moved;
        });
        stage.until_placed(cx, view, Some(moved)).await;

        let visible_part = || {
            let mut part = RECT::default();
            // SAFETY: `part` is a live local.
            let kind = unsafe { GetWindowRgnBox(view, &mut part) };
            (kind != RGN_ERROR).then_some(part)
        };
        assert_eq!(visible_part(), None, "nothing clips it");
        stage.update(cx, |page, _, _| {
            page.views[0].clip = area(100., 80., 60., 40.);
        });
        let part = Some(stage.device(area(20., 20., 60., 40.)));
        until(cx, "a clipped view", |_| visible_part() == part).await;
        assert_eq!(stage.placement(view), Some(stage.device(moved)));
        stage.update(cx, |page, _, _| page.views[0].clip = moved);
        until(cx, "a view in full", |_| visible_part().is_none()).await;

        let taken_out = stage.update(cx, |page, _, _| page.views.remove(0));
        stage.until_placed(cx, view, None).await;
        stage.update(cx, |page, _, _| page.views.push(taken_out));
        stage.until_placed(cx, view, Some(moved)).await;

        stage.update(cx, |page, _, _| page.views.clear());
        stage.until_placed(cx, view, None).await;
        // SAFETY: This only reads the window handle.
        assert!(
            unsafe { IsWindow(Some(view)) }.as_bool(),
            "a dropped view belongs to whoever made its window"
        );
    });
}

#[test]
fn a_view_painted_later_is_in_front() {
    run(async |stage, cx| {
        let back = stage.show_view(cx, area(40., 40., 120., 80.)).await;
        let front = stage.show_view(cx, area(80., 60., 120., 80.)).await;
        assert_eq!(stage.front_at(100., 80.), front);
        assert_eq!(stage.front_at(50., 50.), back);

        stage.update(cx, |page, _, _| page.views.reverse());
        until(cx, "the other order", |_| stage.front_at(100., 80.) == back).await;
        assert_eq!(stage.front_at(180., 120.), front);
    });
}

#[test]
fn the_mouse_reaches_a_view_where_nothing_covers_it() {
    run(async |stage, cx| {
        let view = stage.show_view(cx, area(40., 40., 200., 100.)).await;
        assert!(stage.takes_mouse(view, 60., 60.));
        assert!(stage.takes_mouse(view, 200., 100.));

        stage.update(cx, |page, _, _| {
            page.cover = Some(area(40., 40., 80., 100.))
        });
        until(cx, "a covered view", |_| !stage.takes_mouse(view, 60., 60.)).await;
        assert!(stage.takes_mouse(view, 200., 100.));

        stage.update(cx, |page, _, _| page.cover = None);
        until(cx, "an uncovered view", |_| {
            stage.takes_mouse(view, 60., 60.)
        })
        .await;
    });
}

#[test]
fn a_mouse_press_on_a_view_focuses_it() {
    run(async |stage, cx| {
        let view = stage.show_view(cx, area(40., 40., 120., 80.)).await;
        give_keyboard_to(stage.hwnd);
        stage.focus_page(cx);

        stage.notify_parent(WM_LBUTTONDOWN, 300., 200.);
        stage.notify_parent(WM_CREATE, 60., 60.);
        stage.next_frame(cx).await;
        assert_eq!(focused(), stage.hwnd, "no press on the view so far");

        stage.notify_parent(WM_LBUTTONDOWN, 60., 60.);
        until(cx, "the keyboard in the view", |_| focused() == view).await;
        stage.update(cx, |page, window, cx| {
            assert!(page.views[0].view.focus_handle(cx).is_focused(window));
        });
    });
}

#[test]
fn the_keyboard_follows_the_focus() {
    run(async |stage, cx| {
        let view = stage.show_view(cx, area(40., 40., 120., 80.)).await;
        give_keyboard_to(stage.hwnd);

        stage.focus_view(cx, 0);
        until(cx, "the keyboard in the view", |_| focused() == view).await;
        give_keyboard_to(stage.hwnd);
        assert_eq!(focused(), view, "the window hands the keyboard on");

        stage.focus_page(cx);
        until(cx, "the keyboard in the window", |_| {
            focused() == stage.hwnd
        })
        .await;

        // A child window that isn't a native view keeps the keyboard: the focus of GPUI says
        // nothing about it.
        let stranger = create_window(Some(stage.hwnd));
        give_keyboard_to(stranger);
        stage.update(cx, |_, window, cx| window.blur(cx));
        stage.next_frame(cx).await;
        assert_eq!(focused(), stranger);

        // A window inside the view keeps the keyboard it took when it was clicked.
        let inside = create_window(Some(view));
        give_keyboard_to(inside);
        stage.focus_view(cx, 0);
        stage.next_frame(cx).await;
        assert_eq!(focused(), inside);

        let taken_out = stage.update(cx, |page, _, _| page.views.remove(0));
        stage.until_placed(cx, view, None).await;
        drop(taken_out);
        until(cx, "the keyboard back from a dropped view", |_| {
            focused() == stage.hwnd
        })
        .await;
    });
}

#[test]
fn a_view_gets_every_key_but_the_reserved_ones() {
    run(async |stage, cx| {
        let view = stage.show_view(cx, area(40., 40., 120., 80.)).await;
        give_keyboard_to(stage.hwnd);
        stage.update(cx, |page, _, _| {
            page.views[0].view.reserve_action::<Reserved>()
        });
        stage.focus_view(cx, 0);
        until(cx, "the keyboard in the view", |_| focused() == view).await;
        stage.next_frame(cx).await;

        press(view, VK_F5);
        until(cx, "the reserved action", |cx| {
            stage.update(cx, |page, _, _| page.reserved == 1)
        })
        .await;
        for key in [VK_F6, VK_PACKET] {
            press(view, key);
            until(cx, "a key in the view", |_| received(view, key)).await;
        }
        assert!(!received(view, VK_F5));
        assert_eq!(stage.update(cx, |page, _, _| page.ordinary), 0);

        // A child window that isn't a native view has its keys to itself.
        let stranger = create_window(Some(stage.hwnd));
        press(stranger, VK_F5);
        until(cx, "a key in the other window", |_| {
            received(stranger, VK_F5)
        })
        .await;
        assert_eq!(stage.update(cx, |page, _, _| page.reserved), 1);

        // A modifier is the view's as well, and GPUI still knows that it is down.
        let mut keys = [0; 256];
        // SAFETY: The array is as large as the two functions want it.
        unsafe {
            GetKeyboardState(&mut keys).expect("reading the keyboard");
            keys[VK_SHIFT.0 as usize] = 0x80;
            SetKeyboardState(&keys).expect("holding shift");
        }
        press(view, VK_SHIFT);
        until(cx, "shift in the view", |_| received(view, VK_SHIFT)).await;
        assert!(stage.update(cx, |_, window, _| window.modifiers().shift));
    });
}

/// A window of another thread answers Windows itself, without asking the view around it.
#[test]
fn a_covered_view_keeps_the_mouse_from_windows_of_other_threads() {
    run(async |stage, cx| {
        let place = area(40., 40., 200., 160.);
        let view = stage.show_view(cx, place).await;
        create_window_on_another_thread(cx, Some(view)).await;
        // SAFETY: This only reads the window handle.
        let takes_input = || unsafe { IsWindowEnabled(view) }.as_bool();
        let under_cursor = |cx: &mut AsyncApp, cover: Option<Bounds<Pixels>>| {
            stage.update(cx, |page, _, _| page.cover = cover);
        };

        // The window goes to the cursor again each time, in case someone moves the mouse.
        under_cursor(cx, Some(place));
        until(cx, "a view without the mouse", |_| {
            stage.move_under_cursor(120., 120.);
            !takes_input()
        })
        .await;
        under_cursor(cx, None);
        until(cx, "a view with the mouse", |_| {
            stage.move_under_cursor(120., 120.);
            takes_input()
        })
        .await;

        under_cursor(cx, Some(place));
        until(cx, "a view without the mouse again", |_| {
            stage.move_under_cursor(120., 120.);
            !takes_input()
        })
        .await;
        until(cx, "a view the mouse has left", |_| {
            stage.move_under_cursor(300., 250.);
            takes_input()
        })
        .await;

        until(cx, "a view to drop", |_| {
            stage.move_under_cursor(120., 120.);
            !takes_input()
        })
        .await;
        stage.update(cx, |page, _, _| page.views.clear());
        until(cx, "a dropped view that takes input", |_| takes_input()).await;
    });
}

#[test]
fn views_paint_when_the_window_shows_again() {
    run(async |stage, cx| {
        let view = stage.show_view(cx, area(40., 40., 120., 80.)).await;
        // Windows asks most views to paint here, but not all of them. Without its request only
        // the one of GPUI is left.
        // SAFETY: Both windows are alive.
        unsafe {
            _ = ShowWindow(stage.hwnd, SW_HIDE);
            _ = ShowWindow(stage.hwnd, SW_SHOWNA);
            assert!(ValidateRect(Some(view), None).as_bool());
        }
        PAINTS.set(0);
        until(cx, "a painted view", |_| PAINTS.get() > 0).await;
    });
}

#[test]
fn a_window_of_another_thread_is_refused() {
    run(async |stage, cx| {
        let stranger = create_window_on_another_thread(cx, None).await;
        assert!(stage.attach(cx, stranger).is_err());
        // SAFETY: This only reads the window handle.
        assert!(unsafe { GetAncestor(stranger, GA_PARENT) } != stage.hwnd);
    });
}

#[test]
fn views_need_direct_composition() {
    // SAFETY: nextest runs each test in a process of its own, and no other thread has started.
    unsafe { std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1") };
    run(async |stage, cx| {
        let hwnd = create_window(None);
        assert!(stage.attach(cx, hwnd).is_err());
        // SAFETY: This only reads the window handle.
        assert!(unsafe { GetAncestor(hwnd, GA_PARENT) } != stage.hwnd);
    });
}
