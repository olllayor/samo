import AppKit
import ApplicationServices
import Carbon.HIToolbox
import CSamo

/// What is around the cursor in the app in front. Read on this Mac, used for one dictation, then forgotten.
struct FieldContext {
    var before = ""
    var after = ""
    var selection = ""

    /// Asks the app in front through the accessibility API. It can take some 100 ms, so not on the main thread. Apps that
    /// don't answer give an empty context.
    static func read() -> FieldContext {
        var context = FieldContext()
        guard let element = focusedElement(), let range = selectedRange(of: element) else { return context }
        if range.length > 0, range.length < 20_000 { context.selection = string(range, in: element) ?? "" }
        let start = max(range.location - 60, 0)
        if range.location > 0 {
            context.before = string(CFRange(location: start, length: range.location - start), in: element) ?? ""
        }
        // a range that ends behind the text is an error in some apps, so only as far as the text goes
        var count: CFTypeRef?
        AXUIElementCopyAttributeValue(element, kAXNumberOfCharactersAttribute as CFString, &count)
        let end = range.location + range.length
        let left = min(((count as? NSNumber)?.intValue ?? end) - end, 20)
        if left > 0 { context.after = string(CFRange(location: end, length: left), in: element) ?? "" }
        return context
    }

    private static func focusedElement() -> AXUIElement? {
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.15)
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(system, kAXFocusedUIElementAttribute as CFString, &value) == .success,
              let value, CFGetTypeID(value) == AXUIElementGetTypeID()
        else { return nil }
        let element = value as! AXUIElement
        AXUIElementSetMessagingTimeout(element, 0.15)
        return element
    }

    private static func selectedRange(of element: AXUIElement) -> CFRange? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXSelectedTextRangeAttribute as CFString, &value) == .success,
              let value, CFGetTypeID(value) == AXValueGetTypeID()
        else { return nil }
        var range = CFRange()
        return AXValueGetValue(value as! AXValue, .cfRange, &range) ? range : nil
    }

    private static func string(_ range: CFRange, in element: AXUIElement) -> String? {
        var range = range
        var text: CFTypeRef?
        guard let argument = AXValueCreate(.cfRange, &range),
              AXUIElementCopyParameterizedAttributeValue(
                  element, kAXStringForRangeParameterizedAttribute as CFString, argument, &text) == .success
        else { return nil }
        return text as? String
    }

    /// `text` with the space, capital and full stop that this place needs.
    func fit(_ text: String, language: String) -> String {
        take(samo_fit(text, before, after, language)) ?? text
    }
}

/// Puts text where the cursor is.
///
/// It pastes, because that works in nearly every app and is instant for long text, then gives the clipboard back.
enum Inserter {
    enum Outcome { case inserted, copied(reason: String) }

    static func insert(_ text: String) -> Outcome {
        let board = NSPasteboard.general
        if IsSecureEventInputEnabled() {
            put(text, on: board)
            return .copied(reason: "A password field is active. Copied instead.")
        }
        guard AXIsProcessTrusted() else {
            put(text, on: board)
            return .copied(reason: "samo may not paste yet. Copied instead.")
        }
        let saved = contents(of: board)
        put(text, on: board, temporary: true)
        let ours = board.changeCount
        pressCommandV()
        // The app reads the clipboard when it handles the key press, a moment later.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            guard board.changeCount == ours else { return } // the user copied something meanwhile
            board.clearContents()
            if !saved.isEmpty { board.writeObjects(saved) }
        }
        return .inserted
    }

    static func copy(_ text: String) { put(text, on: .general) }

    private static func put(_ text: String, on board: NSPasteboard, temporary: Bool = false) {
        let item = NSPasteboardItem()
        item.setString(text, forType: .string)
        if temporary {
            // clipboard managers skip these: http://nspasteboard.org
            item.setString("", forType: .init("org.nspasteboard.TransientType"))
            item.setString("", forType: .init("org.nspasteboard.ConcealedType"))
        }
        board.clearContents()
        board.writeObjects([item])
    }

    private static func contents(of board: NSPasteboard) -> [NSPasteboardItem] {
        (board.pasteboardItems ?? []).map { old in
            let copy = NSPasteboardItem()
            for type in old.types {
                if let data = old.data(forType: type) { copy.setData(data, forType: type) }
            }
            return copy
        }
    }

    private static func pressCommandV() {
        // a private source, so that a modifier the user still holds is not added to the shortcut
        let source = CGEventSource(stateID: .privateState)
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(kVK_ANSI_V), keyDown: down)
            event?.flags = .maskCommand
            event?.setIntegerValueField(.eventSourceUserData, value: HotKeyMonitor.ownEvent)
            event?.post(tap: .cgSessionEventTap)
        }
    }
}
