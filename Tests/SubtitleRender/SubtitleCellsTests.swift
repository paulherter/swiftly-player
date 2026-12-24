import CoreGraphics
import Foundation
import ImageIO
import JellyfinKit
import UniformTypeIdentifiers
import XCTest
#if canImport(UIKit)
import UIKit
#endif
@testable import RenderKit

/// The real `SubtitleOverlay` drawn on fixed video frames, one PNG per cell of `cells.json` and frame: the iPhone side
/// of the Android-against-iPhone subtitle comparison (SP-005). Same cue, same frame, same look tokens as the Android run.
/// Run it with `Werkzeuge/subtitle-cells-ios.sh <out-dir>`. Picture = an iPhone landscape (852 x 393 pt at 3x).
@MainActor
final class SubtitleCellsTests: XCTestCase {
    static let width = 852, height = 393, scale = 3
    /// The phone base scale of the app (`SubtitleStyle.baseScale`, iPhone).
    static let base = 0.82

    override func setUp() async throws {
        let path = ProcessInfo.processInfo.environment["SUBTITLE_FONT"] ?? ""
        CTFontManagerRegisterFontsForURL(URL(fileURLWithPath: path) as CFURL, .process, nil)
    }

    func look(from set: [String: String]) -> SubtitleLook {
        var dict: [String: Any] = [:]
        for (key, value) in set {
            if value == "true" || value == "false" { dict[key] = value == "true" } else { dict[key] = value }
        }
        let data = try! JSONSerialization.data(withJSONObject: dict)
        return try! JSONDecoder().decode(SubtitleLook.self, from: data)
    }

    func testRenderCells() throws {
        let env = ProcessInfo.processInfo.environment
        let out = URL(fileURLWithPath: env["SUBTITLE_OUT"] ?? "/tmp/subtitle-cells")
        let frames = URL(fileURLWithPath: env["SUBTITLE_FRAMES"] ?? "")
        let cells = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: env["SUBTITLE_CELLS"] ?? ""))) as! [[String: Any]]
        try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
        var numbers = ""
        let line = env["SUBTITLE_LINE"] ?? "Hörst du das auch?"
        for frameName in ["light", "dark"] {
            let source = CGImageSourceCreateWithURL(frames.appendingPathComponent("frame-\(frameName).png") as CFURL, nil)!
            let frame = CGImageSourceCreateImageAtIndex(source, 0, nil)!
            for cell in cells {
                let name = cell["name"] as! String
                let look = look(from: cell["set"] as! [String: String])
                UserDefaults.standard.set(look.encoded(), forKey: "utAussehen")
                let overlay = SubtitleOverlay()
                overlay.displayScale = CGFloat(Self.scale)
                let w = Self.width, h = Self.height, s = Self.scale
                overlay.show(line, in: CGRect(x: 0, y: 0, width: w, height: h), picture: .zero)
                let space = CGColorSpace(name: CGColorSpace.sRGB)!
                let ctx = CGContext(data: nil, width: w * s, height: h * s, bitsPerComponent: 8, bytesPerRow: 0,
                                    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
                ctx.draw(frame, in: CGRect(x: 0, y: 0, width: w * s, height: h * s))
                #if canImport(UIKit)
                ctx.translateBy(x: 0, y: CGFloat(h * s)); ctx.scaleBy(x: 1, y: -1)
                #endif
                ctx.scaleBy(x: CGFloat(s), y: CGFloat(s))
                overlay.layer.render(in: ctx)
                let result = ctx.makeImage()!
                let data = NSMutableData()
                let target = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil)!
                CGImageDestinationAddImage(target, result, nil)
                CGImageDestinationFinalize(target)
                try (data as Data).write(to: out.appendingPathComponent("\(name)-\(frameName).png"))
                let percent = SubtitleLook.textScalePercent(look: look, baseScale: Self.base)
                numbers += "\(name)-\(frameName) font-px=\(Double(h * s) * 0.0625 * Double(percent) / 100)\n"
            }
        }
        try numbers.write(to: out.appendingPathComponent("numbers.txt"), atomically: true, encoding: .utf8)
    }
}
