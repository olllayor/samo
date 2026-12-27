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
            .final(id: 3, text: "Hi."))
        XCTAssertNil(event("{}"))
    }

    func testCatalogReachesTheApp() {
        let models = ModelStore()
        XCTAssertEqual(models.name(of: "uz-Latn"), "Uzbek (Latin)")
        XCTAssertGreaterThan(models.languages.count, 70)
    }

    func testVocabularyIsSplitOnCommasAndLines() {
        var s = Settings()
        s.vocabulary = "samo, tiny asr\n Tashkent ,"
        XCTAssertEqual(s.vocabularyList, ["samo", "tiny asr", "Tashkent"])
    }
}
