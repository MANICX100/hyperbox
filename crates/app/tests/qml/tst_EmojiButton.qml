// env: XDG_CURRENT_DESKTOP=ICEWM
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// The composer's emoji button in the real app (the demo), with real clicks: in the compose sheet,
// for the message and for the subject, in a compose window and in the reply.
Item {
    id: test
    readonly property bool busy: driver.busy
    Main { id: main; width: 1280; height: 800 }
    TestEvent { id: input }
    function key(k, modifiers = Qt.NoModifier) { input.keyClick(k, modifiers, -1) }
    function find(item, match) {
        for (const c of item?.children ?? []) {
            if (match(c)) return c
            const found = find(c, match)
            if (found) return found
        }
        return null
    }
    function click(item) { input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    function clickButton(form) { click(find(form, c => c.objectName === "emojiButton" && c.visible)) }
    function panelOf(window) { return find(window?.contentItem, c => c instanceof EmojiPanel) }
    function pick(panel, index) { click(panel.grid.itemAtIndex(index)) }
    function open(panel) { return panel.popover.opened && panel.search.input.activeFocus && panel.grid.count > 0 }
    function text(editor) { return editor.getText(0, editor.length) }
    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    property var shell: null
    property var panel: null
    readonly property var compose: shell?.compose ?? null
    readonly property var sheet: compose?.sheet ?? null
    readonly property var reply: compose?.replyEditor ?? null
    readonly property var popped: compose?.windows[0] ?? null
    property var popPanel: null
    property var subject: null

    StepDriver {
        id: driver
        windows: test.popped ? [main, test.popped] : [main]
        timeout: 5000
        steps: [
            { what: "the mail screen shows", until: () => (test.shell = find(main.contentItem, c => c instanceof AppShell)) !== null && (test.shell.thread ?? null) !== null && main.active, then: () => {
                test.panel = panelOf(main)
                key(Qt.Key_C)
            } },
            // The focus is in To: the emoji goes to the message.
            { what: "the sheet opens", until: () => sheet.opened, then: () => clickButton(sheet.contentItem) },
            { what: "the button opens the panel", until: () => open(panel), then: () => pick(panel, 2) },
            { what: "the emoji is in the message", until: () => !panel.popover.visible && sheet.bodyEditor.activeFocus, then: () => {
                check(text(sheet.bodyEditor).startsWith("😄"), "the message: " + text(sheet.bodyEditor))
                sheet.subject = "Party"
                test.subject = find(sheet.contentItem, c => c instanceof TextInput && c.text === "Party")
                subject.forceActiveFocus()
                subject.cursorPosition = 5
                clickButton(sheet.contentItem)
            } },
            { what: "it opens for the subject", until: () => open(panel), then: () => pick(panel, 0) },
            { what: "the emoji is in the subject", until: () => !panel.popover.visible && subject.activeFocus, then: () => {
                check(sheet.subject === "Party😄", "the subject: " + sheet.subject)
                key(Qt.Key_Return, Qt.ControlModifier | Qt.ShiftModifier)
            } },
            { what: "the sheet pops out", until: () => (popped?.active ?? false) && (test.popPanel = panelOf(popped)) !== null, then: () => {
                popped.form.bodyEditor.forceActiveFocus()
                popped.form.bodyEditor.cursorPosition = 0
                clickButton(popped.form)
            } },
            { what: "the window's own panel opens", until: () => open(popPanel), then: () => { check(!panel.popover.visible, "the main window's opened too"); pick(popPanel, 0) } },
            { what: "the emoji is in its message", until: () => !popPanel.popover.visible, then: () => {
                check(text(popped.form.bodyEditor).startsWith("😄😄"), "the window: " + text(popped.form.bodyEditor))
                key(Qt.Key_Escape)
            } },
            { what: "the window closes", until: () => compose.windows.length === 0, then: () => main.requestActivate() },
            { what: "the main window is back", until: () => main.active, then: () => key(Qt.Key_R) },
            { what: "the reply opens", until: () => reply?.visible && find(reply, c => c.objectName === "emojiButton" && c.visible) !== null && main.activeFocusItem instanceof RichTextArea, then: () => clickButton(reply) },
            { what: "it opens for the reply", until: () => open(panel), then: () => pick(panel, 0) },
            { what: "the emoji is in the reply", until: () => !panel.popover.visible && main.activeFocusItem instanceof RichTextArea, then: () => check(text(main.activeFocusItem).startsWith("😄"), "the reply: " + text(main.activeFocusItem)) }
        ]
    }
}
