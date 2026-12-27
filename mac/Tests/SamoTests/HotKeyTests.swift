import XCTest
@testable import Samo

final class HotKeyTests: XCTestCase {
    func testHoldRecordsUntilRelease() {
        var k = HotKeyLogic()
        XCTAssertEqual(k.keyDown(at: 0), .start)
        XCTAssertEqual(k.keyUp(at: 2), .finish)
        XCTAssertFalse(k.isActive)
    }

    func testSingleTapIsCancelled() {
        var k = HotKeyLogic()
        XCTAssertEqual(k.keyDown(at: 0), .start)
        XCTAssertNil(k.keyUp(at: 0.1))
        XCTAssertEqual(k.tapExpired(at: 0.5), .cancel)
        XCTAssertFalse(k.isActive)
    }

    func testDoubleTapRecordsHandsFreeUntilTheNextPress() {
        var k = HotKeyLogic()
        XCTAssertEqual(k.keyDown(at: 0), .start)
        XCTAssertNil(k.keyUp(at: 0.1))
        XCTAssertNil(k.keyDown(at: 0.25))
        XCTAssertNil(k.keyUp(at: 0.3))
        XCTAssertNil(k.tapExpired(at: 0.5))
        XCTAssertNil(k.otherKeyDown())
        XCTAssertTrue(k.isActive)
        XCTAssertEqual(k.keyDown(at: 9), .finish)
        XCTAssertNil(k.keyUp(at: 9.1))
        XCTAssertFalse(k.isActive)
    }

    func testAnotherKeyWhileHoldingIsAShortcut() {
        var k = HotKeyLogic()
        XCTAssertEqual(k.keyDown(at: 0), .start)
        XCTAssertEqual(k.otherKeyDown(), .cancel)
        XCTAssertNil(k.keyUp(at: 1))
    }
}

final class EngineEventTests: XCTestCase {
    func testDecodesTheCoresEvents() {
        func event(_ s: String) -> EngineEvent? { EngineEvent(json: Data(s.utf8)) }
        XCTAssertEqual(event(#"{"type":"ready","languages":["en"]}"#), .ready)
        XCTAssertEqual(event(#"{"type":"missing","packs":["vad"]}"#), .missing(["vad"]))
        XCTAssertEqual(
            event(#"{"type":"final","id":3,"text":"Hi.","language":"en","audio_seconds":1.5,"wait_ms":80}"#),
            .final(id: 3, text: "Hi.", language: "en", seconds: 1.5))
        XCTAssertEqual(
            event(#"{"type":"partial","id":3,"text":"Hi you","unsure":3}"#), .partial(id: 3, text: "Hi you", unsure: 3))
        XCTAssertNil(event("{}"))
    }

    func testCatalogReachesTheApp() {
        let models = ModelStore()
        XCTAssertEqual(models.name(of: "uz-Latn"), "Uzbek (Latin)")
        XCTAssertGreaterThan(models.languages.count, 70)
    }

    func testSettingsSurviveAnUpdate() throws {
        // saved by the first version: some are missing, one has another name and one another type
        let old = #"{"languages":["ru"],"key":"fn","vocabulary":"samo, tiny asr\n Tashkent ,","preview":false,"spokenLineBreaks":false}"#
        let s = try JSONDecoder().decode(Settings.self, from: Data(old.utf8))
        XCTAssertEqual(s.languages, ["ru"])
        XCTAssertEqual(s.key, .fn)
        XCTAssertFalse(s.preview)
        XCTAssertEqual(s.vocabulary, ["samo", "tiny asr", "Tashkent"])
        XCTAssertFalse(s.spokenCommands)
        XCTAssertEqual(s.historyDays, 30)
        XCTAssertEqual(try JSONDecoder().decode(Settings.self, from: JSONEncoder().encode(s)), s)
    }

    func testFitsTheTextAtTheCursor() {
        let field = FieldContext(before: "This is ", after: "", selection: "")
        XCTAssertEqual(field.fit("The end.", language: "en"), "the end.")
    }

    func testPreviewMarksTheUnsureEnd() {
        let m = PanelModel()
        m.show("Привет мир", unsure: 4)
        XCTAssertEqual(m.sure, "Привет")
        XCTAssertEqual(m.unsure, " мир")
        m.show("ab", unsure: 9)
        XCTAssertEqual(m.unsure, "ab")
    }

    func testHistoryKeepsAndForgets() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let h = HistoryStore(folder: folder)
        h.add(Dictation(date: Date().addingTimeInterval(-10 * 86_400), text: "old one", language: "en", seconds: 6, wait: 0.3))
        h.add(Dictation(text: "one two three four", language: "en", seconds: 6, wait: 0.1))
        XCTAssertEqual(HistoryStore(folder: folder).items, h.items)
        XCTAssertEqual(h.words, 6)
        XCTAssertEqual(h.wordsPerMinute, 30)
        h.keep(days: 1)
        XCTAssertEqual(h.items.map(\.text), ["one two three four"])
        h.keep(days: 0)
        XCTAssertEqual(h.items.count, 1) // still there for "paste last"
        XCTAssertTrue(HistoryStore(folder: folder).items.isEmpty)
    }
}
