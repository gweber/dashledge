// DashledgeMixer: the "Mischpult" widget's helper, which Dashledge starts (src/helpers/mixer.rs).
//
// Microphone, main output and one fader per app, over Core Audio only: no driver, nothing to
// unload. Listens on 127.0.0.1, at the port and with the key that Dashledge writes to standard input.
//
// App volume: a process tap silences the app's own path to the speakers, and a private aggregate
// device plays the tapped sound at the fader's gain. Both vanish with this process, so an app is
// back at its normal volume if the helper ever stops. The tap set-up and the grouping of helper
// processes follow Fader (MIT, see THIRD_PARTY_NOTICES.md).

import AppKit
import AudioToolbox
import AVFoundation
import CoreAudio
import CryptoKit
import Network

let (port, token): (UInt16, String) = {
    let words = (readLine() ?? "").split(separator: " ")
    guard words.count == 2, let port = UInt16(words[0]), port > 0 else {
        FileHandle.standardError.write(Data("Campo-Deck starts this program.\n".utf8)); exit(2)
    }
    return (port, String(words[1]))
}()
let folder = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config/edge-mischpult")
let ownName = "Edge-Mischpult"          // marks our private devices, so no list shows them
let system = AudioObjectID(kAudioObjectSystemObject)

struct Refused: Error { let text: String; init(_ text: String) { self.text = text } }

func check(_ status: OSStatus, _ what: String) throws {
    if status != noErr { throw Refused("\(what): Fehler \(status)") }
}

// MARK: - Core Audio properties

typealias Selector = AudioObjectPropertySelector
typealias Scope = AudioObjectPropertyScope
let global = kAudioObjectPropertyScopeGlobal, inputs = kAudioObjectPropertyScopeInput, outputs = kAudioObjectPropertyScopeOutput

extension AudioObjectID {
    private func at(_ s: Selector, _ scope: Scope, _ element: UInt32) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress(mSelector: s, mScope: scope, mElement: element)
    }
    func get<T>(_ s: Selector, _ start: T, scope: Scope = global, element: UInt32 = 0) -> T? {
        var address = at(s, scope, element), value = start, size = UInt32(MemoryLayout<T>.size)
        return AudioObjectGetPropertyData(self, &address, 0, nil, &size, &value) == noErr ? value : nil
    }
    func flag(_ s: Selector) -> Bool { (get(s, UInt32(0)) ?? 0) != 0 }
    func text(_ s: Selector) -> String? {
        var address = at(s, global, 0), value: Unmanaged<CFString>?, size = UInt32(MemoryLayout<CFString?>.size)
        guard AudioObjectGetPropertyData(self, &address, 0, nil, &size, &value) == noErr else { return nil }
        return value?.takeRetainedValue() as String?
    }
    func ids(_ s: Selector) -> [AudioObjectID] {
        var address = at(s, global, 0), size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(self, &address, 0, nil, &size) == noErr, size > 0 else { return [] }
        var list = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
        guard AudioObjectGetPropertyData(self, &address, 0, nil, &size, &list) == noErr else { return [] }
        return Array(list.prefix(Int(size) / MemoryLayout<AudioObjectID>.size))
    }
    @discardableResult
    func set<T>(_ s: Selector, _ value: T, scope: Scope = global, element: UInt32 = 0) -> Bool {
        var address = at(s, scope, element), value = value
        return AudioObjectSetPropertyData(self, &address, 0, nil, UInt32(MemoryLayout<T>.size), &value) == noErr
    }
    func settable(_ s: Selector, scope: Scope, element: UInt32) -> Bool {
        var address = at(s, scope, element), can = DarwinBoolean(false)
        return AudioObjectHasProperty(self, &address) && AudioObjectIsPropertySettable(self, &address, &can) == noErr && can.boolValue
    }
    func channels(_ scope: Scope) -> Int {
        var address = at(kAudioDevicePropertyStreamConfiguration, scope, 0), size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(self, &address, 0, nil, &size) == noErr, size > 0 else { return 0 }
        let raw = UnsafeMutableRawPointer.allocate(byteCount: Int(size), alignment: 16)
        defer { raw.deallocate() }
        guard AudioObjectGetPropertyData(self, &address, 0, nil, &size, raw) == noErr else { return 0 }
        return UnsafeMutableAudioBufferListPointer(raw.assumingMemoryBound(to: AudioBufferList.self)).reduce(0) { $0 + Int($1.mNumberChannels) }
    }
}

/// One side (input or output) of a device: what can be turned or muted, and doing so.
/// Interfaces often have neither, because their knob is on the box.
struct Device {
    let id: AudioObjectID, uid: String, name: String, scope: Scope
    private let volumes: [(Selector, UInt32)], mutes: [UInt32]

    init?(_ id: AudioObjectID, _ scope: Scope) {
        guard let uid = id.text(kAudioDevicePropertyDeviceUID), let name = id.text(kAudioObjectPropertyName), !name.hasPrefix(ownName) else { return nil }
        let count = id.channels(scope)
        guard count > 0 else { return nil }
        (self.id, self.uid, self.name, self.scope) = (id, uid, name, scope)
        let main = kAudioHardwareServiceDeviceProperty_VirtualMainVolume, scalar = kAudioDevicePropertyVolumeScalar
        func elements(_ s: Selector) -> [UInt32] {
            if id.settable(s, scope: scope, element: 0) { return [0] }
            return (1...UInt32(min(count, 32))).filter { id.settable(s, scope: scope, element: $0) }
        }
        volumes = id.settable(main, scope: scope, element: 0) ? [(main, UInt32(0))] : elements(scalar).map { (scalar, $0) }
        mutes = elements(kAudioDevicePropertyMute)
    }

    var canVolume: Bool { !volumes.isEmpty }
    var canMute: Bool { !mutes.isEmpty || !volumes.isEmpty }
    /// Without a mute switch the level goes to zero, and the old level has to be remembered.
    var mutesByLevel: Bool { mutes.isEmpty && !volumes.isEmpty }
    var volume: Float { volumes.compactMap { id.get($0.0, Float32(0), scope: scope, element: $0.1) }.max() ?? 1 }
    func setVolume(_ v: Float) { for (s, e) in volumes { id.set(s, Float32(max(0, min(1, v))), scope: scope, element: e) } }
    var muted: Bool {
        if !mutes.isEmpty { return mutes.allSatisfy { (id.get(kAudioDevicePropertyMute, UInt32(0), scope: scope, element: $0) ?? 0) != 0 } }
        return canVolume && volume <= 0.0001
    }
    func setMuteSwitch(_ on: Bool) { for e in mutes { id.set(kAudioDevicePropertyMute, UInt32(on ? 1 : 0), scope: scope, element: e) } }
}

func devices(_ scope: Scope) -> [Device] { system.ids(kAudioHardwarePropertyDevices).compactMap { Device($0, scope) } }
func standard(_ scope: Scope) -> AudioObjectID {
    system.get(scope == inputs ? kAudioHardwarePropertyDefaultInputDevice : kAudioHardwarePropertyDefaultOutputDevice, AudioObjectID(0)) ?? 0
}

// MARK: - Permissions

/// macOS has no public way to ask whether this process may tap other apps, and a tap without
/// permission delivers silence. Muting an app on that basis would just kill its sound, so the
/// state is read from TCC first and no tap is made before it says yes.
enum Permission {
    private static let tcc = dlopen("/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC", RTLD_NOW)
    private static let service = "kTCCServiceAudioCapture" as CFString

    private static var seen = (at: Date.distantPast, value: "ask")
    static var tap: String {
        if Date().timeIntervalSince(seen.at) > 1 { seen = (Date(), look()) }
        return seen.value
    }
    private static func look() -> String {
        typealias Preflight = @convention(c) (CFString, CFDictionary?) -> Int
        guard let f = dlsym(tcc, "TCCAccessPreflight") else { return "unknown" }
        switch unsafeBitCast(f, to: Preflight.self)(service, nil) { case 0: return "ok"; case 1: return "denied"; default: return "ask" }
    }
    static func askTap() {
        typealias Request = @convention(c) (CFString, CFDictionary?, @escaping @convention(block) (Bool) -> Void) -> Void
        guard let f = dlsym(tcc, "TCCAccessRequest") else { return }
        unsafeBitCast(f, to: Request.self)(service, nil) { _ in }
    }
    static var mic: String {
        switch AVCaptureDevice.authorizationStatus(for: .audio) { case .authorized: return "ok"; case .notDetermined: return "ask"; default: return "denied" }
    }
}

// MARK: - Real-time part

/// Shared with the audio thread. Aligned 32-bit loads and stores are atomic on Apple silicon.
/// The audio thread only raises the peaks; the meter reads and clears them.
struct Live { var target: Float = 1, current: Float = 1, ramp: Float = 0.001, left: Float = 0, right: Float = 0 }

/// The fader's position runs through a square curve, so half way down sounds about half as loud.
func gain(_ position: Float) -> Float { position * position }

private func meter(_ live: UnsafeMutablePointer<Live>, _ buffer: AudioBuffer) {
    guard let data = buffer.mData?.assumingMemoryBound(to: Float.self), buffer.mNumberChannels > 0 else { return }
    let step = Int(buffer.mNumberChannels), count = Int(buffer.mDataByteSize) / 4, second = step > 1 ? 1 : 0
    var l: Float = 0, r: Float = 0, i = 0
    while i + step <= count { l = max(l, abs(data[i])); r = max(r, abs(data[i + second])); i += step }
    if l > live.pointee.left { live.pointee.left = l }
    if r > live.pointee.right { live.pointee.right = r }
}

/// Plays the tapped stereo sound at the ramped gain. An output device that also has inputs puts
/// those first, so the tap is always the last input buffer.
private func render(_ live: UnsafeMutablePointer<Live>, _ input: UnsafePointer<AudioBufferList>, _ output: UnsafeMutablePointer<AudioBufferList>) {
    let ins = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input)), outs = UnsafeMutableAudioBufferListPointer(output)
    for b in outs { if let d = b.mData { memset(d, 0, Int(b.mDataByteSize)) } }
    guard ins.count > 0 else { return }
    let tap = ins[ins.count - 1]
    guard let source = tap.mData?.assumingMemoryBound(to: Float.self), tap.mNumberChannels > 0 else { return }
    meter(live, tap)
    let inStep = Int(tap.mNumberChannels), inFrames = Int(tap.mDataByteSize) / 4 / inStep, right = inStep > 1 ? 1 : 0
    let start = live.pointee.current, target = live.pointee.target, ramp = live.pointee.ramp
    var end = start, channel = 0
    var total = 0
    for b in outs { total += Int(b.mNumberChannels) }
    for b in outs {
        let step = Int(b.mNumberChannels)
        guard step > 0 else { continue }
        defer { channel += step }
        guard channel < 2, let out = b.mData?.assumingMemoryBound(to: Float.self) else { continue }
        let frames = min(inFrames, Int(b.mDataByteSize) / 4 / step)
        var g = start
        for f in 0..<frames {
            g += (target - g) * ramp
            let l = source[f * inStep], r = source[f * inStep + right]
            if total == 1 { out[f] = (l + r) * 0.5 * g; continue }
            for c in 0..<min(step, 2 - channel) { out[f * step + c] = (channel + c == 0 ? l : r) * g }
        }
        end = g
    }
    live.pointee.current = abs(end - target) < 1e-5 ? target : end
}

/// Tap on one app. As a meter it only listens; as a fader it replaces the app's own sound.
final class Tap {
    enum Mode: Equatable { case meter, fader(uid: String, device: AudioObjectID) }
    let mode: Mode, objects: [AudioObjectID]
    let live = UnsafeMutablePointer<Live>.allocate(capacity: 1)
    private var tap = AudioObjectID(0), aggregate = AudioObjectID(0), proc: AudioDeviceIOProcID?
    private let description: CATapDescription
    private(set) var running = false

    init(_ objects: [AudioObjectID], _ mode: Mode, from: Float, to: Float) throws {
        (self.objects, self.mode) = (objects, mode)
        live.initialize(to: Live(target: to, current: from))
        description = CATapDescription(stereoMixdownOfProcesses: objects)
        description.uuid = UUID()
        description.name = ownName
        description.isPrivate = true
        description.muteBehavior = mode == .meter ? .unmuted : .mutedWhenTapped
        do { try build() } catch { close(); throw error }
    }

    private func build() throws {
        try check(AudioHardwareCreateProcessTap(description, &tap), "Abgriff")
        var plan: [String: Any] = [
            kAudioAggregateDeviceNameKey: ownName, kAudioAggregateDeviceUIDKey: UUID().uuidString,
            kAudioAggregateDeviceIsPrivateKey: true, kAudioAggregateDeviceTapAutoStartKey: true,
            kAudioAggregateDeviceTapListKey: [[kAudioSubTapUIDKey: description.uuid.uuidString, kAudioSubTapDriftCompensationKey: true] as [String: Any]],
        ]
        if case let .fader(uid, _) = mode {
            plan[kAudioAggregateDeviceMainSubDeviceKey] = uid
            plan[kAudioAggregateDeviceClockDeviceKey] = uid
            plan[kAudioAggregateDeviceSubDeviceListKey] = [[kAudioSubDeviceUIDKey: uid, kAudioSubDeviceInputChannelsKey: 0] as [String: Any]]
        }
        try check(AudioHardwareCreateAggregateDevice(plan as CFDictionary, &aggregate), "Ausgabegerät")
        let live = self.live
        if mode == .meter {
            try check(AudioDeviceCreateIOProcIDWithBlock(&proc, aggregate, nil) { _, input, _, _, _ in
                let list = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input))
                if list.count > 0 { meter(live, list[list.count - 1]) }
            }, "Pegel")
        } else {
            guard let format = aggregate.get(kAudioDevicePropertyStreamFormat, AudioStreamBasicDescription(), scope: outputs),
                  format.mFormatID == kAudioFormatLinearPCM, format.mFormatFlags & kAudioFormatFlagIsFloat != 0,
                  format.mBitsPerChannel == 32, format.mSampleRate > 0 else { throw Refused("Dieses Ausgabegerät nimmt keinen regelbaren Ton an") }
            live.pointee.ramp = 1 - exp(-1 / (Float(format.mSampleRate) * 0.03))
            try check(AudioDeviceCreateIOProcIDWithBlock(&proc, aggregate, nil) { _, input, _, output, _ in render(live, input, output) }, "Regler")
        }
        try check(AudioDeviceStart(aggregate, proc), "Start")
        running = true
    }

    var alive: Bool { aggregate.flag(kAudioDevicePropertyDeviceIsAlive) }

    /// Stops the audio thread while the app is quiet, so the Mac can sleep. `.muted` keeps the
    /// app from starting at full volume before the thread is back.
    func rest() {
        guard running, behave(.muted) else { return }
        AudioDeviceStop(aggregate, proc)
        running = false
    }
    func wake() throws {
        guard !running else { return }
        try check(AudioDeviceStart(aggregate, proc), "Start")
        running = true
        _ = behave(.mutedWhenTapped)
    }
    private func behave(_ b: CATapMuteBehavior) -> Bool {
        description.muteBehavior = b
        return tap.set(kAudioTapPropertyDescription, Unmanaged.passUnretained(description).toOpaque())
    }

    func levels() -> (Float, Float) {
        let v = (live.pointee.left, live.pointee.right)
        live.pointee.left = 0; live.pointee.right = 0
        return v
    }

    func close() {
        if aggregate != 0 {
            if let proc { AudioDeviceStop(aggregate, proc); AudioDeviceDestroyIOProcID(aggregate, proc) }
            AudioHardwareDestroyAggregateDevice(aggregate)
        }
        if tap != 0 { AudioHardwareDestroyProcessTap(tap) }
        (aggregate, tap, proc, running) = (0, 0, nil, false)
    }
    deinit { close(); live.deallocate() }
}

/// Reads the microphone's level. Runs only while another app is recording anyway, so the
/// orange dot in the menu bar keeps its meaning.
final class MicMeter {
    let device: AudioObjectID
    private let live = UnsafeMutablePointer<Live>.allocate(capacity: 1)
    private var proc: AudioDeviceIOProcID?
    init?(_ device: AudioObjectID) {
        self.device = device
        live.initialize(to: Live())
        let live = self.live
        guard AudioDeviceCreateIOProcIDWithBlock(&proc, device, nil, { _, input, _, _, _ in
            let list = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input))
            if list.count > 0 { meter(live, list[0]) }
        }) == noErr, AudioDeviceStart(device, proc) == noErr else { return nil }
    }
    func levels() -> (Float, Float) {
        let v = (live.pointee.left, live.pointee.right)
        live.pointee.left = 0; live.pointee.right = 0
        return v
    }
    deinit {
        if let proc { AudioDeviceStop(device, proc); AudioDeviceDestroyIOProcID(device, proc) }
        live.deallocate()
    }
}

// MARK: - Which app a process belongs to

struct Owner: Equatable { let key: String, name: String, path: String }

/// Browsers and Electron apps play from helper processes. They count as the app macOS holds
/// responsible for them. A program started from a terminal keeps a strip of its own.
func owner(of pid: pid_t) -> Owner? {
    typealias Responsible = @convention(c) (pid_t) -> pid_t
    var buffer = [CChar](repeating: 0, count: 4096)
    let path = proc_pidpath(pid, &buffer, 4096) > 0 ? URL(fileURLWithPath: String(cString: buffer)).resolvingSymlinksInPath().path : ""
    var boss = pid
    if let f = dlsym(dlopen(nil, RTLD_NOW), "responsibility_get_pid_responsible_for_pid") {
        let found = unsafeBitCast(f, to: Responsible.self)(pid)
        if found > 0 { boss = found }
    }
    func app(_ pid: pid_t) -> Owner? {
        guard let a = NSRunningApplication(processIdentifier: pid), let id = a.bundleIdentifier, let url = a.bundleURL else { return nil }
        return Owner(key: id, name: a.localizedName ?? id, path: url.resolvingSymlinksInPath().path)
    }
    let ofSystem = ["/System/", "/usr/", "/bin/", "/sbin/", "/Library/Apple/"].contains { path.hasPrefix($0) } && !path.hasPrefix("/usr/local/")
    if let a = app(boss), boss == pid || ofSystem || path.isEmpty || path.hasPrefix(a.path + "/") { return a }
    if let a = app(pid) { return a }
    guard !path.isEmpty else { return nil }
    if ofSystem { return Owner(key: "system", name: "System", path: "/System/Library/CoreServices/Finder.app") }
    return Owner(key: "exe:" + path, name: (path as NSString).lastPathComponent, path: path)
}

// MARK: - Mixer

func short(_ v: Float) -> Double { (Double(min(v, 4)) * 10000).rounded() / 10000 }

struct Saved: Codable {
    struct App: Codable { var volume: Float = 1, muted = false }
    var apps: [String: App] = [:]
    var micLevels: [String: Float] = [:]    // level of an input that was muted by turning it to zero
}

final class Mixer {
    private struct Group { let owner: Owner; var objects: [AudioObjectID] = []; var plays = false, records = false }
    private struct Strip { var tap: Tap?; var heard = Date.distantPast; var flat = Date(); var retry = Date.distantPast; var error = "" }

    private var saved = Saved(), solo = Set<String>()
    private var groups: [String: Group] = [:], strips: [String: Strip] = [:]
    private var owners: [AudioObjectID: (pid_t, Owner?)] = [:]
    private var micMuted = false, knownInputs = Set<String>()
    private var micMeter: MicMeter?
    private var icons: [String: Data] = [:]
    let file = folder.appendingPathComponent("state.json")
    var watched = false                                     // a widget is showing the meters

    init() {
        if let data = try? Data(contentsOf: file), let old = try? JSONDecoder().decode(Saved.self, from: data) { saved = old }
        micMuted = Mixer.allMuted(devices(inputs))
        knownInputs = Set(devices(inputs).map(\.uid))
    }

    private func save() { if let data = try? JSONEncoder().encode(saved) { try? data.write(to: file, options: .atomic) } }
    private func setting(_ key: String) -> Saved.App { saved.apps[key] ?? Saved.App() }
    private func silent(_ key: String) -> Bool { setting(key).muted || !solo.isEmpty && !solo.contains(key) }
    private func target(_ key: String) -> Float { silent(key) ? 0 : gain(setting(key).volume) }

    // Microphone. The button mutes every input, because an app may record from another one than
    // the default.
    private static func allMuted(_ list: [Device]) -> Bool {
        let can = list.filter(\.canMute)
        return !can.isEmpty && can.allSatisfy(\.muted)
    }
    private func mute(_ d: Device, _ on: Bool) {
        if d.mutesByLevel {
            if on { if d.volume > 0.0001 { saved.micLevels[d.uid] = d.volume }; d.setVolume(0) }
            else if d.muted { d.setVolume(saved.micLevels.removeValue(forKey: d.uid) ?? 0.75) }
        } else { d.setMuteSwitch(on) }
    }
    private func muteMics(_ on: Bool) {
        for d in devices(inputs) { mute(d, on) }
        micMuted = on
        save()
    }

    // MARK: One round: what plays, and which taps that needs

    func tick() {
        var next: [String: Group] = [:]
        let objects = system.ids(kAudioHardwarePropertyProcessObjectList)
        owners = owners.filter { objects.contains($0.key) }
        for object in objects {
            let known: (pid_t, Owner?) = owners[object] ?? {
                let pid = object.get(kAudioProcessPropertyPID, pid_t(-1)) ?? -1
                return (pid, pid > 0 ? owner(of: pid) : nil)
            }()
            owners[object] = known
            guard known.0 != getpid(), let who = known.1 else { continue }
            var g = next[who.key] ?? Group(owner: who)
            g.objects.append(object)
            g.plays = g.plays || object.flag(kAudioProcessPropertyIsRunningOutput)
            g.records = g.records || object.flag(kAudioProcessPropertyIsRunningInput)
            next[who.key] = g
        }
        groups = next
        solo.formIntersection(next.keys)
        for key in strips.keys where next[key] == nil { strips[key]?.tap?.close(); strips[key] = nil }

        let allowed = Permission.tap == "ok", device = standard(outputs)
        let uid = device == 0 ? nil : device.text(kAudioDevicePropertyDeviceUID)
        for (key, g) in next { sync(key, g, allowed: allowed, uid: uid, device: device) }

        let list = devices(inputs)
        if micMuted {
            for d in list where !knownInputs.contains(d.uid) { mute(d, true) }   // plugged in while muted
        }
        knownInputs = Set(list.map(\.uid))
        micMuted = Mixer.allMuted(list)

        let mic = standard(inputs)
        if watched, mic != 0, Permission.mic == "ok", next.values.contains(where: { $0.records }) {
            if micMeter?.device != mic { micMeter = nil; micMeter = MicMeter(mic) }
        } else { micMeter = nil }
    }

    private func sync(_ key: String, _ g: Group, allowed: Bool, uid: String?, device: AudioObjectID) {
        let fresh = strips[key] == nil
        var s = strips[key] ?? Strip()
        defer { strips[key] = s }
        let now = Date(), goal = target(key)
        if g.plays { s.heard = now }
        if goal < 0.999 { s.flat = now }
        // A fader stays a few seconds after it is back at full, so dragging along the top is smooth.
        let wasFader = s.tap.map { $0.mode != .meter } ?? false
        // Solo leaves apps alone that make no sound, there are dozens of them.
        let concerned = g.plays || wasFader || saved.apps[key] != nil
        let wantsFader = concerned && goal < 0.999 || wasFader && now.timeIntervalSince(s.flat) < 5
        var mode: Tap.Mode?
        if allowed {
            if wantsFader, let uid { mode = .fader(uid: uid, device: device) }
            else if watched, g.plays { mode = .meter }
        }
        guard let mode else { s.tap?.close(); s.tap = nil; return }
        let objects = g.objects.sorted()
        if let tap = s.tap, tap.mode == mode, tap.objects == objects, tap.alive {
            tap.live.pointee.target = goal
            if mode != .meter {
                if g.plays { do { try tap.wake() } catch { s.tap?.close(); s.tap = nil } }
                else if now.timeIntervalSince(s.heard) > 10 { tap.rest() }
            }
            return
        }
        guard now >= s.retry else { return }
        let old = s.tap
        do {
            let crossfade = mode != .meter && wasFader
            s.tap = try Tap(objects, mode, from: crossfade ? 0 : mode == .meter ? 1 : (fresh ? goal : 1), to: goal)
            s.error = ""
            if let old {
                if crossfade { old.live.pointee.target = 0 }
                DispatchQueue.main.asyncAfter(deadline: .now() + (crossfade ? 0.15 : 0)) { old.close() }
            }
        } catch {
            old?.close()
            s.tap = nil
            s.retry = now.addingTimeInterval(3)
            s.error = (error as? Refused)?.text ?? error.localizedDescription
        }
    }

    // MARK: What the widget sees

    private func json(_ d: Device?, _ stored: Float? = nil) -> [String: Any] {
        guard let d else { return ["name": "", "uid": "", "volume": 0, "canVolume": false, "canMute": false, "muted": false] }
        return ["name": d.name, "uid": d.uid, "volume": short(stored ?? d.volume), "canVolume": d.canVolume, "canMute": d.canMute, "muted": d.muted]
    }

    func state() -> [String: Any] {
        let ins = devices(inputs), outs = devices(outputs)
        let mic = ins.first { $0.id == standard(inputs) }, out = outs.first { $0.id == standard(outputs) }
        var m = json(mic, mic.flatMap { $0.mutesByLevel && $0.muted ? saved.micLevels[$0.uid] : nil })
        m["muted"] = micMuted
        m["users"] = groups.values.filter(\.records).map(\.owner.name).sorted()
        // Inputs the button can't reach, named only when they matter.
        m["open"] = ins.filter { !$0.canMute && ($0.id == mic?.id || $0.id.flag(kAudioDevicePropertyDeviceIsRunningSomewhere)) }.map(\.name)
        m["permission"] = Permission.mic
        let now = Date()
        let shown = groups.values.filter { g in
            let s = strips[g.owner.key], set = setting(g.owner.key)
            return g.plays || set.volume < 0.999 || set.muted || solo.contains(g.owner.key) || now.timeIntervalSince(s?.heard ?? .distantPast) < 900
        }
        let apps = shown.sorted { $0.owner.name.localizedCaseInsensitiveCompare($1.owner.name) == .orderedAscending }.map { g -> [String: Any] in
            let s = setting(g.owner.key)
            return ["key": g.owner.key, "name": g.owner.name, "icon": icon(g.owner), "volume": short(s.volume),
                    "muted": s.muted, "solo": solo.contains(g.owner.key), "plays": g.plays, "error": strips[g.owner.key]?.error ?? ""]
        }
        func names(_ list: [Device]) -> [[String: String]] { list.map { ["uid": $0.uid, "name": $0.name] } }
        return ["type": "state", "mic": m, "out": json(out), "apps": apps, "inputs": names(ins), "outputs": names(outs), "permission": Permission.tap]
    }

    /// Peaks since the last call, after the fader. Nil while nothing runs that has a level.
    func levels() -> [String: Any]? {
        var apps: [String: [Double]] = [:], sum: (Float, Float) = (0, 0)
        for (key, s) in strips {
            guard let tap = s.tap, tap.running else { continue }
            let g: Float = tap.mode == .meter ? 1 : tap.live.pointee.current, l = tap.levels()
            apps[key] = [short(l.0 * g), short(l.1 * g)]
            sum.0 += l.0 * g * l.0 * g; sum.1 += l.1 * g * l.1 * g
        }
        let mic = micMeter?.levels()
        if apps.isEmpty && mic == nil { return nil }
        return ["type": "levels", "apps": apps, "out": [short(sqrt(sum.0)), short(sqrt(sum.1))], "mic": micMuted ? [0, 0] : [short(mic?.0 ?? 0), short(mic?.1 ?? 0)]]
    }

    private func icon(_ o: Owner) -> String {
        let id = SHA256.hash(data: Data(o.path.utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
        if icons[id] == nil {
            let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 192, pixelsHigh: 192, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
                                       isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            NSWorkspace.shared.icon(forFile: o.path).draw(in: NSRect(x: 0, y: 0, width: 192, height: 192))
            NSGraphicsContext.restoreGraphicsState()
            icons[id] = rep.representation(using: .png, properties: [:]) ?? Data()
        }
        return id
    }
    func picture(_ id: String) -> Data? { icons[id].flatMap { $0.isEmpty ? nil : $0 } }

    // MARK: What the widget may do

    func set(_ body: [String: Any]) throws {
        let volume = (body["volume"] as? NSNumber).map { max(0, min(1, $0.floatValue)) }, muted = body["muted"] as? Bool
        switch body["target"] as? String {
        case "mic":
            if let muted {
                muteMics(muted)
                if muted, let d = Device(standard(inputs), inputs), !d.muted { throw Refused("\(d.name) lässt sich vom Mac aus nicht stummschalten") }
            }
            if let volume, let d = Device(standard(inputs), inputs) {
                if d.mutesByLevel && d.muted && micMuted { saved.micLevels[d.uid] = volume; save() } else { d.setVolume(volume) }
            }
            if let uid = body["device"] as? String { try choose(uid, inputs) }
        case "out":
            guard let d = Device(standard(outputs), outputs) else { throw Refused("Kein Ausgabegerät") }
            if let volume { d.setVolume(volume) }
            if let muted {
                if d.mutesByLevel {
                    if muted { saved.micLevels["out:" + d.uid] = d.volume; d.setVolume(0) }
                    else { d.setVolume(saved.micLevels.removeValue(forKey: "out:" + d.uid) ?? 0.3) }
                    save()
                } else { d.setMuteSwitch(muted) }
            }
            if let uid = body["device"] as? String { try choose(uid, outputs) }
        case "app":
            guard let key = body["key"] as? String, groups[key] != nil else { throw Refused("Diese App läuft nicht mehr") }
            guard Permission.tap == "ok" else { throw Refused("Die Freigabe für App-Ton fehlt noch") }
            var s = setting(key)
            if let volume { s.volume = volume }
            if let muted { s.muted = muted }
            if let on = body["solo"] as? Bool { if on { solo.insert(key) } else { solo.remove(key) } }
            saved.apps[key] = s.volume > 0.999 && !s.muted ? nil : s
            save()
            // The tap already there follows at once; the next round builds what is missing.
            for (k, strip) in strips { strip.tap?.live.pointee.target = target(k) }
            if (strips[key]?.tap.map { $0.mode == .meter } ?? true) || body["solo"] != nil { tick() }
        default: throw Refused("Unbekannter Regler")
        }
    }

    private func choose(_ uid: String, _ scope: Scope) throws {
        guard let d = devices(scope).first(where: { $0.uid == uid }) else { throw Refused("Das Gerät ist nicht mehr da") }
        guard system.set(scope == inputs ? kAudioHardwarePropertyDefaultInputDevice : kAudioHardwarePropertyDefaultOutputDevice, d.id) else {
            throw Refused("macOS nimmt \(d.name) nicht als Standard an")
        }
    }
}

// MARK: - Web server on 127.0.0.1

final class Client {
    let link: NWConnection
    private var buffer = Data(), live = false, waiting = 0
    var last = ""
    init(_ link: NWConnection) {
        self.link = link
        link.stateUpdateHandler = { [weak self] s in
            switch s { case .failed, .cancelled: if let self { drop(self) }; default: break }
        }
        link.start(queue: .main)
        read()
        DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in if let self, !self.live { self.link.cancel() } }
    }

    private func read() {
        link.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self] data, _, done, error in
            guard let self else { return }
            if let data { self.buffer.append(data) }
            if self.buffer.count > 65536 { self.link.cancel(); return }
            if self.live { self.frames() } else { self.request() }
            if done || error != nil { self.link.cancel() } else { self.read() }
        }
    }

    private func request() {
        guard let end = buffer.range(of: Data("\r\n\r\n".utf8)) else { return }
        let lines = String(decoding: buffer[..<end.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            guard let colon = line.firstIndex(of: ":") else { continue }
            headers[line[..<colon].lowercased()] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
        }
        let size = Int(headers["content-length"] ?? "0") ?? -1
        guard size >= 0, size <= 4096 else { return answer(400, ["error": "Ungültige Anfrage"]) }
        guard buffer.distance(from: end.upperBound, to: buffer.endIndex) >= size else { return }
        let body = Data(buffer[end.upperBound...].prefix(size)), first = lines[0].split(separator: " ")
        buffer = Data()
        guard first.count == 3 else { return answer(400, ["error": "Ungültige Anfrage"]) }
        guard ["127.0.0.1:\(port)", "localhost:\(port)"].contains(headers["host"] ?? "") else { return answer(403, ["error": "Nur auf diesem Mac"]) }
        let given = SHA256.hash(data: Data((headers["authorization"] ?? "").utf8)), right = SHA256.hash(data: Data("Bearer \(token)".utf8))
        guard given == right else { return answer(401, ["error": "Schlüssel abgelehnt"]) }
        let path = String(first[1])
        switch (first[0], path) {
        case ("GET", "/v1/state"): answer(200, mixer.state())
        case ("GET", "/v1/live"):
            guard let key = headers["sec-websocket-key"] else { return answer(400, ["error": "Nur als WebSocket"]) }
            let accept = Data(Insecure.SHA1.hash(data: Data((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").utf8))).base64EncodedString()
            link.send(content: Data("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: \(accept)\r\n\r\n".utf8), completion: .contentProcessed { _ in })
            live = true
            viewersChanged()
        case ("POST", "/v1/set"), ("POST", "/v1/allow"):
            guard let json = (try? JSONSerialization.jsonObject(with: body)) as? [String: Any] else { return answer(400, ["error": "Ungültige Anfrage"]) }
            if path == "/v1/allow" { allow(json["what"] as? String ?? ""); return answer(200, ["ok": true]) }
            do { try mixer.set(json); answer(200, ["ok": true]) }
            catch { answer(200, ["ok": false, "error": (error as? Refused)?.text ?? error.localizedDescription]) }
            pushState()
        default:
            if first[0] == "GET", path.hasPrefix("/v1/icon/"), path.hasSuffix(".png"), let png = mixer.picture(String(path.dropFirst(9).dropLast(4))) {
                return answer(200, png, "image/png")
            }
            answer(404, ["error": "Nicht gefunden"])
        }
    }

    private func answer(_ code: Int, _ json: [String: Any]) { answer(code, (try? JSONSerialization.data(withJSONObject: json)) ?? Data(), "application/json") }
    private func answer(_ code: Int, _ data: Data, _ type: String) {
        let head = "HTTP/1.1 \(code) \(code == 200 ? "OK" : "Error")\r\nContent-Type: \(type)\r\nContent-Length: \(data.count)\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
        link.send(content: Data(head.utf8) + data, completion: .contentProcessed { [link] _ in link.cancel() })
    }

    var watching: Bool { live }
    /// Meters are dropped rather than queued when the reader falls behind.
    func push(_ text: String, droppable: Bool) {
        guard live, !(droppable && waiting > 3) else { return }
        if waiting > 100 { link.cancel(); return }
        frame(0x81, Data(text.utf8))
    }
    private func frame(_ kind: UInt8, _ data: Data) {
        var head = Data([kind])
        if data.count < 126 { head.append(UInt8(data.count)) }
        else if data.count < 65536 { head.append(contentsOf: [126, UInt8(data.count >> 8), UInt8(data.count & 255)]) }
        else { head.append(127); for shift in stride(from: 56, through: 0, by: -8) { head.append(UInt8((data.count >> shift) & 255)) } }
        waiting += 1
        link.send(content: head + data, completion: .contentProcessed { [weak self] _ in self?.waiting -= 1 })
    }
    /// The widget sends nothing here, only the protocol's own ping and close arrive.
    private func frames() {
        while true {
            let b = [UInt8](buffer)
            guard b.count >= 2 else { return }
            var at = 2, size = Int(b[1] & 127)
            if size == 126 { guard b.count >= 4 else { return }; size = Int(b[2]) << 8 | Int(b[3]); at = 4 }
            else if size == 127 { link.cancel(); return }
            let mask = b[1] & 128 != 0 ? at : -1
            if mask >= 0 { at += 4 }
            guard b.count >= at + size else { return }
            var body = Array(b[at..<at + size])
            if mask >= 0 { for i in body.indices { body[i] ^= b[mask + i % 4] } }
            buffer = Data(b[(at + size)...])
            switch b[0] & 15 { case 8: frame(0x88, Data(body)); link.cancel(); return; case 9: frame(0x8A, Data(body)); default: break }
        }
    }
}

let mixer = Mixer()
var clients: [ObjectIdentifier: Client] = [:]
var beat = 0

func drop(_ c: Client) { clients[ObjectIdentifier(c)] = nil; viewersChanged() }
func viewersChanged() {
    let now = clients.values.contains { $0.watching }
    if now != mixer.watched { mixer.watched = now; mixer.tick() }
    pushState()
}
func pushState() {
    let watching = clients.values.filter(\.watching)
    guard !watching.isEmpty, let data = try? JSONSerialization.data(withJSONObject: mixer.state(), options: .sortedKeys) else { return }
    let text = String(decoding: data, as: UTF8.self)
    for c in watching where c.last != text { c.last = text; c.push(text, droppable: false) }
}
/// macOS asks only once. After a no, the way leads through System Settings.
func allow(_ what: String) {
    let pane: String
    switch what {
    case "tap": pane = "Privacy_AudioCapture"; if Permission.tap == "ask" { return Permission.askTap() }
    case "mic": pane = "Privacy_Microphone"; if Permission.mic == "ask" { return AVCaptureDevice.requestAccess(for: .audio) { _ in } }
    default: return
    }
    if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") { NSWorkspace.shared.open(url) }
}

// MARK: - Start

// Dashledge holds the other end of standard input. When it goes, so does the mixer.
Thread.detachNewThread { while readLine() != nil {}; exit(0) }

system.set(kAudioHardwarePropertySleepingIsAllowed, UInt32(1))
// After a restart of the audio system every ID is stale. Dashledge starts the mixer again.
var restarted = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyServiceRestarted, mScope: global, mElement: 0)
AudioObjectAddPropertyListenerBlock(system, &restarted, .main) { _, _ in exit(1) }

let setup = NWParameters.tcp
setup.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: port)!)
setup.allowLocalEndpointReuse = true
let listener = try NWListener(using: setup)
listener.newConnectionHandler = { link in let c = Client(link); clients[ObjectIdentifier(c)] = c }
listener.stateUpdateHandler = { if case let .failed(e) = $0 { FileHandle.standardError.write(Data("Port \(port): \(e)\n".utf8)); exit(1) } }
listener.start(queue: .main)

// Every 50 ms a meter reading; every 250 ms a look at apps and devices.
let clock = DispatchSource.makeTimerSource(queue: .main)
clock.schedule(deadline: .now(), repeating: .milliseconds(50), leeway: .milliseconds(5))
clock.setEventHandler {
    beat += 1
    if beat % 5 == 0 { mixer.tick(); pushState() }
    if mixer.watched, let levels = mixer.levels(), let data = try? JSONSerialization.data(withJSONObject: levels) {
        let text = String(decoding: data, as: UTF8.self)
        for c in clients.values { c.push(text, droppable: true) }
    }
}
clock.resume()

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
app.run()
