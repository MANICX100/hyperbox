import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"
// The built-in emoji panel under a composer's caret, one state per run: <groups|search|empty>-<dark|light>.png
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property var parts: String(Qt.application.arguments[2]).split("/").pop().match(/^(groups|search|empty)-(dark|light)\.png$/)
    property int ticks: 0
    Component.onCompleted: Theme.current = parts[2]
    Rectangle { anchors.fill: parent; color: Theme.surfaceRaised }
    RichTextArea { id: body; x: 24; y: 24; width: parent.width - 48; height: 200 }
    EmojiPanel { id: panel; anchors.fill: parent }
    StepDriver {
        id: driver
        steps: [
            { what: "ready", until: () => test.Window.active, then: () => { body.forceActiveFocus(); body.insertText("See you on Friday "); panel.target = body; panel.showBuiltIn() } },
            { what: "open", until: () => panel.popover.opened, then: () => panel.search.text = ({ search: "party", empty: "zzzz" })[parts[1]] ?? "" },
            { what: "drawn", until: () => ++ticks > 15 }
        ]
    }
}
