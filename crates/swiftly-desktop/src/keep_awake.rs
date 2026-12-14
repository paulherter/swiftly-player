//! Owns Windows display and system power requests only while playback is active. No power plan is changed.
#![allow(unsafe_code)]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired,
    PowerSetRequest,
};
use windows_sys::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};

/// The request follows playback, independently of fullscreen, focus and the system media controls.
#[derive(Default)]
pub(crate) struct KeepAwake {
    held: WhilePlaying<Request>,
}

impl KeepAwake {
    pub(crate) fn update(&mut self, playing: bool) -> io::Result<()> {
        self.held.update(playing, Request::new)
    }
}

/// Each transition acquires at most once. In particular, redraws must not increment the Windows request counts.
struct WhilePlaying<R> {
    playing: bool,
    request: Option<R>,
}

impl<R> Default for WhilePlaying<R> {
    fn default() -> Self {
        Self {
            playing: false,
            request: None,
        }
    }
}

impl<R> WhilePlaying<R> {
    fn update(&mut self, playing: bool, acquire: impl FnOnce() -> io::Result<R>) -> io::Result<()> {
        if playing == self.playing {
            return Ok(());
        }
        // A failed request is retried on the next playback start, rather than logging an error on every frame.
        self.playing = playing;
        self.request = None;
        if playing {
            self.request = Some(acquire()?);
        }
        Ok(())
    }
}

struct Request(OwnedHandle);

impl Request {
    fn new() -> io::Result<Self> {
        let mut reason: Vec<u16> = format!("Swiftly Player: {}\0", swiftly_l10n::tr("Wiedergabe"))
            .encode_utf16()
            .collect();
        let context = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // SAFETY: context and its null-terminated reason string remain valid for the call; Windows copies the reason.
        let raw = unsafe { PowerCreateRequest(&context) };
        if raw == INVALID_HANDLE_VALUE || raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: PowerCreateRequest returned a new, exclusively owned handle, closed by OwnedHandle.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        // SAFETY: the handle stays alive throughout both calls. SystemRequired is needed in addition to DisplayRequired.
        if unsafe { PowerSetRequest(handle.as_raw_handle(), PowerRequestDisplayRequired) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: as above.
        if unsafe { PowerSetRequest(handle.as_raw_handle(), PowerRequestSystemRequired) } == 0 {
            let error = io::Error::last_os_error();
            // SAFETY: roll back the successful first request before closing its handle.
            unsafe {
                PowerClearRequest(handle.as_raw_handle(), PowerRequestDisplayRequired);
            }
            return Err(error);
        }
        Ok(Self(handle))
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: only fully acquired requests reach this type; its owned handle remains live until after Drop.
        unsafe {
            PowerClearRequest(self.0.as_raw_handle(), PowerRequestDisplayRequired);
            PowerClearRequest(self.0.as_raw_handle(), PowerRequestSystemRequired);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Lease(Rc<Cell<usize>>);
    impl Drop for Lease {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1);
        }
    }

    #[test]
    fn redraws_and_episode_changes_do_not_accumulate_requests() -> io::Result<()> {
        let live = Rc::new(Cell::new(0));
        let acquire = || {
            live.set(live.get() + 1);
            Ok(Lease(Rc::clone(&live)))
        };
        let mut held = WhilePlaying::default();
        held.update(false, acquire)?;
        assert_eq!(live.get(), 0);
        for _ in 0..100 {
            held.update(true, acquire)?;
        }
        assert_eq!(live.get(), 1);
        // Pause, end, sleep timer, failure and closing all make playback inactive.
        held.update(false, acquire)?;
        assert_eq!(live.get(), 0);
        held.update(true, acquire)?;
        assert_eq!(live.get(), 1);
        drop(held);
        assert_eq!(live.get(), 0);
        Ok(())
    }

    #[test]
    fn a_refused_request_is_retried_on_resume() -> io::Result<()> {
        let mut held = WhilePlaying::<()>::default();
        assert!(
            held.update(true, || Err(io::Error::other("refused")))
                .is_err()
        );
        held.update(true, || panic!("must not retry on every frame"))?;
        held.update(false, || panic!("must not acquire while paused"))?;
        held.update(true, || Ok(()))?;
        assert!(held.request.is_some());
        Ok(())
    }

    #[test]
    fn windows_accepts_display_and_system_requests_without_admin() -> io::Result<()> {
        let mut held = KeepAwake::default();
        for _ in 0..10 {
            held.update(true)?;
            held.update(false)?;
        }
        Ok(())
    }
}
