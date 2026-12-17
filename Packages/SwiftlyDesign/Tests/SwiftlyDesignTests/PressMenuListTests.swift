#if os(iOS)
import XCTest
import SwiftUI
import UIKit
@testable import SwiftlyDesign

/// 2000 rows with the press modifier: what a long list costs before any press. The numbers go to the test log
/// (`PRESSPERF ...`) and are copied into `Notizen/proof/druck-ebene/`.
@MainActor
final class PressMenuListTests: XCTestCase {
    final class Counter { var rows = 0; var entries = 0; var bodies = 0 }
    final class Tick: ObservableObject { @Published var n = 0 }

    struct Row: View {
        let i: Int
        let counter: Counter
        let rowsMode: Bool
        var body: some View {
            counter.bodies += 1
            let c = counter
            return Group {
                if rowsMode {
                    Text("Row \(i)").frame(height: 44).swiftlyPressMenu(rows: {
                        c.rows += 1
                        return [.action(id: "a", label: "Play", symbol: "play", destructive: false), .divider,
                                .action(id: "b", label: "Remove", symbol: "trash", destructive: true)]
                    }, run: { _ in })
                } else {
                    Text("Row \(i)").frame(height: 44).swiftlyPressMenu {
                        let _ = { c.entries += 1 }()
                        SwiftlyMenuEntry(Text("Play"), symbol: "play") {}
                        SwiftlyMenuEntry(Text("Remove"), symbol: "trash", destructive: true) {}
                    }
                }
            }
        }
    }

    struct Page: View {
        @ObservedObject var tick: Tick
        let counter: Counter
        let rowsMode: Bool
        var body: some View {
            let _ = tick.n
            ScrollView { VStack(spacing: 0) { ForEach(0..<2000, id: \.self) { Row(i: $0, counter: counter, rowsMode: rowsMode) } } }
        }
    }

    private func footprint() -> Int {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<integer_t>.size)
        _ = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return Int(info.phys_footprint)
    }

    private func spin(_ s: TimeInterval = 1) { RunLoop.main.run(until: Date().addingTimeInterval(s)) }

    private func measure(rowsMode: Bool) {
        let counter = Counter(), tick = Tick()
        spin(0.5)
        let before = footprint()
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        let host = UIHostingController(rootView: Page(tick: tick, counter: counter, rowsMode: rowsMode))
        window.rootViewController = host
        window.makeKeyAndVisible()
        spin(3)
        let built = (rows: counter.rows, entries: counter.entries, bodies: counter.bodies)
        let after = footprint()
        counter.bodies = 0; counter.rows = 0; counter.entries = 0
        for _ in 0..<5 { tick.n += 1; spin(0.6) }
        let mb = Double(after - before) / 1_048_576
        print("PRESSPERF mode=\(rowsMode ? "rows" : "entries") rows=2000 firstBuild: rowBodies=\(built.bodies) rowsCalls=\(built.rows) entriesCalls=\(built.entries) memoryDeltaMB=\(String(format: "%.1f", mb)) | 5 reruns: rowBodies=\(counter.bodies) rowsCalls=\(counter.rows) entriesCalls=\(counter.entries)")
        XCTAssertEqual(built.rows + counter.rows, 0, "rows() ran without a press")
        XCTAssertEqual(built.entries + counter.entries, 0, "entries ran without a press")
        window.isHidden = true
    }

    func testRowsModeIsLazy() { measure(rowsMode: true) }
    func testEntriesModeIsLazy() { measure(rowsMode: false) }
}
#endif
