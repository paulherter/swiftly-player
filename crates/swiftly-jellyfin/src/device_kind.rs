//! Which kind of device a session belongs to. The server says no more than program and name, so
//! the decision is a guess; it lives here once, for the video player's takeover and for music
//! Connect, so an Android phone is never a television in one and a phone in the other.

/// Which device: guessed from program and name. The glyphs stay with the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    /// Phone.
    Phone,
    /// Tablet.
    Tablet,
    /// Computer.
    Computer,
    /// TV.
    Tv,
    /// Unknown.
    Unknown,
}

impl DeviceKind {
    /// From program and device name.
    pub fn guess(program: Option<&str>, name: &str) -> Self {
        let name = name.to_lowercase();
        // Android first, by program: an Android phone is called "Pixel 10 Pro".
        let app = program.unwrap_or("").to_lowercase();
        if app.contains("android tv") {
            return Self::Tv;
        }
        if app.contains("android") {
            return Self::Phone;
        }
        if name.contains("ipad") {
            return Self::Tablet;
        }
        if name.contains("mac") || name.contains("pc") || name.contains("linux") {
            return Self::Computer;
        }
        if name.contains("iphone") || name.contains("phone") {
            return Self::Phone;
        }
        if name.contains("tv") || name.contains("appletv") {
            return Self::Tv;
        }
        Self::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::DeviceKind;

    #[test]
    fn program_decides_for_android_then_the_name() {
        let g = DeviceKind::guess;
        assert_eq!(g(Some("Jellyfin Android TV"), "Shield"), DeviceKind::Tv);
        assert_eq!(
            g(Some("Jellyfin Android"), "Pixel 10 Pro"),
            DeviceKind::Phone
        );
        assert_eq!(g(None, "Pauls iPad"), DeviceKind::Tablet);
        assert_eq!(g(None, "Paul-PC"), DeviceKind::Computer);
        assert_eq!(g(None, "iPhone"), DeviceKind::Phone);
        assert_eq!(g(None, "Living room TV"), DeviceKind::Tv);
        assert_eq!(g(None, "Kitchen"), DeviceKind::Unknown);
    }
}
