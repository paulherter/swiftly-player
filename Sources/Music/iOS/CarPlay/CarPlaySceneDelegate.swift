import CarPlay
import os

/// **The CarPlay scene of Swiftly Music** (Info.plist: `UIApplicationSceneManifest`, role
/// `CPTemplateApplicationSceneSessionRoleApplication`). The car connects, the host builds the templates from the
/// core's browse tree (`AutoBrowseVm`) and drops them when the car goes away.
///
/// The phone's window scene may not exist when the car starts the app, so the host starts the core's loops itself
/// (`AppCore.startLoops`, idempotent).
@MainActor
final class CarPlaySceneDelegate: UIResponder, CPTemplateApplicationSceneDelegate {
    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "carplay")
    private var host: CarBrowseHost?

    func templateApplicationScene(
        _ templateApplicationScene: CPTemplateApplicationScene, didConnect interfaceController: CPInterfaceController
    ) {
        Self.log.notice("carplay: connected")
        print("[carplay] connected")
        let host = CarBrowseHost(interface: interfaceController)
        self.host = host
        host.start()
    }

    func templateApplicationScene(
        _ templateApplicationScene: CPTemplateApplicationScene, didDisconnectInterfaceController interfaceController: CPInterfaceController
    ) {
        Self.log.notice("carplay: disconnected")
        print("[carplay] disconnected")
        host?.stop()
        host = nil
    }
}
