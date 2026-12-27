import AppKit
import ApplicationServices
import Carbon.HIToolbox

/// Puts text where the cursor is, in whatever app is in front.
///
/// It pastes, because that works in nearly every app and is instant for long text, then gives the clipboard back.
enum Inserter {
    enum Outcome { case inserted, copied(reason: String) }

    static func insert(_ text: String) -> Outcome {
        let board = NSPasteboard.general
        if IsSecureEventInputEnabled() {
            put(text, on: board)
            return .copied(reason: "A password field is active. The text is on the clipboard.")
        }
        guard AXIsProcessTrusted() else {
            put(text, on: board)
            return .copied(reason: "samo needs the Accessibility permission. The text is on the clipboard.")
        }
        let saved = contents(of: board)
        put((needsSpace() ? " " : "") + text, on: board, temporary: true)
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
            event?.post(tap: .cgSessionEventTap)
        }
    }

    /// True when the cursor is right behind a word or a sentence end, as after the previous dictation. Apps that don't
    /// tell what is before the cursor get no space.
    private static func needsSpace() -> Bool {
        var focused: CFTypeRef?
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.2)
        guard AXUIElementCopyAttributeValue(system, kAXFocusedUIElementAttribute as CFString, &focused) == .success,
              let focused, CFGetTypeID(focused) == AXUIElementGetTypeID()
        else { return false }
        let element = focused as! AXUIElement
        AXUIElementSetMessagingTimeout(element, 0.2)
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXSelectedTextRangeAttribute as CFString, &value) == .success,
              let value, CFGetTypeID(value) == AXValueGetTypeID()
        else { return false }
        var range = CFRange()
        guard AXValueGetValue(value as! AXValue, .cfRange, &range), range.location > 0 else { return false }
        var before = CFRange(location: range.location - 1, length: 1)
        var text: CFTypeRef?
        guard let argument = AXValueCreate(.cfRange, &before),
              AXUIElementCopyParameterizedAttributeValue(
                  element, kAXStringForRangeParameterizedAttribute as CFString, argument, &text) == .success,
              let last = (text as? String)?.last
        else { return false }
        return last.isLetter || last.isNumber || ".,!?:;…)”\"".contains(last)
    }
}
