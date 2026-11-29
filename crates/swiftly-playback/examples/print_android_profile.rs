//! Prints the wire device profile the Android player sends (JSON), for `Werkzeuge/play-all-titles.py`.
use swiftly_playback::device_profile::{DeviceProfile, Flavour};

fn main() {
    println!(
        "{}",
        DeviceProfile::for_flavour(Flavour::Media3, 120_000_000).to_json()
    );
}
