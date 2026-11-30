// Imprime el CGWindowID de la ventana principal de un proceso (por nombre de propietario).
// Uso: window-id <nombre-proceso>
import CoreGraphics
import Foundation

let owner = CommandLine.arguments.dropFirst().first ?? "arka-git"
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
let match = list
    .filter { ($0[kCGWindowOwnerName as String] as? String) == owner && ($0[kCGWindowLayer as String] as? Int) == 0 }
    .max { (a, b) in
        let wa = (a[kCGWindowBounds as String] as? [String: Double])?["Width"] ?? 0
        let wb = (b[kCGWindowBounds as String] as? [String: Double])?["Width"] ?? 0
        return wa < wb
    }
if let id = match?[kCGWindowNumber as String] as? Int { print(id) } else { exit(1) }
