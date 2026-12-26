import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// A book starts local. Connecting verifies the account without sending the book.
ColumnLayout {
    id: root
    property QtObject bridge: Composer
    property var stateData: ({})
    property string provider: "google"
    property string clientFile
    property string pending
    property string feedback
    property string confirm
    property bool browsing
    property bool connecting
    property bool adding
    property var editing: null
    readonly property var book: stateData.book ?? ({})
    readonly property var link: book.connection
    readonly property bool busy: pending !== ""
    readonly property bool oauth: provider === "google" || provider === "microsoft"
    readonly property bool proton: provider === "proton"
    readonly property var providers: [
        {value: "google", label: qsTr("Google Contacts")},
        {value: "microsoft", label: qsTr("Microsoft Outlook")},
        {value: "apple", label: qsTr("Apple iCloud")},
        {value: "yahoo", label: qsTr("Yahoo")},
        {value: "fastmail", label: qsTr("Fastmail")},
        {value: "proton", label: qsTr("Proton Mail · vCard")},
        {value: "carddav", label: qsTr("Other CardDAV")}
    ]
    spacing: Theme.px(16)

    component Field: TextField {
        Layout.preferredWidth: Theme.px(250)
        hideLabel: true
        readOnly: root.busy
    }

    function submit(action, args = {}, password = "") {
        if (busy) return
        pending = action
        feedback = ""
        confirm = ""
        bridge.contactRequest(JSON.stringify(Object.assign({
            action, book: book.id ?? 0, query: search.text, offset: stateData.offset ?? 0
        }, args)), password)
    }
    function edit(person) {
        editing = person
        fullName.text = person.fields?.name ?? ""
        emails.text = (person.fields?.emails ?? []).join(", ")
        phones.text = (person.fields?.phones ?? []).join(", ")
        groups.text = (person.fields?.groups ?? []).join(", ")
        notes.text = person.fields?.note ?? ""
        confirm = ""
    }
    function values(text) { return text.split(/[,;]/).map(s => s.trim()).filter(s => s !== "") }
    function save() {
        submit("edit", {id: editing.id ?? "", fields: {
            name: fullName.text, emails: values(emails.text), phones: values(phones.text),
            groups: values(groups.text), note: notes.text
        }})
    }
    function receive(reply) {
        const result = JSON.parse(reply)
        if (result.browser) {
            feedback = qsTr("Finish signing in in your browser.")
            Qt.openUrlExternally(result.browser)
            return
        }
        if (result.background) {
            if (!busy && book.id === result.background && !editing) {
                if (result.error) feedback = result.error
                else submit("load")
            }
            return
        }
        const action = pending
        pending = ""
        if (result.error) {
            feedback = result.error
            return
        }
        stateData = result
        feedback = result.message ?? ""
        editing = null
        adding = false
        if (book.connection) provider = book.connection.provider
        if (action === "connect" || action === "disconnect" || action === "new") connecting = false
        if (action === "import" || action === "download" || action === "sync") browsing = true
    }
    Component.onCompleted: submit("load")
    Connections {
        target: root.bridge
        function onContactResult(result) { root.receive(result) }
    }
    FileDialog {
        id: importFile
        title: qsTr("Import vCard contacts")
        nameFilters: [qsTr("vCard files (*.vcf *.vcard *.VCF)"), qsTr("All files (*)")]
        onAccepted: {
            search.text = ""
            root.submit("import", {file: String(selectedFile), offset: 0})
        }
    }
    FileDialog {
        id: exportFile
        title: qsTr("Save a new vCard file")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "vcf"
        nameFilters: [qsTr("vCard files (*.vcf)")]
        onAccepted: root.submit("export", {file: String(selectedFile)})
    }
    FileDialog {
        id: client
        title: qsTr("Google desktop OAuth client")
        nameFilters: [qsTr("Client settings (*.json)")]
        onAccepted: root.clientFile = String(selectedFile)
    }
    SettingGroup {
        title: qsTr("Contacts")
        subtitle: qsTr("Import a vCard for offline use and recipient suggestions. Each address book can sync with one account.")
        SettingCard {
            SettingRow {
                title: root.book.label ?? qsTr("Address book")
                description: qsTr("%1 contacts").arg(root.stateData.total ?? 0)
                note: root.feedback || (root.busy ? qsTr("Working…") : "")
                RowLayout {
                    Button {
                        visible: root.busy
                        text: qsTr("Cancel")
                        onClicked: root.bridge.contactRequest("cancel", "")
                    }
                    Button {
                        visible: !root.busy
                        objectName: "contactImport"
                        text: qsTr("Import VCF…")
                        onClicked: importFile.open()
                    }
                    Button {
                        visible: !root.busy
                        text: qsTr("Export VCF…")
                        enabled: root.stateData.total > 0
                        onClicked: exportFile.open()
                    }
                }
            }
            SettingRow {
                visible: (root.stateData.books?.length ?? 0) > 1
                title: qsTr("Active book")
                Select {
                    label: qsTr("Active book")
                    hideLabel: true
                    Layout.preferredWidth: Theme.px(230)
                    enabled: !root.busy
                    options: (root.stateData.books ?? []).map(b => ({value: b.id, label: b.label, detail: b.connection?.username ?? ""}))
                    value: root.book.id
                    onActivated: v => {
                        search.text = ""
                        root.connecting = false
                        root.confirm = ""
                        root.submit("load", {book: v, offset: 0})
                    }
                }
            }
            SettingRow {
                title: qsTr("Manage contacts")
                RowLayout {
                    enabled: !root.busy
                    Button {
                        text: root.browsing ? qsTr("Hide contacts") : qsTr("View contacts")
                        objectName: "contactBrowse"
                        onClicked: root.browsing = !root.browsing
                    }
                    Button {
                        text: qsTr("New book")
                        onClicked: root.adding = !root.adding
                    }
                }
            }
            SettingRow {
                visible: root.adding
                title: qsTr("New address book")
                RowLayout {
                    TextField { id: titleField; label: qsTr("Book name"); hideLabel: true; Layout.preferredWidth: Theme.px(155) }
                    Button {
                        text: qsTr("Create")
                        enabled: !root.busy && titleField.text.trim() !== ""
                        onClicked: {
                            search.text = ""
                            root.submit("new", {label: titleField.text, offset: 0})
                            titleField.text = ""
                        }
                    }
                }
            }
        }
    }
    SettingGroup {
        title: qsTr("Contact sync")
        subtitle: root.link ? root.link.username : qsTr("Local only. Your email sign-in stays separate.")
        SettingCard {
            SettingRow {
                visible: !root.book.linked
                title: root.link ? qsTr("Reconnect this book") : qsTr("Connect an account")
                Button {
                    objectName: "contactConnect"
                    enabled: !root.busy
                    text: root.connecting ? qsTr("Close") : qsTr("Set up…")
                    onClicked: {
                        root.connecting = !root.connecting
                        password.text = ""
                        if (root.link) {
                            username.text = root.link.username
                            server.text = root.link.server
                        }
                    }
                }
            }
            SettingRow {
                visible: root.connecting
                title: qsTr("Service")
                description: root.proton ? qsTr("Export contacts in Proton Mail, then import the VCF above. To copy edits back, export a VCF here and import it in Proton Contacts. Bridge handles mail only.")
                    : root.provider === "yahoo" ? qsTr("Try Yahoo CardDAV with an app password. If your account does not allow access, use a VCF file.")
                    : root.oauth ? qsTr("Use a desktop OAuth client with contacts access. Leave the client blank to use the configured client.")
                    : qsTr("Use a provider app password. CardDAV servers must use HTTPS.")
                Select {
                    objectName: "contactService"
                    Layout.preferredWidth: Theme.px(230)
                    label: qsTr("Service")
                    hideLabel: true
                    enabled: !root.busy && !root.link
                    options: root.providers
                    value: root.provider
                    onActivated: v => {
                        root.provider = v
                        username.text = ""
                        server.text = ""
                        password.text = ""
                        root.clientFile = ""
                        appId.text = ""
                    }
                }
            }
            SettingRow {
                visible: root.connecting && root.proton
                title: qsTr("Proton Contacts")
                description: qsTr("Manual transfer only. Check for duplicates in Proton after importing.")
                RowLayout {
                    Button { objectName: "protonImport"; text: qsTr("Import VCF…"); enabled: !root.busy; onClicked: importFile.open() }
                    Button { text: qsTr("Export VCF…"); enabled: !root.busy && root.stateData.total > 0; onClicked: exportFile.open() }
                }
            }
            SettingRow {
                visible: root.connecting && root.provider === "google"
                title: qsTr("Google People API")
                description: root.clientFile ? root.clientFile.split("/").pop() : qsTr("Desktop client JSON")
                Button {
                    text: root.clientFile ? qsTr("Clear selection") : qsTr("Choose JSON…")
                    onClicked: if (root.clientFile) root.clientFile = ""; else client.open()
                }
            }
            SettingRow {
                visible: root.connecting && root.provider === "microsoft"
                title: qsTr("Microsoft application ID")
                Field { id: appId; label: qsTr("Application ID") }
            }
            SettingRow {
                visible: root.connecting && root.provider === "carddav"
                title: qsTr("Collection URL")
                Field { id: server; label: qsTr("Collection URL"); placeholderText: "https://" }
            }
            SettingRow {
                visible: root.connecting && !root.oauth && !root.proton
                title: qsTr("Username")
                Field { id: username; label: qsTr("Username") }
            }
            SettingRow {
                visible: root.connecting && !root.oauth && !root.proton
                title: qsTr("App password")
                Field { id: password; label: qsTr("App password"); echoMode: TextInput.Password }
            }
            SettingRow {
                visible: root.connecting && !root.proton
                title: qsTr("No contacts will be uploaded at sign-in")
                Button {
                    enabled: !root.busy
                    objectName: "contactLogin"
                    text: root.oauth ? qsTr("Sign in…") : qsTr("Connect")
                    onClicked: {
                        root.submit("connect", {provider: root.provider, username: username.text, server: server.text,
                            client: root.provider === "google" ? root.clientFile : appId.text}, password.text)
                        password.text = ""
                    }
                }
            }
            SettingRow {
                visible: !!root.book.linked
                title: qsTr("Review before sending")
                description: qsTr("Download merges server changes locally. Sync also uploads additions, edits and confirmed deletions from this book.")
                RowLayout {
                    enabled: !root.busy
                    Button { text: qsTr("Download"); onClicked: root.submit("download") }
                    Button {
                        objectName: "contactSync"
                        text: root.confirm === "sync" ? qsTr("Confirm sync") : qsTr("Sync now")
                        onClicked: if (root.confirm === "sync") root.submit("sync"); else root.confirm = "sync"
                    }
                }
            }
            SettingRow {
                visible: !!root.book.linked
                title: qsTr("Two-way sync every 30 minutes")
                description: qsTr("While Hyperbox is open, including any new imports.")
                Switch {
                    enabled: !root.busy
                    text: qsTr("Automatic contact sync")
                    hideLabel: true
                    checked: !!root.book.auto
                    onToggled: root.submit("auto", {enabled: checked})
                }
            }
            SettingRow {
                visible: !!root.book.linked
                title: qsTr("Keep contacts on this device")
                Button { text: qsTr("Disconnect"); enabled: !root.busy; onClicked: root.submit("disconnect") }
            }
        }
    }
    SettingGroup {
        visible: root.browsing
        title: qsTr("Address book")
        SettingCard {
            enabled: !root.busy
            SettingRow {
                title: qsTr("Find a contact")
                RowLayout {
                    TextField {
                        id: search
                        objectName: "contactSearch"
                        Layout.preferredWidth: Theme.px(160)
                        label: qsTr("Search contacts")
                        hideLabel: true
                        Connections {
                            target: search.input
                            function onAccepted() { root.submit("load", {offset: 0}) }
                        }
                    }
                    Button { text: qsTr("Search"); onClicked: root.submit("load", {offset: 0}) }
                }
            }
            SettingRow {
                title: qsTr("%1 matches").arg(root.stateData.matches ?? 0)
                Button { text: qsTr("New contact"); objectName: "contactAdd"; onClicked: root.edit({}) }
            }
            SettingRow {
                visible: !!root.editing
                title: qsTr("Name")
                Field { id: fullName; objectName: "contactName"; label: qsTr("Name") }
            }
            SettingRow {
                visible: !!root.editing
                title: qsTr("Email addresses")
                description: qsTr("Separate multiple values with commas.")
                Field { id: emails; objectName: "contactEmails"; label: qsTr("Email addresses") }
            }
            SettingRow {
                visible: !!root.editing
                title: qsTr("Phone numbers")
                Field { id: phones; label: qsTr("Phone numbers") }
            }
            SettingRow {
                visible: !!root.editing
                title: qsTr("Groups")
                description: qsTr("Local labels for Google. Categories on Outlook and CardDAV.")
                Field { id: groups; label: qsTr("Groups") }
            }
            SettingRow {
                visible: !!root.editing
                title: qsTr("Notes")
                Field { id: notes; label: qsTr("Notes") }
            }
            SettingRow {
                visible: !!root.editing
                title: root.editing?.deleted ? qsTr("Restore contact") : qsTr("Contact details")
                RowLayout {
                    Button { text: qsTr("Cancel"); onClicked: root.editing = null }
                    Button { text: qsTr("Save"); objectName: "contactSave"; onClicked: root.save() }
                }
            }
            SettingRow {
                visible: !!root.editing?.id && !root.editing?.deleted
                title: root.editing?.remote ? qsTr("Delete on the next sync") : qsTr("Remove from this book")
                Button {
                    text: root.confirm === "delete" ? qsTr("Confirm deletion") : qsTr("Delete")
                    onClicked: if (root.confirm === "delete") root.submit("remove", {id: root.editing.id}); else root.confirm = "delete"
                }
            }
            Repeater {
                model: root.editing ? [] : root.stateData.rows ?? []
                delegate: SettingRow {
                    required property var modelData
                    title: modelData.label
                    description: modelData.fields.emails.join(", ") || modelData.fields.phones.join(", ")
                    note: modelData.issue || (modelData.deleted ? qsTr("Waiting for deletion") : "")
                    leading: Image {
                        visible: !!modelData.photo
                        source: modelData.photo ? "data:image/png;base64," + modelData.photo : ""
                        sourceSize: Qt.size(32,32)
                    }
                    RowLayout {
                        Button {
                            visible: !!modelData.conflict
                            text: qsTr("Keep server")
                            onClicked: root.submit("resolve", {id: modelData.id, enabled: true})
                        }
                        Button {
                            visible: !!modelData.conflict || modelData.pending
                            text: modelData.pending ? qsTr("Allow retry") : qsTr("Keep local")
                            onClicked: root.submit("resolve", {id: modelData.id})
                        }
                        Button { text: modelData.deleted ? qsTr("Restore") : qsTr("Edit"); onClicked: root.edit(modelData) }
                    }
                }
            }
            SettingRow {
                visible: root.stateData.matches > 20 && !root.editing
                title: qsTr("Page %1").arg(1 + (root.stateData.offset ?? 0) / 20)
                RowLayout {
                    Button { text: qsTr("Previous"); enabled: root.stateData.offset > 0; onClicked: root.submit("load", {offset: root.stateData.offset - 20}) }
                    Button { text: qsTr("Next"); enabled: root.stateData.offset + 20 < root.stateData.matches; onClicked: root.submit("load", {offset: root.stateData.offset + 20}) }
                }
            }
        }
    }
}
