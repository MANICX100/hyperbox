// env: XDG_CURRENT_DESKTOP=ICEWM
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// The emoji panel in the real app (the demo), over the compose sheet, which is a modal popup:
// Super . opens it there, a click puts the emoji in the message, and Esc closes the panel only.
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
    property var shell: null
    readonly property var sheet: shell?.compose.sheet ?? null
    property var panel: null
    property var body: null
    function text() { return body.getText(0, body.length) }
    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }

    StepDriver {
        id: driver
        windows: [main]
        timeout: 5000
        steps: [
            { what: "the mail screen shows", until: () => (test.shell = find(main.contentItem, c => c instanceof AppShell)) !== null && (test.shell.thread ?? null) !== null && main.active, then: () => {
                test.panel = find(main.contentItem, c => c instanceof EmojiPanel)
                key(Qt.Key_C)
            } },
            { what: "the sheet opens", until: () => sheet.opened, then: () => {
                test.body = find(sheet.contentItem, c => c instanceof RichTextArea)
                body.forceActiveFocus()
                body.insertText("Hello ")
                key(Qt.Key_Period, Qt.MetaModifier)
            } },
            { what: "Super . opens the panel over it", until: () => panel.popover.opened && panel.search.input.activeFocus, then: () => {
                const cell = panel.grid.itemAtIndex(2)
                input.mouseClick(cell, cell.width / 2, cell.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
            } },
            { what: "the emoji is in the message", until: () => !panel.popover.visible && body.activeFocus, then: () => {
                check(text().startsWith("Hello 😄"), "the message: " + text())
                key(Qt.Key_Period, Qt.MetaModifier)
            } },
            { what: "it opens again", until: () => panel.popover.opened, then: () => key(Qt.Key_Escape) },
            { what: "Esc closes the panel, not the sheet", until: () => !panel.popover.visible && body.activeFocus, then: () => check(sheet.opened, "the sheet closed") }
        ]
    }
}
