// victory_tap — trigger the macOS Taptic Engine (haptic pulse).
//
// Usage: victory_tap
// Plays a short two-beat "victory" pulse (alignment + level change) using
// the system haptic device (Force Touch trackpad / Magic Trackpad 2+).
// No-op and exits 0 on machines without a haptic engine (or non-macOS).

import AppKit
import Foundation

let performer = NSHapticFeedbackManager.defaultPerformer

// Beat 1: firm .alignment — a crisp "click"-like confirmation pulse.
performer.perform(.alignment, performanceTime: .now)

// Beat 2: slight level-change 180ms later, giving a two-beat "ta-dah!" feel.
DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) {
    performer.perform(.levelChange, performanceTime: .now)
}

// Keep the process alive until the second beat has been delivered.
RunLoop.main.run(until: Date().addingTimeInterval(0.35))
