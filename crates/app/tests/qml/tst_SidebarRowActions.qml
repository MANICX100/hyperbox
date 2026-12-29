import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// The actions on the sidebar's rows, with real clicks on the demo engine. Mark all as read is on an
// Inbox and a folder with unread mail, reads only that mailbox, and has an undo. Empty Trash is on
// the Trash only, asks first, and deletes nothing on Cancel.
Item {
    id: test
    readonly property bool busy: driver.busy
    width: 1440
    height: 900
    TestEvent { id: input }

    RailedShell { id: window; anchors.fill: parent; Component.onCompleted: shell.sidebarExpanded = true }
    readonly property var shell: window.shell
    readonly property var threads: shell.threads
    readonly property real gmail: shell.nav.accounts[0]?.id ?? -1
    property real other: -1
    property int before: 0

    function unread(account) { return shell.nav.accounts.find(a => a.id === account).unread }
    function find(item, match) {
        if (!item || !item.visible) return null
        if (match(item)) return item
        const children = item.contentItem ? [...item.children, item.contentItem] : item.children ?? []
        for (const c of children) { const hit = find(c, match); if (hit) return hit }
        return null
    }
    function row(text) { return find(shell.mailSidebar, i => i.actionShown !== undefined && i.text === text) }
    function action(text) { return find(row(text), i => i.text !== undefined && i !== row(text) && ["Mark all as read", "Empty Trash"].includes(i.text) && i.clicked !== undefined) }
    function click(item) { input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    function dialog() { return shell.trashDialog }
    function dialogButton(text) { return find(dialog().contentItem.parent, i => i.text === text && i.clicked !== undefined) }
    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }

    StepDriver {
        id: driver
        steps: [
            { what: "the list is in", until: () => shell.thread !== null && threads.threadCount === 16, then: () => {
                other = shell.nav.accounts[1].id
                MailService.setUnread(threads.threadId(0), true)
                shell.go(gmail, "inbox", "")
            } },
            { what: "the Inbox has unread mail, and its row the action", until: () => shell.scope === gmail && shell.localRead && threads.unreadCount > 0 && action("Inbox") !== null, then: () => {
                before = unread(other)
                check(before > 0, "the other account has unread mail")
                check(action("Inbox").text === "Mark all as read", "the action's words")
                for (const text of ["Starred", "Sent", "Drafts", "Trash"]) check(action(text) === null, "no action on " + text)
                click(action("Inbox"))
            } },
            { what: "the Inbox is read, and the action goes", until: () => threads.unreadCount === 0 && unread(gmail) === 0 && action("Inbox") === null, then: () => {
                check(unread(other) === before, "the other account stays unread")
                check(shell.mailbox === "inbox", "a click on the action opens no mailbox")
                MailService.undoMarkAllRead()
            } },
            { what: "undo makes it unread", until: () => threads.unreadCount > 0, then: () => shell.go(-1, "inbox", "") },
            { what: "the Unified Inbox has the action", until: () => shell.scope === -1 && shell.localRead && action("Unified Inbox") !== null, then: () => click(action("Unified Inbox")) },
            { what: "every Inbox is read", until: () => shell.unreadTotal === 0 && threads.unreadCount === 0, then: () => {
                threads.trash(threads.threadId(0))
                shell.go(gmail, "trash", "")
            } },
            { what: "the Trash has the thread and the action", until: () => shell.mailbox === "trash" && threads.threadCount === 1 && action("Trash") !== null, then: () => {
                check(action("Trash").text === "Empty Trash", "the action's words")
                click(action("Trash"))
            } },
            { what: "it asks first", until: () => dialog().opened, then: () => {
                check(dialog().body.includes("sam@example.com"), "the dialog names the account")
                click(dialogButton("Cancel"))
            } },
            { what: "Cancel deletes nothing", until: () => !dialog().visible, then: () => {
                check(threads.threadCount === 1, "the thread is still there")
                click(action("Trash"))
            } },
            { what: "it asks again", until: () => dialog().opened, then: () => click(dialogButton("Delete forever")) },
            { what: "the Trash is empty", until: () => threads.threadCount === 0 && !dialog().visible }
        ]
    }
}
