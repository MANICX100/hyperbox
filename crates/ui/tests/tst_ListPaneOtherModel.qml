import QtQuick
import Hyperbox.Ui
import "support"

// The Inbox and Drafts are two models of one list: after a change from one to the other, each row
// shows its own model's mail. A top thread that left the Inbox just before (an archive) does not
// come back as the first row of the other list.
Item {
    id: test
    readonly property bool busy: driver.busy
    width: 380
    height: 480
    ListModel { id: threads }
    ListModel { id: drafts }
    Component.onCompleted: {
        for (let i = 0; i < 30; i++) threads.append({ threadId: i + 1, from: "Inbox " + i, subject: "thread " + i, date: 1700000000 - i })
        for (let i = 0; i < 3; i++) drafts.append({ entryKey: "d" + i, from: "Draft " + i, subject: "draft " + i, time: "now" })
        list.model = threads
    }
    ListPane { id: list; anchors.fill: parent }
    function shows(model) {
        for (let i = 0; i < Math.min(model.count, 3); i++)
            if (list.listView.itemAtIndex(i)?.subject !== model.get(i).subject) return false
        return true
    }
    function use(model) { list.currentIndex = -1; list.plainRows = model === drafts; list.model = model }
    StepDriver {
        id: driver
        steps: [
            { what: "the threads show", until: () => shows(threads), then: () => { list.currentIndex = 0; threads.remove(0) } },
            { what: "the top thread left", until: () => list.listView.count === 29 && shows(threads), then: () => use(drafts) },
            { what: "the drafts show", until: () => list.listView.count === 3 && shows(drafts), then: () => use(threads) },
            { what: "the threads show again", until: () => list.listView.count === 29 && shows(threads) }
        ]
    }
}
