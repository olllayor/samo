import AppKit

/// The modifier key that starts a dictation. Right-hand ones, because hardly any shortcut uses them.
enum HotKey: String, Codable, CaseIterable, Identifiable {
    case rightOption, rightCommand, rightControl, fn

    var id: String { rawValue }

    /// As on a key cap.
    var symbol: String {
        switch self {
        case .rightOption: "⌥"
        case .rightCommand: "⌘"
        case .rightControl: "⌃"
        case .fn: "fn"
        }
    }

    var name: String {
        switch self {
        case .rightOption: "Right Option"
        case .rightCommand: "Right Command"
        case .rightControl: "Right Control"
        case .fn: "Fn (Globe)"
        }
    }

    var keyCode: Int64 {
        switch self {
        case .rightOption: 61
        case .rightCommand: 54
        case .rightControl: 62
        case .fn: 63
        }
    }

    /// The flag that is set while this very key is down (NX_DEVICER… in IOLLEvent.h, which tells left from right).
    var mask: UInt64 {
        switch self {
        case .rightOption: 0x40
        case .rightCommand: 0x10
        case .rightControl: 0x2000
        case .fn: CGEventFlags.maskSecondaryFn.rawValue
        }
    }
}

/// What the key presses mean. Hold: record until release. Double tap: record hands-free until the next press.
struct HotKeyLogic {
    enum Action: Equatable { case start, finish, cancel }
    private enum State: Equatable { case idle, held(since: TimeInterval), tapped(at: TimeInterval), handsFree }

    /// A shorter press is a tap.
    static let tap: TimeInterval = 0.3
    /// How soon the second tap has to follow.
    static let gap: TimeInterval = 0.35

    private var state = State.idle

    var isActive: Bool { state != .idle }
    var isHandsFree: Bool { state == .handsFree }

    mutating func keyDown(at t: TimeInterval) -> Action? {
        switch state {
        case .idle:
            state = .held(since: t)
            return .start
        case .tapped:
            state = .handsFree // the recording has been running since the first tap
            return nil
        case .handsFree:
            state = .idle
            return .finish
        case .held:
            return nil
        }
    }

    mutating func keyUp(at t: TimeInterval) -> Action? {
        guard case .held(let since) = state else { return nil }
        if t - since < Self.tap {
            state = .tapped(at: t)
            return nil
        }
        state = .idle
        return .finish
    }

    /// Called `gap` after a tap: no second one came, so it was an accident.
    mutating func tapExpired(at t: TimeInterval) -> Action? {
        guard case .tapped(let at) = state, t - at >= Self.gap else { return nil }
        state = .idle
        return .cancel
    }

    /// Another key went down. While holding, the user is typing a shortcut or a special character, not dictating.
    mutating func otherKeyDown() -> Action? {
        switch state {
        case .held, .tapped:
            state = .idle
            return .cancel
        case .idle, .handsFree:
            return nil
        }
    }

    mutating func reset() { state = .idle }
}

/// Watches the keyboard in every app. Needs the Accessibility permission.
final class HotKeyMonitor {
    var key = HotKey.rightOption {
        didSet { if key != oldValue { logic.reset() } }
    }
    /// `edit`: Shift was down too, which means "change the selected text" and not "write".
    var onStart: (_ edit: Bool) -> Void = { _ in }
    var onHandsFree: () -> Void = {}
    var onFinish: () -> Void = {}
    /// `byUser`: with Escape, and not because the key turned out to be part of a shortcut or a stray tap.
    var onCancel: (_ byUser: Bool) -> Void = { _ in }
    var onPasteLast: () -> Void = {}
    /// When the user last typed or clicked. Until then the cursor is where the last dictation left it.
    private(set) var lastInput: TimeInterval = 0

    /// Marks the key presses samo makes itself.
    static let ownEvent: Int64 = 0x73616D6F

    private var logic = HotKeyLogic()
    private var tap: CFMachPort?
    private var source: CFRunLoopSource?

    var isRunning: Bool { tap != nil }

    /// False without the permission.
    @discardableResult
    func start() -> Bool {
        if tap != nil { return true }
        let events = [CGEventType.flagsChanged, .keyDown, .leftMouseDown, .rightMouseDown, .otherMouseDown]
            .reduce(CGEventMask(0)) { $0 | 1 << CGEventMask($1.rawValue) }
        tap = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .defaultTap, eventsOfInterest: events,
            callback: { _, type, event, context in
                guard let context else { return Unmanaged.passUnretained(event) }
                let monitor = Unmanaged<HotKeyMonitor>.fromOpaque(context).takeUnretainedValue()
                return monitor.handle(type, event) ? nil : Unmanaged.passUnretained(event)
            },
            userInfo: Unmanaged.passUnretained(self).toOpaque()
        )
        guard let tap else { return false }
        source = CFMachPortCreateRunLoopSource(nil, tap, 0)
        CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
        CGEvent.tapEnable(tap: tap, enable: true)
        return true
    }

    /// The dictation ended for another reason.
    func reset() { logic.reset() }

    /// True swallows the event.
    private func handle(_ type: CGEventType, _ event: CGEvent) -> Bool {
        if event.getIntegerValueField(.eventSourceUserData) == Self.ownEvent { return false }
        let now = ProcessInfo.processInfo.systemUptime
        switch type {
        case .tapDisabledByTimeout, .tapDisabledByUserInput:
            // key events may have been missed, so a held key could seem stuck
            if let tap { CGEvent.tapEnable(tap: tap, enable: true) }
            if logic.isActive {
                logic.reset()
                onCancel(false)
            }
        case .leftMouseDown, .rightMouseDown, .otherMouseDown:
            lastInput = now
        case .flagsChanged:
            guard event.getIntegerValueField(.keyboardEventKeycode) == key.keyCode else { break }
            if event.flags.rawValue & key.mask != 0 {
                let edit = event.flags.contains(.maskShift)
                let wasHandsFree = logic.isHandsFree
                send(logic.keyDown(at: now), edit: edit)
                if logic.isHandsFree, !wasHandsFree { onHandsFree() }
            } else {
                send(logic.keyUp(at: now))
                DispatchQueue.main.asyncAfter(deadline: .now() + HotKeyLogic.gap + 0.01) { [weak self] in
                    guard let self else { return }
                    self.send(self.logic.tapExpired(at: ProcessInfo.processInfo.systemUptime))
                }
            }
        case .keyDown:
            let code = event.getIntegerValueField(.keyboardEventKeycode)
            if logic.isActive, code == 53 { // Escape
                logic.reset()
                onCancel(true)
                return true
            }
            let modifiers = event.flags.intersection([.maskCommand, .maskControl, .maskAlternate, .maskShift])
            if code == 9, modifiers == [.maskCommand, .maskControl] { // ⌃⌘V
                if event.getIntegerValueField(.keyboardEventAutorepeat) == 0 { onPasteLast() }
                return true
            }
            lastInput = now
            send(logic.otherKeyDown())
        default:
            break
        }
        return false
    }

    private func send(_ action: HotKeyLogic.Action?, edit: Bool = false) {
        switch action {
        case .start: onStart(edit)
        case .finish: onFinish()
        case .cancel: onCancel(false)
        case nil: break
        }
    }
}
