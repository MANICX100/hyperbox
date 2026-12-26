import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

Item {
    id: test
    width: 840
    height: 1700
    readonly property bool busy: driver.busy
    function named(item, name) {
        if (item.objectName === name) return item
        for (const child of item.children) {
            const result = named(child, name)
            if (result) return result
        }
        return null
    }
    function get(name) { return named(panel, name) }
    function check(ok, why) { if (!ok) driver.fail(why) }
    function click(name) {
        const item = get(name)
        check(item.visible && item.enabled, name)
        events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    TestEvent { id: events }
    QtObject {
        id: fake
        signal contactResult(string result)
        property var last: ({})
        property var book: ({id: 4400000000123456, label: "People", linked: false})
        function contactRequest(message, password) { last = JSON.parse(message) }
        function done() {
            contactResult(JSON.stringify({book, books: [book], rows: [], total: 0, matches: 0}))
        }
    }
    ContactSettings {
        id: panel
        width: parent.width
        bridge: fake
    }
    StepDriver {
        id: driver
        steps: [
            { what: "open offline", then: () => {
                check(fake.last.action === "load", "start with a local read")
                fake.done()
                click("contactConnect")
            } },
            { what: "choose Proton", until: () => panel.connecting, then: () => {
                get("contactService").activated("proton")
                check(get("protonImport").visible && !get("contactLogin").visible, "file transfer only")
                get("contactService").activated("apple")
                check(get("contactLogin").visible && !panel.oauth, "iCloud uses an app password")
                get("contactService").activated("microsoft")
                check(panel.oauth, "Graph uses OAuth")
                click("contactConnect")
                click("contactBrowse")
            } },
            { what: "add", until: () => panel.browsing, then: () => click("contactAdd") },
            { what: "save locally", until: () => !!panel.editing, then: () => {
                get("contactName").text = "Example"
                get("contactEmails").text = "first@example.org, second@example.org"
                click("contactSave")
                check(fake.last.action === "edit" && fake.last.book === fake.book.id, "address book selection")
                check(fake.last.fields.emails.length === 2, "multiple addresses")
                fake.book = { id: fake.book.id, label: "People", linked: true,
                    connection: {provider: "google", username: "first@example.org"} }
                fake.done()
            } },
            { what: "sync must be confirmed", until: () => panel.book.linked, then: () => {
                click("contactSync")
                check(fake.last.action === "edit", "no immediate write")
                click("contactSync")
                check(fake.last.action === "sync", "send confirmed changes")
                fake.contactResult(JSON.stringify({error: "Offline"}))
                check(!panel.busy && panel.feedback === "Offline", "recover after errors")
            } }
        ]
    }
}
