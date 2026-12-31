// Added to bcui by Mykola Burakov; not part of GPUI.

//! The answer to AppKit, which asks the app's delegate before the app quits.

use super::get_mac_platform;
use gpui::QuitRequest;
use objc2::{
    class, msg_send,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::NSApplicationTerminateReply;
use std::{cell::RefCell, rc::Rc};

pub(super) type QuitRequested = Rc<RefCell<Box<dyn FnMut(QuitRequest) -> bool>>>;

/// `keyAEQuitReason`, the parameter of a quit Apple event that says why.
const QUIT_REASON: u32 = u32::from_be_bytes(*b"why?");

/// The reasons of logging out, restarting and shutting down: `kAELogOut`,
/// `kAEReallyLogOut`, `kAERestart`, `kAEShutDown`, `kAEShowRestartDialog` and
/// `kAEShowShutdownDialog`.
const SESSION_ENDS: [u32; 6] = [
    u32::from_be_bytes(*b"logo"),
    u32::from_be_bytes(*b"rlgo"),
    u32::from_be_bytes(*b"rest"),
    u32::from_be_bytes(*b"shut"),
    u32::from_be_bytes(*b"rrst"),
    u32::from_be_bytes(*b"rsdn"),
];

fn quit_request(reason: Option<u32>) -> QuitRequest {
    match reason {
        Some(reason) if SESSION_ENDS.contains(&reason) => QuitRequest::SessionEnd,
        _ => QuitRequest::App,
    }
}

/// The reason of the quit Apple event being handled. The Dock and other
/// programs give none.
fn current_reason() -> Option<u32> {
    // SAFETY: documented Foundation methods with the types they declare; every
    // object is checked for nil before it is asked anything.
    unsafe {
        let manager: *mut AnyObject =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: *mut AnyObject = msg_send![manager.as_ref()?, currentAppleEvent];
        let reason: *mut AnyObject =
            msg_send![event.as_ref()?, attributeDescriptorForKeyword: QUIT_REASON];
        let reason = reason.as_ref()?;
        // The code comes as an enumerator or as a type, and each method returns
        // zero for the other kind.
        let enumerator: u32 = msg_send![reason, enumCodeValue];
        let type_code: u32 = msg_send![reason, typeCodeValue];
        [enumerator, type_code].into_iter().find(|code| *code != 0)
    }
}

pub(super) extern "C-unwind" fn should_terminate(
    this: &AnyObject,
    _: Sel,
    _: *mut AnyObject,
) -> NSApplicationTerminateReply {
    // SAFETY: the delegate's platform outlives the run loop that asks it.
    let platform = unsafe { get_mac_platform(this) };
    let callback = {
        let state = platform.0.lock();
        if state.quitting {
            return NSApplicationTerminateReply::TerminateNow;
        }
        state.quit_requested.clone()
    };
    let Some(callback) = callback else {
        return NSApplicationTerminateReply::TerminateNow;
    };
    // The callback can run the event loop, where the system asks again: that
    // question is the one being answered already.
    let agreed = callback
        .try_borrow_mut()
        .is_ok_and(|mut callback| callback(quit_request(current_reason())));
    if agreed {
        NSApplicationTerminateReply::TerminateNow
    } else {
        NSApplicationTerminateReply::TerminateCancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_reasons_of_the_system_end_the_session() {
        for reason in SESSION_ENDS {
            assert_eq!(quit_request(Some(reason)), QuitRequest::SessionEnd);
        }
        let other = u32::from_be_bytes(*b"quia");
        assert_eq!(quit_request(Some(other)), QuitRequest::App);
        assert_eq!(quit_request(None), QuitRequest::App, "the Dock's Quit");
    }

    #[test]
    fn there_is_no_reason_outside_an_apple_event() {
        assert_eq!(current_reason(), None);
    }
}
