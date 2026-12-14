import AVKit
import SwiftUI

/// The system's AirPlay route picker (`AVRoutePickerView`) for the player screen's output button: the only
/// system UI the player shows. It lists the AirPlay and Bluetooth outputs of the audio session; the audio
/// goes out through the renderer's long-form route. Size and tint come from the screen that places it.
struct AirPlayRoutePicker: UIViewRepresentable {
    var tint: UIColor = .white
    var activeTint: UIColor = .white

    func makeUIView(context: Context) -> AVRoutePickerView {
        let picker = AVRoutePickerView()
        picker.prioritizesVideoDevices = false
        picker.tintColor = tint
        picker.activeTintColor = activeTint
        picker.backgroundColor = .clear
        picker.accessibilityLabel = String(localized: "AirPlay")
        return picker
    }

    func updateUIView(_ picker: AVRoutePickerView, context: Context) {
        picker.tintColor = tint
        picker.activeTintColor = activeTint
    }
}
