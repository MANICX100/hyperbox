import QtCore
import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox
import Hyperbox.Ui

// The emoji panel of a window (Super .), for the text field with the focus. The system's own panel
// opens where there is one; else this one, at the caret: search by name, or a group. The focus stays
// in the search field: the arrows move over the emoji, Enter or a click puts one in the text in
// place of the selection, Esc closes. Each window that has text fields holds one.
//     EmojiPanel { anchors.fill: parent }
Item {
    id: root

    readonly property alias popover: popover
    readonly property alias grid: grid
    readonly property alias search: search
    readonly property Item focused: Window.activeFocusItem
    // The text that takes the emoji, and its selection when the panel opened.
    property Item target: null
    property int from: 0
    property int to: 0

    function takesText(item) {
        return item?.cursorRectangle !== undefined && item.insert !== undefined && item.readOnly === false && item.enabled
            && (item.echoMode === undefined || item.echoMode === TextInput.Normal)
    }
    function ask() {
        target = focused
        Emoji.openPanel()
        waiting = true
    }
    // This window asked: the answer reaches every window's panel.
    property bool waiting: false
    Connections {
        target: Emoji
        function onPanelAsked() {
            if (root.Window.active && !popover.visible && root.takesText(root.focused)) root.ask()
        }
        function onBuiltInWanted() {
            if (!root.waiting) return
            root.waiting = false
            if (root.Window.active && root.target?.activeFocus) root.showBuiltIn()
        }
    }
    function showBuiltIn() {
        from = target.selectionStart
        to = target.selectionEnd
        const caret = target.mapToItem(root, target.cursorRectangle)
        place.x = caret.x
        place.y = Math.max(0, Math.min(caret.y, height))
        place.height = Math.min(caret.height, height - place.y)
        if (groups.length === 0) groups = JSON.parse(Emoji.groups())
        readRecent()
        search.text = ""
        group = recent.length ? "recent" : groups[0].name
        popover.open()
    }
    function put(emoji) {
        const text = target
        remember(emoji)
        popover.close()
        if (!text) return
        text.forceActiveFocus(Qt.PopupFocusReason)
        text.select(from, to)
        // RichTextArea: `insert` would read the text as HTML.
        if (text.insertText !== undefined) return text.insertText(emoji)
        text.remove(from, to)
        text.insert(from, emoji)
        text.cursorPosition = from + emoji.length
    }

    // [[emoji, name], …], the last used first; read at each opening, as other windows add to it.
    property var recent: []
    function readRecent() {
        try { recent = JSON.parse(saved.value("recent", "[]")) } catch (e) { recent = [] }
    }
    function remember(emoji) {
        const entry = grid.model.find(e => e[0] === emoji) ?? [emoji, ""]
        recent = [entry].concat(recent.filter(e => e[0] !== emoji)).slice(0, 32)
        saved.setValue("recent", JSON.stringify(recent))
    }
    Settings { id: saved; location: AppInfo.settingsFile; category: "emoji" }

    property var groups: []
    property string group
    readonly property var labels: ({
        Smileys: qsTr("Smileys"), People: qsTr("People"), Nature: qsTr("Nature"), Food: qsTr("Food"), Travel: qsTr("Travel"),
        Activities: qsTr("Activities"), Objects: qsTr("Objects"), Symbols: qsTr("Symbols"), Flags: qsTr("Flags")
    })
    readonly property var shown: search.text.trim() !== "" ? JSON.parse(Emoji.find(search.text))
        : group === "recent" ? recent : groups.find(g => g.name === group)?.emoji ?? []

    // A window's shortcut rests while a modal popup is open (the compose sheet), so this is the app's;
    // only the active window's panel takes it.
    KeyAction {
        action: "app.emoji"
        context: Qt.ApplicationShortcut
        enabled: root.Window.active && !popover.visible && root.takesText(root.focused)
        onActivated: root.ask()
    }

    // The caret. The popover gives the focus back to its anchor: that is the text.
    Item {
        id: place
        width: 1
        onActiveFocusChanged: if (activeFocus && root.target) root.target.forceActiveFocus(Qt.PopupFocusReason)
    }
    Popover {
        id: popover
        anchor: place
        label: qsTr("Emoji")
        cardWidth: 352
        bodySpacing: 8
        bodyPadding: [12, 12, 12, 12]
        initialFocus: search.input
        submit: () => { if (grid.currentItem) root.put(grid.currentItem.modelData[0]) }
        onClosed: search.text = ""
        // The same key closes it. The window's own shortcuts rest while a popup has the focus.
        KeyAction { action: "app.emoji"; enabled: popover.opened; onActivated: popover.close() }

        SearchField {
            id: search
            Layout.fillWidth: true
            placeholderText: qsTr("Search emoji")
            keyFilter: event => {
                if (event.modifiers !== Qt.NoModifier && event.modifiers !== Qt.KeypadModifier) return false
                const step = { [Qt.Key_Down]: grid.columns, [Qt.Key_Up]: -grid.columns }[event.key]
                    // Left and Right move the caret while there is text to move in.
                    ?? (search.text === "" ? { [Qt.Key_Right]: 1, [Qt.Key_Left]: -1 }[event.key] : undefined)
                if (step === undefined) return false
                grid.move(step)
                return true
            }
        }
        // The groups, each by its first emoji.
        RowLayout {
            Layout.fillWidth: true
            spacing: 0
            Repeater {
                model: (root.recent.length ? [{ value: "recent", label: qsTr("Recent") }] : [])
                    .concat(root.groups.map(g => ({ value: g.name, label: root.labels[g.name], emoji: g.emoji[0][0] })))
                delegate: Cell {
                    required property var modelData
                    Layout.fillWidth: true
                    objectName: "group:" + modelData.value
                    emoji: modelData.emoji ?? ""
                    icon.name: modelData.emoji ? "" : "clock"
                    text: modelData.label
                    current: search.text.trim() === "" && root.group === modelData.value
                    onClicked: { search.text = ""; root.group = modelData.value }
                }
            }
        }
        GridView {
            id: grid
            readonly property int columns: 8
            function move(step) {
                const next = currentIndex + step
                if (next >= 0 && next < count) currentIndex = next
            }
            Layout.fillWidth: true
            implicitHeight: cellHeight * 6
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            acceptedButtons: Qt.NoButton
            cellWidth: Math.floor(width / columns)
            cellHeight: Theme.px(40)
            highlightMoveDuration: 0
            reuseItems: true
            model: root.shown
            onModelChanged: { currentIndex = count ? 0 : -1; positionViewAtBeginning() }
            Accessible.role: Accessible.List
            Accessible.name: popover.label
            delegate: Cell {
                required property var modelData
                required property int index
                width: grid.cellWidth
                height: grid.cellHeight
                emoji: modelData[0]
                text: modelData[1]
                current: GridView.isCurrentItem
                onClicked: root.put(modelData[0])
            }
            WheelScroller { flickable: grid }
            T.ScrollBar.vertical: ScrollBar {}
            Label {
                anchors.centerIn: parent
                visible: grid.count === 0
                style: Theme.text.body
                color: Theme.fgMuted
                text: qsTr("No emoji found")
            }
        }
        // The name of the current one, which a screen reader hears too.
        Label {
            Layout.fillWidth: true
            style: Theme.text.caption
            color: Theme.fgSubtle
            elide: Text.ElideRight
            text: grid.currentItem?.modelData[1] || " "
            Accessible.role: Accessible.StaticText
        }
    }

    component Cell: T.AbstractButton {
        id: cell
        property string emoji
        property bool current: false
        implicitHeight: Theme.px(32)
        focusPolicy: Qt.NoFocus
        hoverEnabled: true
        Accessible.name: text
        Accessible.selected: current
        background: Rectangle {
            radius: Theme.radiusSm
            color: cell.down ? Theme.surfaceCardPressed : cell.current || cell.hovered ? Theme.surfaceCardHover : "transparent"
        }
        contentItem: Item {
            Text {
                anchors.centerIn: parent
                visible: cell.emoji !== ""
                text: cell.emoji
                textFormat: Text.PlainText
                font.pixelSize: Theme.px(20)
                color: Theme.fg
            }
            Icon {
                anchors.centerIn: parent
                visible: cell.emoji === ""
                name: cell.icon.name
                color: Theme.fgMuted
            }
        }
        Tooltip { visible: cell.hovered; text: cell.text }
    }
}
