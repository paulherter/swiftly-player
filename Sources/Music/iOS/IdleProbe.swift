#if DEBUG
import UIKit

/// DEBUG only: `-MusicIdleProbe <seconds>` lists, after that many seconds, every layer of the key window that still
/// carries a running animation (UI tests wait for the app to go idle; one endless animation makes every tap wait 60 s).
/// One line per layer into Documents/idle-probe.txt: the owning view's type, the animation keys, frame.
@MainActor
enum IdleProbe {
    static func runIfRequested() async {
        if UserDefaults.standard.bool(forKey: "MusicBlurProbe") {
            try? await Task.sleep(for: .seconds(3))
            blurProbeIfRequested()
        }
        let delay = UserDefaults.standard.double(forKey: "MusicIdleProbe")
        guard delay > 0 else { return }
        for round in 0 ..< 3 {
            try? await Task.sleep(for: .seconds(round == 0 ? delay : 5))
            var lines = ["round \(round)"]
            for scene in UIApplication.shared.connectedScenes {
                guard let scene = scene as? UIWindowScene else { continue }
                for window in scene.windows { walk(window.layer, in: window, into: &lines) }
            }
            write(lines)
        }
    }

    /// `-MusicBlurProbe 1`: one blur at half intensity, held by a paused animator (a) and frozen with
    /// stop + finish(at: .current) (b). Writes the edge width of a black/white step under each and the animation keys left.
    static func blurProbeIfRequested() {
        guard UserDefaults.standard.bool(forKey: "MusicBlurProbe"),
              let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first else { return }
        var lines = ["blur probe"]
        for (name, freeze) in [("paused", false), ("frozen", true)] {
            for fraction in [0.25, 0.5, 1.0] {
                let side: CGFloat = 300
                let probe = UIView(frame: CGRect(x: 0, y: 0, width: side, height: 8))
                let dark = UIView(frame: CGRect(x: 0, y: 0, width: side / 2, height: 8)); dark.backgroundColor = .black
                let light = UIView(frame: CGRect(x: side / 2, y: 0, width: side / 2, height: 8)); light.backgroundColor = .white
                let effect = UIVisualEffectView(effect: nil); effect.frame = probe.bounds
                [dark, light, effect].forEach(probe.addSubview)
                window.addSubview(probe)
                let animator = UIViewPropertyAnimator(duration: 1, curve: .linear) { effect.effect = UIBlurEffect(style: .dark) }
                animator.pausesOnCompletion = true
                animator.fractionComplete = fraction
                if freeze { animator.stopAnimation(false); animator.finishAnimation(at: .current) }
                let format = UIGraphicsImageRendererFormat(); format.scale = 1
                let image = UIGraphicsImageRenderer(size: probe.bounds.size, format: format).image { _ in
                    probe.drawHierarchy(in: probe.bounds, afterScreenUpdates: true)
                }
                var left = 0
                func count(_ l: CALayer) { left += l.animationKeys()?.count ?? 0; l.sublayers?.forEach(count) }
                count(effect.layer)
                var width = "?"
                if let cg = image.cgImage, let data = cg.dataProvider?.data, let bytes = CFDataGetBytePtr(data) {
                    let pp = cg.bitsPerPixel / 8, row = cg.bytesPerRow
                    let level = (0..<cg.width).map { Double(bytes[4 * row + $0 * pp + 1]) }
                    let lo = level.min() ?? 0, hi = level.max() ?? 0
                    let a = level.firstIndex { $0 >= lo + (hi - lo) * 0.1 } ?? 0, b = level.firstIndex { $0 >= lo + (hi - lo) * 0.9 } ?? 0
                    width = "\(b - a) lo=\(Int(lo)) hi=\(Int(hi))"
                }
                if !freeze { animator.stopAnimation(true) }
                probe.removeFromSuperview()
                lines.append("\(name) f=\(fraction) edge=\(width) animations-left=\(left)")
            }
        }
        write(lines)
    }

    private static func walk(_ layer: CALayer, in window: UIWindow, into lines: inout [String]) {
        if let keys = layer.animationKeys(), !keys.isEmpty {
            let owner = (layer.delegate as? UIView).map { String(describing: type(of: $0)) } ?? String(describing: type(of: layer))
            let frame = layer.superlayer.map { $0.convert(layer.frame, to: window.layer) } ?? layer.frame
            let kinds = keys.map { key -> String in
                let a = layer.animation(forKey: key)
                return "\(key)[\(a.map { String(describing: type(of: $0)) } ?? "?") repeat=\(a?.repeatCount ?? 0) dur=\(a?.duration ?? 0)]"
            }
            lines.append("\(owner) \(Int(frame.minX)),\(Int(frame.minY)) \(Int(frame.width))x\(Int(frame.height)) \(kinds.joined(separator: " "))")
        }
        for sub in layer.sublayers ?? [] { walk(sub, in: window, into: &lines) }
    }

    private static func write(_ lines: [String]) {
        guard let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else { return }
        let url = dir.appendingPathComponent("idle-probe.txt")
        let old = (try? String(contentsOf: url, encoding: .utf8)) ?? ""
        try? (old + lines.joined(separator: "\n") + "\n").write(to: url, atomically: true, encoding: .utf8)
    }
}
#endif
