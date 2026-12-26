// env: HYPERBOX_DATA_DIR=contacts-data
import QtQuick
import Hyperbox
import "../../../ui/tests/support"

// The production worker and composer use a private offline profile for this test.
Item {
    id: test
    readonly property bool busy: driver.busy
    property var result: null
    property var bookId: 0
    function send(action, params = {}) {
        result = null
        Composer.contactRequest(JSON.stringify(Object.assign({action, book: bookId}, params)), "")
    }
    function loadCards() {
        send("import", {file: String(Qt.resolvedUrl("fixtures/contacts.vcf"))})
    }
    function hasContact() {
        return Composer.suggest("ana@example", "[]").includes("ana@example.org")
    }
    Connections {
        target: Composer
        function onContactResult(text) {
            test.result = JSON.parse(text)
            if (test.result.error) driver.fail(test.result.error)
        }
    }
    StepDriver {
        id: driver
        steps: [
            { what: "create an offline book", then: () => test.send("load") },
            { what: "import vCards", until: () => !!test.result?.book, then: () => {
                test.bookId = test.result.book.id
                test.loadCards()
            } },
            { what: "refresh recipient suggestions", until: () => test.result?.total === 1 && test.hasContact(), then: () => {
                if (test.result.rows[0].fields.emails.length !== 2) driver.fail("aliases were lost")
                test.loadCards()
            } },
            { what: "repeat and delete", until: () => test.result?.total === 1, then: () => {
                test.send("remove", {id: test.result.rows[0].id})
            } },
            { what: "recipient suggestions reflect deletion", until: () => test.result?.total === 0 && !test.hasContact() }
        ]
    }
}
