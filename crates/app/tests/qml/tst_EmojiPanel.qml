// env: XDG_CURRENT_DESKTOP=ICEWM
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// The built-in emoji panel, on a desktop with no emoji window of its own, with real keys and
// clicks: Super . opens it at the text with the focus, an emoji takes the selection's place, and
// the focus goes back. Text that cannot be typed in does not open it.
Item {
    id: test
    readonly property bool busy: driver.busy
    width: 800
    height: 700
    TestEvent { id: input }
    Column {
        width: 400
        TextField { id: line; width: parent.width; text: "good work" }
        RichTextArea { id: rich; width: parent.width; height: 200 }
        TextField { id: secret; width: parent.width; echoMode: TextInput.Password }
        TextInput { id: fixed; width: parent.width; readOnly: true; text: "fixed" }
    }
    EmojiPanel { id: panel; anchors.fill: parent }
    readonly property var popover: panel.popover
    function key(value, modifiers = Qt.NoModifier) { input.keyClick(value, modifiers, -1) }
    function type(text) { for (const c of text) input.keyClickChar(c, Qt.NoModifier, -1) }
    function ask() { key(Qt.Key_Period, Qt.MetaModifier) }
    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    readonly property Item field: line.input ?? line
    property int ticks: 0

    StepDriver {
        id: driver
        steps: [
            { what: "ready", until: () => test.Window.active, then: () => {
                field.forceActiveFocus()
                field.select(5, 9)
                ask()
            } },
            { what: "the panel opens with the groups", until: () => popover.opened && panel.search.input.activeFocus && panel.grid.count > 100, then: () => type("thumbs up") },
            { what: "the search finds it", until: () => panel.grid.count === 1, then: () => key(Qt.Key_Return) },
            { what: "it replaces the selection", until: () => !popover.visible && field.activeFocus, then: () => {
                check(field.text === "good 👍", "the text: " + field.text)
                check(field.cursorPosition === field.text.length, "the caret is after it")
                rich.loadText?.("")
                rich.forceActiveFocus()
                type("a<b")
                ask()
            } },
            { what: "it opens with the one used last", until: () => popover.opened && panel.group === "recent" && panel.grid.count === 1, then: () => {
                const cell = panel.grid.itemAtIndex(0)
                input.mouseClick(cell, cell.width / 2, cell.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
            } },
            { what: "a click puts it in rich text", until: () => !popover.visible && rich.activeFocus, then: () => {
                check(rich.getText(0, rich.length) === "a<b👍", "the rich text: " + rich.getText(0, rich.length))
                ask()
            } },
            { what: "it opens again", until: () => popover.opened, then: () => { panel.group = "Smileys"; key(Qt.Key_Down); key(Qt.Key_Right) } },
            { what: "the arrows move", until: () => panel.grid.currentIndex === 9, then: () => key(Qt.Key_Escape) },
            { what: "Esc changes nothing", until: () => !popover.visible && rich.activeFocus, then: () => {
                check(rich.length === 5, "the length " + rich.length)
                ask()
            } },
            { what: "it opens once more", until: () => popover.opened, then: () => ask() },
            { what: "the same key closes it", until: () => !popover.visible, then: () => { fixed.forceActiveFocus(); ask(); (secret.input ?? secret).forceActiveFocus(); ask() } },
            { what: "no panel for a password or fixed text", until: () => { check(!popover.visible, "it opened"); return ++ticks > 8 } }
        ]
    }
}
