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

    func testTheLastCorrectionCounts() {
        var s = Settings()
        s.vocabulary = ["Samarkand"]
        s.learn("Nilufar", insteadOf: "Nilufer", always: true)
        XCTAssertEqual(s.vocabulary, ["Nilufar", "Samarkand"])
        XCTAssertEqual(s.replacements.map { [$0.from, $0.to] }, [["Nilufer", "Nilufar"]])
        // the other way round: what led to the first spelling now leads to the second, and nothing goes in circles
        s.learn("Nilufer", insteadOf: "Nilufar", always: true)
        XCTAssertEqual(s.vocabulary, ["Nilufer", "Samarkand"])
        XCTAssertEqual(s.replacements.map { [$0.from, $0.to] }, [["Nilufar", "Nilufer"]])
        // only the capitals
        s.learn("GitHub", insteadOf: "github", always: true)
        XCTAssertEqual(s.replacements.last.map { [$0.from, $0.to] }, ["github", "GitHub"])
        // heard as everyday words, so only listened for
        s.learn("Dilnoza", insteadOf: "deal knows", always: false)
        XCTAssertEqual(s.vocabulary.first, "Dilnoza")
        XCTAssertEqual(s.replacements.count, 2)
    }

    func testLearnsNamesAndNotEverydayWords() {
        func judge(_ from: String, _ to: String, name: Bool = true, _ language: String = "en") -> Bool? {
            Spelling.judge(Correction(from: from, to: to, name: name), language: language, languages: ["en", language])
        }
        XCTAssertEqual(judge("Nilufer", "Nilufar"), true)
        XCTAssertEqual(judge("deal knows", "Dilnoza"), false)
        XCTAssertNil(judge("there", "their", name: false))
        XCTAssertNil(judge("will", "Will"))
        XCTAssertEqual(judge("Нилуфер", "Нилуфар", "ru"), true)
        XCTAssertNil(judge("дом", "том", "ru"))
        XCTAssertEqual(judge("Nilufer", "Nilufar", "ru"), true)
        // no dictionary for the language: a capital has to tell
        XCTAssertEqual(judge("Nilufer", "Nilufar", "uz-Latn"), false)
        XCTAssertNil(judge("kitoblor", "kitoblar", name: false, "uz-Latn"))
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

    func testPanelGoesToTheNearestEdge() {
        let area = CGRect(x: 100, y: 50, width: 1000, height: 800)
        func spot(_ x: Double, _ y: Double) -> PanelSpot {
            PanelSpot(nearest: CGRect(x: x, y: y, width: 200, height: 40), in: area)
        }
        XCTAssertEqual(spot(130, 430), PanelSpot(place: .left, along: 0.5))
        XCTAssertEqual(spot(880, 50 + 760 / 4), PanelSpot(place: .right, along: 0.25))
        XCTAssertEqual(spot(500, 60), PanelSpot(place: .bottom, along: 0.5))
        XCTAssertEqual(spot(300, 805), PanelSpot(place: .top, along: 0.25))
        // let go beyond the end of the edge
        XCTAssertEqual(spot(1090, -20), PanelSpot(place: .right, along: 0))
    }

    func testPanelStaysWhereItWasLeft() throws {
        var s = try JSONDecoder().decode(Settings.self, from: Data(#"{"place":"top"}"#.utf8))
        XCTAssertEqual(s.spot, PanelSpot(place: .top, along: 0.5))
        s.spot = PanelSpot(place: .left, along: 0.8)
        XCTAssertEqual(try JSONDecoder().decode(Settings.self, from: JSONEncoder().encode(s)).spot, s.spot)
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
