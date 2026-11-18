import Darwin
import Foundation
import IOKit.ps

private enum HelperError: Error { case pmset, invalidSettings }

private func pmset(_ arguments: [String]) throws -> String {
    let process = Process()
    let output = Pipe()
    let exited = DispatchSemaphore(value: 0)
    process.executableURL = URL(fileURLWithPath: "/usr/bin/pmset")
    process.arguments = arguments
    process.standardOutput = output
    process.terminationHandler = { _ in exited.signal() }
    try process.run()
    if exited.wait(timeout: .now() + .seconds(2)) != .success {
        if process.isRunning { kill(process.processIdentifier, SIGKILL) }
        throw HelperError.pmset
    }
    guard process.terminationStatus == 0 else { throw HelperError.pmset }
    return String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
}

private func powerFlag(_ key: String) throws -> Bool {
    let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOPMrootDomain"))
    guard service != 0 else { throw HelperError.invalidSettings }
    defer { IOObjectRelease(service) }
    guard let value = IORegistryEntryCreateCFProperty(service, key as CFString, nil, 0)?
        .takeRetainedValue() as? Bool
    else { throw HelperError.invalidSettings }
    return value
}

private func setSleepDisabled(_ disabled: Bool) throws {
    _ = try pmset(["-a", "disablesleep", disabled ? "1" : "0"])
    for _ in 0..<10 {
        if try powerFlag("SleepDisabled") == disabled { return }
        Thread.sleep(forTimeInterval: 0.05)
    }
    throw HelperError.pmset
}

private func sleepIfUndockedAndClosed() {
    guard (try? powerFlag("AppleClamshellState")) == true,
          (try? powerFlag("AppleClamshellCausesSleep")) == true
    else { return }
    // Releasing the system-wide switch may not generate another lid event.
    _ = try? pmset(["sleepnow"])
}

private func readPower() -> Power? {
    guard let snapshot = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
          let sources = IOPSCopyPowerSourcesList(snapshot)?.takeRetainedValue() as? [CFTypeRef],
          let supplying = IOPSGetProvidingPowerSourceType(snapshot)?.takeUnretainedValue() as String?
    else { return nil }
    for source in sources {
        guard let description = IOPSGetPowerSourceDescription(snapshot, source)?.takeUnretainedValue() as? [String: Any],
              description[kIOPSTypeKey] as? String == kIOPSInternalBatteryType,
              description[kIOPSIsPresentKey] as? Bool == true,
              let capacity = description[kIOPSCurrentCapacityKey] as? Int,
              let maximum = description[kIOPSMaxCapacityKey] as? Int,
              maximum > 0, (0...maximum).contains(capacity),
              supplying == kIOPSACPowerValue || supplying == kIOPSBatteryPowerValue
        else { continue }
        let thermal = ProcessInfo.processInfo.thermalState
        return Power(ac: supplying == kIOPSACPowerValue, percent: Int(Double(capacity) * 100 / Double(maximum)),
                     hot: thermal == .serious || thermal == .critical)
    }
    return nil
}

private func clientPID(_ socket: Int32, allowedUID: uid_t) -> Int32? {
    var uid: uid_t = 0
    var gid: gid_t = 0
    guard getpeereid(socket, &uid, &gid) == 0, uid == allowedUID else { return nil }
    var pid: pid_t = 0
    var length = socklen_t(MemoryLayout<pid_t>.size)
    guard getsockopt(socket, SOL_LOCAL, LOCAL_PEERPID, &pid, &length) == 0, pid > 0 else { return nil }
    return pid
}

@main
struct LidHelper {
    static func main() throws {
        // Read-only probe for validating the battery feed without installing the helper.
        if CommandLine.arguments == [CommandLine.arguments[0], "--check"] {
            guard let power = readPower() else { throw HelperError.invalidSettings }
            print("Battery \(power.percent)%, AC \(power.ac), serious thermal pressure \(power.hot)")
            print("System-wide sleep disabled \(try powerFlag("SleepDisabled"))")
            return
        }

        guard geteuid() == 0, CommandLine.arguments.count == 2,
              let uid = uid_t(CommandLine.arguments[1]), uid > 0 else { exit(64) }
        let directory = "/var/db/dev.herdr.lid-override"
        let lock = open(directory + "/lifecycle.lock", O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW, S_IRUSR | S_IWUSR)
        guard lock >= 0, flock(lock, LOCK_EX) == 0 else { exit(70) }
        let journal = URL(fileURLWithPath: directory + "/restore")
        var sleep = SleepOverride(journal: journal,
                                  disabled: { try powerFlag("SleepDisabled") },
                                  setDisabled: setSleepDisabled,
                                  afterRestore: sleepIfUndockedAndClosed)
        // Finish a restore left by a crash before accepting any new requests.
        try sleep.restore()
        flock(lock, LOCK_UN)

        var listener: Int32 = -1
        guard herdr_listener(&listener) == 0 else { exit(70) }
        guard fcntl(listener, F_SETFL, O_NONBLOCK) == 0 else { exit(70) }
        signal(SIGPIPE, SIG_IGN)

        var policy = LidPolicy()
        while true {
            var pollListener = pollfd(fd: listener, events: Int16(POLLIN), revents: 0)
            let ready = poll(&pollListener, 1, 1000)
            let socket = ready > 0 ? accept(listener, nil, nil) : -1
            var authorized = false
            if socket >= 0, let pid = clientPID(socket, allowedUID: uid), fcntl(socket, F_SETFL, O_NONBLOCK) == 0 {
                var input = pollfd(fd: socket, events: Int16(POLLIN), revents: 0)
                var command: UInt8 = 0
                if poll(&input, 1, 20) > 0, read(socket, &command, 1) == 1, command <= 1 {
                    authorized = true
                    if command == 1 { policy.renew(pid, at: ProcessInfo.processInfo.systemUptime) }
                    else { policy.release(pid) }
                }
            }
            let decision = policy.decision(readPower(), at: ProcessInfo.processInfo.systemUptime)
            let result: ResultCode
            if flock(lock, LOCK_EX | LOCK_NB) == 0 {
                defer { flock(lock, LOCK_UN) }
                result = (try? sleep.apply(decision)) ?? .unavailable
            } else {
                result = .unavailable
            }
            if socket >= 0 {
                if authorized {
                    var code = result.rawValue
                    _ = write(socket, &code, 1)
                }
                close(socket)
            }
        }
    }
}
