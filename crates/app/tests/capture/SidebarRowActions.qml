import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../qml"
import "../../../ui/tests/support"
// The sidebar's row actions in the demo, one state per run: <inbox|hover|trash|dialog>-<dark|light>.png
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property var parts: String(Qt.application.arguments[2]).split("/").pop().match(/^(inbox|hover|trash|dialog)-(dark|light)\.png$/)
    readonly property string shot: parts[1]
    TestEvent { id: input }
    Rectangle { anchors.fill: parent; color: Theme.canvas }
    RailedShell { id: window; anchors.fill: parent; Component.onCompleted: { Theme.current = test.parts[2]; shell.sidebarExpanded = true } }
    function find(item, match) {
        if (!item || !item.visible) return null
        if (match(item)) return item
        for (const c of item.children ?? []) { const hit = find(c, match); if (hit) return hit }
        return null
    }
    function shell() { return window.shell }
    function row(text) { return find(shell().mailSidebar, i => i.actionShown !== undefined && i.text === text) }
    property int ticks: 0
    StepDriver {
        id: driver
        timeout: 15000
        steps: [
            { what: "in", until: () => shell()?.thread && shell().threads.threadCount === 16, then: () => {
                MailService.setUnread(shell().threads.threadId(0), true)
                if (shot === "trash" || shot === "dialog") shell().threads.trash(shell().threads.threadId(0))
                shell().go(shell().nav.accounts[0].id, shot === "trash" || shot === "dialog" ? "trash" : "inbox", "")
            } },
            { what: "there", until: () => shell().localRead && shell().threads.threadCount > 0 && ++ticks > 15, then: () => {
                ticks = 0
                if (shot === "hover") { const a = find(row("Inbox"), i => i.text === "Mark all as read"); input.mouseMove(a, a.width / 2, a.height / 2, -1, Qt.NoButton, Qt.NoModifier) }
                if (shot === "dialog") shell().askEmptyTrash(shell().scope)
            } },
            { what: "drawn", until: () => ++ticks > 25 }
        ]
    }
}
