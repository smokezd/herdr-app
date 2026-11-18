import Foundation

struct Power {
    let ac: Bool
    let percent: Int
    let hot: Bool
}

enum ResultCode: UInt8 {
    case idle = 0, active, battery, thermal, unknown, unavailable, external
}

struct LidPolicy {
    private var claims: [Int32: TimeInterval] = [:]
    private var batteryCutoff = false

    mutating func renew(_ pid: Int32, at now: TimeInterval) {
        claims[pid] = now + 5
    }

    mutating func release(_ pid: Int32) {
        claims.removeValue(forKey: pid)
    }

    mutating func decision(_ power: Power?, at now: TimeInterval) -> ResultCode {
        claims = claims.filter { $0.value > now }
        guard let power else { return claims.isEmpty ? .idle : .unknown }
        if power.ac {
            batteryCutoff = false
        } else if power.percent <= 30 {
            batteryCutoff = true
        }
        guard !claims.isEmpty else { return .idle }
        if power.hot { return .thermal }
        return batteryCutoff ? .battery : .active
    }
}

struct SleepOverride {
    let journal: URL
    let disabled: () throws -> Bool
    let setDisabled: (Bool) throws -> Void
    var afterRestore: () -> Void = {}
    private(set) var active = false

    mutating func restore() throws {
        active = false
        guard FileManager.default.fileExists(atPath: journal.path) else { return }
        try setDisabled(false)
        try FileManager.default.removeItem(at: journal)
        afterRestore()
    }

    mutating func apply(_ decision: ResultCode) throws -> ResultCode {
        guard decision == .active else {
            try restore()
            return decision
        }
        if active {
            // Power-source changes can drop the global override while the claim is live.
            if try !disabled() { try setDisabled(true) }
            return .active
        }
        try restore()
        guard try !disabled() else { return .external }
        // Record ownership before changing the persistent system preference.
        try Data([1]).write(to: journal, options: .atomic)
        do {
            try setDisabled(true)
        } catch {
            try restore()
            throw error
        }
        active = true
        return .active
    }
}
