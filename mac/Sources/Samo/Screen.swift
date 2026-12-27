import AppKit
import ApplicationServices
import Carbon.HIToolbox

/// The text in the window in front, for the names in it. Used for one dictation, then forgotten.
enum Screen {
    private static let maxTime: TimeInterval = 0.3
    private static let maxLength = 6000

    /// Goes outward from the cursor, so that the nearest text comes first and a big window is cut where it matters least.
    /// Not for the main thread. Empty for apps that don't answer.
    static func read() -> String {
        // a password is being typed, so stay out of that window
        guard !IsSecureEventInputEnabled(), var element = FieldContext.focusedElement() else { return "" }
        var walk = Walk(deadline: ProcessInfo.processInfo.systemUptime + maxTime)
        walk.add(element)
        while !walk.isOver, let parent = attribute(kAXParentAttribute, of: element).flatMap(asElement) {
            let siblings = children(of: parent)
            let place = siblings.firstIndex(of: element) ?? siblings.count
            siblings[..<place].reversed().forEach { walk.add($0, backwards: true) } // the last message of a chat first
            siblings.dropFirst(place + 1).forEach { walk.add($0) }
            if attribute(kAXRoleAttribute, of: parent) as? String == kAXWindowRole {
                walk.add(text: attribute(kAXTitleAttribute, of: parent) as? String)
                break
            }
            element = parent
        }
        return walk.found.joined(separator: "\n")
    }

    private struct Walk {
        let deadline: TimeInterval
        var found: [String] = []
        var length = 0

        init(deadline: TimeInterval) { self.deadline = deadline }

        var isOver: Bool { length >= maxLength || ProcessInfo.processInfo.systemUptime > deadline }

        mutating func add(_ element: AXUIElement, backwards: Bool = false) {
            if isOver { return }
            switch attribute(kAXRoleAttribute, of: element) as? String {
            case kAXStaticTextRole: add(text: attribute(kAXValueAttribute, of: element) as? String)
            case kAXTextFieldRole, kAXComboBoxRole:
                if attribute(kAXSubroleAttribute, of: element) as? String != kAXSecureTextFieldSubrole {
                    add(text: attribute(kAXValueAttribute, of: element) as? String)
                }
            case kAXTextAreaRole: add(text: visibleText(of: element))
            default:
                let inside = children(of: element)
                for child in backwards ? inside.reversed() : inside { add(child, backwards: backwards) }
            }
        }

        mutating func add(text: String?) {
            guard let text, !text.isEmpty else { return }
            let part = String(text.prefix(maxLength - length))
            found.append(part)
            length += part.count
        }
    }

    /// Only what is in view, because a text can be a whole book. Web pages don't tell what is in view, so there it is the
    /// beginning.
    private static func visibleText(of element: AXUIElement) -> String? {
        guard let range = attribute(kAXVisibleCharacterRangeAttribute, of: element) else {
            return attribute(kAXValueAttribute, of: element) as? String
        }
        var text: CFTypeRef?
        AXUIElementCopyParameterizedAttributeValue(element, kAXStringForRangeParameterizedAttribute as CFString, range, &text)
        return text as? String
    }

    private static func attribute(_ name: String, of element: AXUIElement) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
    }

    private static func asElement(_ value: CFTypeRef) -> AXUIElement? {
        CFGetTypeID(value) == AXUIElementGetTypeID() ? (value as! AXUIElement) : nil
    }

    private static func children(of element: AXUIElement) -> [AXUIElement] {
        attribute(kAXChildrenAttribute, of: element) as? [AXUIElement] ?? []
    }
}
