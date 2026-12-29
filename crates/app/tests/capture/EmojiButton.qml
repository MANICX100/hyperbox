import QtQuick
import Hyperbox.Ui
import "../../../ui/tests/support"
// The composer with the emoji button in its footer: <dark|light>.png
Item {
    id: test
    readonly property bool busy: driver.busy
    property int ticks: 0
    Component.onCompleted: Theme.current = String(Qt.application.arguments[2]).split("/").pop().replace(".png", "")
    Rectangle { anchors.fill: parent; color: Theme.canvas }
    ComposeForm { anchors.fill: parent; anchors.margins: 16; formatBarShown: true; canAttach: true; canMore: true }
    StepDriver {
        id: driver
        steps: [
            { what: "ready", until: () => test.Window.active },
            { what: "drawn", until: () => ++ticks > 15 }
        ]
    }
}
