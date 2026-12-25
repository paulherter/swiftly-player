//! Whether the system asks for less motion: "Animation effects" of Windows (`SPI_GETCLIENTAREAANIMATION`), and on Linux
//! `enable-animations` of `org.gnome.desktop.interface`, read through the settings portal. It is read at the start and
//! again at every change. Whatever goes wrong here leaves the motion on.

/// Takes `true` (less motion) or `false`; returns `false` when the app is gone.
pub type Report = Box<dyn Fn(bool) -> bool + Send>;

/// The system's answer, where it can be had at once (Windows). Elsewhere [`watch`] reports it.
pub fn reduced() -> bool {
    #[cfg(windows)]
    {
        win::reduced()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Reports every change of the setting (and on Linux its first value) to `report`.
pub fn watch(window: &winit::window::Window, report: Report) {
    #[cfg(windows)]
    win::watch(window, report);
    #[cfg(target_os = "linux")]
    {
        let _ = window;
        portal::watch(report);
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (window, report);
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use super::Report;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GWLP_WNDPROC, SPI_GETCLIENTAREAANIMATION,
        SetWindowLongPtrW, SystemParametersInfoW, WM_SETTINGCHANGE, WNDPROC,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    static REPORT: OnceLock<Mutex<Report>> = OnceLock::new();
    /// The window procedure [`procedure`] stands in front of.
    static NEXT: AtomicIsize = AtomicIsize::new(0);

    pub(super) fn reduced() -> bool {
        let mut on: i32 = 1;
        // SAFETY: the call writes one BOOL into `on`.
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut on as *mut i32).cast(),
                0,
            )
        };
        read != 0 && on == 0
    }

    /// winit does not pass `WM_SETTINGCHANGE` on, so a procedure of our own reads it before winit's.
    pub(super) fn watch(window: &winit::window::Window, report: Report) {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return;
        };
        if REPORT.set(Mutex::new(report)).is_err() {
            return;
        }
        let ours: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = procedure;
        // SAFETY: the handle belongs to a live window of this thread; `procedure` hands every message on, and until
        // `NEXT` is stored (no message is dispatched in between) it falls back to the system's procedure.
        let next = unsafe {
            SetWindowLongPtrW(
                h.hwnd.get() as HWND,
                GWLP_WNDPROC,
                ours as *const () as isize,
            )
        };
        NEXT.store(next, Ordering::Release);
    }

    /// SAFETY: only the system calls it, as the procedure of the window [`watch`] put it in front of, with that window's
    /// own message. It reads none of the pointers a message may carry; every message goes on as it came.
    unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if message == WM_SETTINGCHANGE
            && let Some(report) = REPORT.get().and_then(|r| r.lock().ok())
        {
            (*report)(reduced());
        }
        let next = NEXT.load(Ordering::Acquire);
        if next == 0 {
            // SAFETY: the arguments are the ones the system called with.
            return unsafe { DefWindowProcW(hwnd, message, w, l) };
        }
        // SAFETY: `next` is the procedure `SetWindowLongPtrW` returned for this window; `WNDPROC` is a nullable
        // function pointer of the same size.
        unsafe {
            let next = std::mem::transmute::<isize, WNDPROC>(next);
            CallWindowProcW(next, hwnd, message, w, l)
        }
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use super::Report;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    const NAMESPACE: &str = "org.gnome.desktop.interface";
    const KEY: &str = "enable-animations";

    /// The bus is only ever waited for on this thread.
    pub(super) fn watch(report: Report) {
        let _ = std::thread::Builder::new()
            .name("system-motion".into())
            .spawn(move || {
                if let Err(e) = run(&report) {
                    eprintln!("swiftly-desktop: no reduced motion setting from the portal: {e}");
                }
            });
    }

    fn run(report: &Report) -> zbus::Result<()> {
        let conn = Connection::session()?;
        let settings = Proxy::new(
            &conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )?;
        // Listening first: a change between the two calls is not lost.
        let changes = settings.receive_signal("SettingChanged")?;
        if let Ok(reply) = settings.call_method("Read", &(NAMESPACE, KEY))
            && let Ok(value) = reply.body().deserialize::<OwnedValue>()
            && let Some(on) = animations(&value)
            && !report(!on)
        {
            return Ok(());
        }
        for change in changes {
            let body = change.body();
            let Ok((namespace, key, value)) = body.deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if namespace == NAMESPACE
                && key == KEY
                && let Some(on) = animations(&value)
                && !report(!on)
            {
                break;
            }
        }
        Ok(())
    }

    /// The flag inside the answer: `Read` wraps the value in a second variant, the signal does not.
    fn animations(value: &Value<'_>) -> Option<bool> {
        match value {
            Value::Bool(on) => Some(*on),
            Value::Value(inner) => animations(inner),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::animations;
        use zbus::zvariant::Value;

        #[test]
        fn the_flag_is_read_with_and_without_the_extra_wrapping() {
            assert_eq!(animations(&Value::Bool(false)), Some(false));
            let wrapped = Value::Value(Box::new(Value::Bool(true)));
            assert_eq!(animations(&wrapped), Some(true));
            assert_eq!(animations(&Value::from("no")), None);
        }
    }
}
