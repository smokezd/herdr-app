import Foundation

private enum Failure: Error { case simulated }

@main
struct Tests {
    static func main() throws {
        var policy = LidPolicy()
        let healthy = Power(ac: false, percent: 70, hot: false)
        let low = Power(ac: false, percent: 30, hot: false)
        let charger = Power(ac: true, percent: 30, hot: false)
        policy.renew(1, at: 0)
        policy.renew(2, at: 0)
        precondition(policy.decision(healthy, at: 0) == .active)
        policy.release(1)
        precondition(policy.decision(healthy, at: 1) == .active)
        precondition(policy.decision(low, at: 1) == .battery)
        precondition(policy.decision(healthy, at: 2) == .battery)
        precondition(policy.decision(charger, at: 2) == .active)
        precondition(policy.decision(Power(ac: true, percent: 70, hot: true), at: 2) == .thermal)
        precondition(policy.decision(nil, at: 3) == .unknown)
        precondition(policy.decision(healthy, at: 6) == .idle)

        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: folder) }
        let journal = folder.appendingPathComponent("restore")
        var disabled = false
        var writes: [Bool] = []
        var failRestore = false
        let read = { disabled }
        let set = { (value: Bool) throws in
            precondition(FileManager.default.fileExists(atPath: journal.path))
            writes.append(value)
            if !value && failRestore { throw Failure.simulated }
            disabled = value
        }
        var sleep = SleepOverride(journal: journal, disabled: read, setDisabled: set)
        let started = try sleep.apply(.active)
        precondition(started == .active && disabled && writes == [true])
        disabled = false
        let repaired = try sleep.apply(.active)
        precondition(repaired == .active && disabled && writes == [true, true])
        failRestore = true
        do {
            _ = try sleep.apply(.battery)
            preconditionFailure("restore should have failed")
        } catch Failure.simulated {
            precondition(disabled && FileManager.default.fileExists(atPath: journal.path))
        }
        failRestore = false
        var restarted = SleepOverride(journal: journal, disabled: read, setDisabled: set)
        try restarted.restore()
        precondition(!disabled && !FileManager.default.fileExists(atPath: journal.path))

        disabled = true
        writes.removeAll()
        let external = try restarted.apply(.active)
        _ = try restarted.apply(.idle)
        precondition(external == .external && disabled && writes.isEmpty)
        print("lid override policy and recovery tests passed")
    }
}
