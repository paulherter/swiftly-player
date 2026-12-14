import Foundation

/// The one "ask who watches at start" setting, shared by every platform: the tvOS picker's switch, the row in
/// Profile > Konto and the iPhone's long press on the profile picture all read this key; unset means on.
enum AskAtLaunchSetting {
    static let key = "askProfileAtLaunch"
}
