import QtQuick

// Refect's Omarchy bar panel, drawn with the app's design language:
// Doto headings, dotted icons, quiet accent-tinted hovers, colour-coded preset
// groups and flat theme surfaces. Colours follow the running app's palette.
FocusScope {
  id: body
  focus: true

  property QtObject strings: null
  property var status: null
  property var appearance: null
  property string errorText: ""
  property bool busy: false
  property real u: 1.1
  property string fallbackFont: "sans-serif"
  property bool reduceMotion: false
  property real reveal: 0
  Behavior on reveal {
    NumberAnimation { duration: body.reduceMotion ? 0 : 160; easing.type: Easing.OutCubic }
  }

  readonly property real pad: 16 * u
  readonly property real hair: Math.max(1, Math.round(u))
  readonly property real presetRowH: 44 * u
  readonly property real groupRowH: 34 * u
  readonly property real outputRowH: 40 * u
  readonly property real listMaxH: 252 * u
  readonly property real outputListMaxH: 124 * u

  readonly property var fallbackColors: ({
    bg: "#000000", page: "#000000", panel: "#0e0e0e", panel_hi: "#191919",
    text: "#ededed", muted: "#878787", faint: "#5f5f5f",
    accent: "#63acf9", ink: "#000000", accent_text: "#000000",
    switch_on: "#63acf9", on_knob: "#000000",
    border: "#252525", border_soft: "#181818",
    hover: "#161616", press: "#202020",
    track: "#2a2a2a", knob: "#d4d4d4",
    fill_neutral: "#333333", ok: "#4aad5c", warn: "#c68700", err: "#f75559",
    tint1: "#3d9be0", tint2: "#b03de0"
  })
  readonly property var look: appearance && appearance.colors
    ? appearance
    : (status && status.appearance && status.appearance.colors ? status.appearance : null)

  function hasCol(key) {
    var c = body.look && body.look.colors ? body.look.colors : null
    return !!(c && c[key] !== undefined && c[key] !== null && String(c[key]) !== "")
  }
  function col(key) {
    if (hasCol(key)) return body.look.colors[key]
    var c = body.fallbackColors[key]
    return c !== undefined ? c : body.fallbackColors.text
  }
  function rr(v) {
    if (!body.look) return v * body.u
    if (body.look.app_style === "pixel" || body.look.corner === "sharp") return 0
    var factor = body.look.corner === "round" ? 1.45 : 1
    return v * factor * body.u
  }
  function dbText(v) {
    var n = Number(v)
    if (!isFinite(n) || Math.abs(n) < 0.05) return "0.0"
    return (n > 0 ? "+" : "−") + Math.abs(n).toFixed(1)
  }
  function groupColor(key) {
    if (key === "saved") return body.cTint2
    if (key === "autoeq") return body.cAccent
    if (key === "listening") return body.cOk
    if (key === "community") return body.cWarn
    return body.cMuted
  }

  readonly property color cBg: col("page")
  readonly property color cSurface: col("panel")
  readonly property color cSurfaceHi: col("panel_hi")
  readonly property color cCard: col("panel")
  readonly property color cText: col("text")
  readonly property color cAccent: col("accent")
  readonly property color cAccentText: col("accent_text")
  readonly property color cAccentSoft: hasCol("accent_soft")
    ? col("accent_soft") : Qt.rgba(cAccent.r, cAccent.g, cAccent.b, 0.15)
  readonly property color cAccentLine: hasCol("accent_line")
    ? col("accent_line") : Qt.rgba(cAccent.r, cAccent.g, cAccent.b, 0.42)
  readonly property color cInk: col("ink")
  readonly property color cRed: col("err")
  readonly property color cOk: col("ok")
  readonly property color cWarn: col("warn")
  readonly property color cTint1: col("tint1")
  readonly property color cTint2: col("tint2")
  readonly property color cMuted: col("muted")
  readonly property color cFaint: col("faint")
  readonly property color cLine: col("border")
  readonly property color cLineSoft: col("border_soft")
  readonly property color cHover: col("hover")
  readonly property color cPress: col("press")
  readonly property color cTrack: col("track")
  readonly property color cKnob: col("knob")
  readonly property color cSwitchOn: col("switch_on")
  readonly property color cOnKnob: col("on_knob")
  readonly property color hoverFill: Qt.rgba(cAccent.r, cAccent.g, cAccent.b, 0.14)
  readonly property color hoverLine: Qt.rgba(cAccent.r, cAccent.g, cAccent.b, 0.48)
  readonly property real textScale: look ? Math.max(0.8, Math.min(1.3, Number(look.text_scale) || 1)) : 1
  readonly property string appFont: look ? String(look.font || "") : ""
  readonly property string appStyle: look ? String(look.app_style || "") : ""

  readonly property var preset: status && status.preset ? status.preset : null
  property var presetRows: []
  property var foldedGroups: ({})
  property string librarySignature: ""
  property real presetRowsHeight: 0
  property int libraryTotal: 0
  readonly property var outputs: status && Array.isArray(status.outputs) ? status.outputs : []
  readonly property bool bypassed: status ? status.bypass === true : false
  readonly property bool autoOutput: status ? status.auto_output !== false : true
  readonly property var autoload: status && status.autoload ? status.autoload : ({})
  readonly property string selectedOutput: status && status.output ? String(status.output) : ""
  readonly property string linkedPreset: selectedOutput && autoload[selectedOutput] ? String(autoload[selectedOutput]) : ""
  readonly property bool online: !!status
  readonly property bool interactive: online && !busy
  readonly property bool canLink: interactive && !!preset
  readonly property bool autoloadOn: !!preset && linkedPreset !== "" && linkedPreset === String(preset.name)
  readonly property bool autoloadShown: outputs.length > 1 || autoloadOn || linkedPreset !== ""

  function toggleGroup(key) {
    var next = {}
    for (var k in body.foldedGroups) next[k] = body.foldedGroups[k]
    next[key] = !next[key]
    body.foldedGroups = next
    body.syncLibrary()
  }
  function syncLibrary() {
    var all = body.status && Array.isArray(body.status.library) ? body.status.library : []
    var sig = JSON.stringify([
      body.foldedGroups,
      all.map(function(e) {
        return [String(e.name || ""), String(e.group || ""), String(e.group_key || ""), e.modified === true, String(e.revision || "")]
      })
    ])
    if (sig === body.librarySignature) return
    body.librarySignature = sig
    var groups = ({})
    groups.saved = []
    groups.autoeq = []
    groups.listening = []
    groups.community = []
    for (var i = 0; i < all.length; i++) {
      var e = all[i]
      if (!e || !e.name) continue
      var k = String(e.group_key || "")
      if (!groups[k]) {
        var g = String(e.group || "")
        k = g === "AutoEQ" ? "autoeq" : g === "Listening" ? "listening" : g === "Community" ? "community" : "saved"
      }
      groups[k].push(e)
    }
    var defs = [
      { key: "saved", label: body.t("group.saved", "My presets") },
      { key: "autoeq", label: body.t("group.autoeq", "AutoEQ") },
      { key: "listening", label: body.t("group.listening", "Listening") },
      { key: "community", label: body.t("group.community", "Community") }
    ]
    var rows = []
    var height = 0
    for (var d = 0; d < defs.length; d++) {
      var def = defs[d]
      var list = groups[def.key]
      if (!list || list.length === 0) continue
      var isFolded = body.foldedGroups[def.key] === true
      rows.push({ kind: "header", key: def.key, label: def.label, count: list.length, folded: isFolded })
      height += body.groupRowH
      if (isFolded) continue
      for (var j = 0; j < list.length; j++) {
        rows.push({ kind: "preset", entry: list[j], group: def.key })
        height += body.presetRowH
      }
    }
    body.presetRows = rows
    body.presetRowsHeight = height
    body.libraryTotal = all.filter(function(e) { return !!(e && e.name) }).length
  }
  onStatusChanged: syncLibrary()
  Component.onCompleted: {
    syncLibrary()
    reveal = 1
  }

  readonly property int activeRowIndex: {
    if (!preset) return -1
    for (var i = 0; i < body.presetRows.length; i++) {
      var r = body.presetRows[i]
      if (r.kind === "preset" && r.entry && String(r.entry.name || "") === String(preset.name || "")
          && String(r.entry.group || "") === String(preset.group || "")) return i
    }
    return -1
  }
  readonly property string activeGroup: {
    if (!preset) return ""
    var k = String(preset.group_key || "")
    if (k) return k
    var g = String(preset.group || "")
    return g === "AutoEQ" ? "autoeq" : g === "Listening" ? "listening"
      : g === "Community" ? "community" : "saved"
  }
  readonly property color activeTint: body.groupColor(activeGroup)
  readonly property string activeTitle: {
    if (!preset) return errorText ? errorText : body.t("loading", "Reading audio state…")
    return String(preset.name || "")
  }

  signal act(string action, string value)
  signal dismissed()

  function t(key, fallback) {
    if (body.strings && typeof body.strings.t === "function") {
      var v = body.strings.t(key)
      if (v !== key && v !== undefined && v !== null) return String(v)
    }
    return fallback !== undefined ? fallback : key
  }

  implicitWidth: Math.round(384 * u)
  implicitHeight: Math.round(Math.max(480 * u, column.height + 134 * u))

  FontLoader { id: doto; source: Qt.resolvedUrl("fonts/Doto.ttf") }
  FontLoader { id: inter; source: Qt.resolvedUrl("fonts/InterVariable.ttf") }
  readonly property string dotFamily: doto.name.length > 0 ? doto.name : "Doto"
  readonly property string fontFamily: {
    if (body.appStyle === "pixel") return body.dotFamily
    if (body.appFont === "poppins") return "Poppins"
    if (body.appFont === "noto") return "Noto Sans"
    if (body.appFont === "mono") return "monospace"
    return inter.name.length > 0 ? inter.name : fallbackFont
  }
  readonly property string monoFamily: body.appFont === "mono" ? body.fontFamily : "monospace"

  Keys.onPressed: function(e) {
    if (e.key === Qt.Key_Escape) {
      body.dismissed()
      e.accepted = true
    }
  }

  // ---------------------------------------------------------------- dotted icons

  readonly property var dotPatterns: ({
    more: [".......", ".......", ".......", ".#.#.#.", ".......", ".......", "......."],
    refresh: ["..####.", ".#...##", "#...###", "#......", "#......", ".#...#.", "..###.."],
    edit: [".....##", "....##.", "...##..", "..##...", ".##....", "##.....", "#......"],
    check: [".......", "......#", ".....#.", "#...#..", ".#.#...", "..#....", "......."],
    undo: ["...#...", "..#....", ".#.....", "#######", ".#.....", "..#....", "...#..."],
    chevronDown: [".......", "#.....#", ".#...#.", "..#.#..", "...#...", ".......", "......."],
    chevronRight: [".......", "..#....", "...#...", "....#..", "...#...", "..#....", "......."],
    arrowRight: ["...#...", "....#..", ".....#.", "#######", ".....#.", "....#..", "...#..."]
  })

  component DotIcon: Item {
    id: icon
    property string glyph: ""
    property real size: 14
    property color color: body.cMuted
    width: size * body.u
    height: width
    readonly property real pitch: width / 7
    readonly property real dotSize: Math.max(1.2, pitch * 0.78)
    readonly property var cells: {
      var p = body.dotPatterns[glyph] || []
      var out = []
      for (var y = 0; y < p.length; y++) {
        var row = String(p[y])
        for (var x = 0; x < row.length; x++) {
          if (row.charAt(x) === "#") out.push({ x: x, y: y })
        }
      }
      return out
    }
    Repeater {
      model: icon.cells
      Rectangle {
        required property var modelData
        x: modelData.x * icon.pitch + (icon.pitch - icon.dotSize) / 2
        y: modelData.y * icon.pitch + (icon.pitch - icon.dotSize) / 2
        width: icon.dotSize
        height: width
        radius: width / 2
        color: icon.color
        antialiasing: true
      }
    }
  }

  // ---------------------------------------------------------------- primitives

  component T: Text {
    property real px: 13
    property int w: 400
    property bool num: false
    property real lh: 0
    property string family: ""
    color: body.cText
    textFormat: Text.PlainText
    font.family: family !== "" ? family : body.fontFamily
    font.pixelSize: px * body.u * body.textScale
    font.variableAxes: ({ wght: w })
    font.features: num ? ({ tnum: 1 }) : ({})
    lineHeight: lh > 0 ? lh / 1.303 : 1
    elide: Text.ElideRight
    Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 150 } }
  }

  component Tap: MouseArea {
    id: tap
    property string action: ""
    property string value: ""
    hoverEnabled: true
    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    onClicked: if (action) body.act(action, value)
  }

  component Dots: Row {
    id: dots
    property bool running: true
    spacing: 3 * body.u
    Repeater {
      model: 4
      Rectangle {
        required property int index
        width: 3 * body.u
        height: width
        radius: width * 0.22
        color: body.cAccent
        opacity: 0.2
        SequentialAnimation on opacity {
          running: dots.running && !body.reduceMotion
          loops: Animation.Infinite
          PauseAnimation { duration: index * 110 }
          NumberAnimation { to: 1; duration: 180; easing.type: Easing.OutCubic }
          NumberAnimation { to: 0.2; duration: 240; easing.type: Easing.InCubic }
          PauseAnimation { duration: (3 - index) * 110 }
        }
      }
    }
  }

  component BypassRocker: Rectangle {
    id: rocker
    property bool on: true
    property bool interactive: true
    width: 70 * body.u
    height: 26 * body.u
    radius: body.rr(3)
    color: "transparent"
    border.width: Math.max(1, Math.round(1.5 * body.u))
    border.color: rockerTap.containsMouse && rocker.interactive ? body.cAccent
      : !rocker.on ? body.cText : body.cLine
    opacity: rocker.interactive ? 1 : 0.45
    antialiasing: true
    Behavior on border.color { ColorAnimation { duration: body.reduceMotion ? 0 : 110 } }

    Rectangle {
      visible: !rocker.on
      x: 1.5 * body.u; y: 1.5 * body.u
      width: rocker.width / 2 - 2.2 * body.u
      height: rocker.height - 3 * body.u
      radius: body.rr(2)
      color: body.cText
    }
    Rectangle {
      visible: rocker.on
      x: rocker.width / 2 + 0.6 * body.u; y: 1.5 * body.u
      width: rocker.width / 2 - 2.2 * body.u
      height: rocker.height - 3 * body.u
      radius: body.rr(2)
      color: body.cAccent
    }
    T {
      anchors.left: parent.left
      anchors.verticalCenter: parent.verticalCenter
      width: rocker.width / 2
      horizontalAlignment: Text.AlignHCenter
      text: "BYP"
      px: 10
      w: 650
      family: body.monoFamily
      color: !rocker.on ? body.cBg : body.cMuted
    }
    T {
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      width: rocker.width / 2
      horizontalAlignment: Text.AlignHCenter
      text: "IN"
      px: 10
      w: 650
      family: body.monoFamily
      color: rocker.on ? body.cInk : body.cMuted
    }
    MouseArea {
      id: rockerTap
      anchors.fill: parent
      hoverEnabled: true
      enabled: rocker.interactive
      cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
      onClicked: body.act("bypass", "")
    }
  }

  component IconBtn: Item {
    id: ib
    property string glyph: ""
    property string action: ""
    property bool interactive: true
    property color tint: body.cMuted
    property bool active: false
    width: 28 * body.u
    height: width
    Rectangle {
      anchors.fill: parent
      radius: body.rr(5)
      color: (ibTap.containsMouse || ib.active) && ib.interactive ? body.hoverFill : "transparent"
      border.width: (ibTap.containsMouse || ib.active) && ib.interactive ? body.hair : 0
      border.color: body.hoverLine
      Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 100 } }
    }
    DotIcon {
      anchors.centerIn: parent
      glyph: ib.glyph
      size: 15
      color: ib.active ? body.cAccent
        : (ibTap.containsMouse && ib.interactive ? body.cText : ib.tint)
      opacity: ib.interactive ? 1 : 0.4
    }
    MouseArea {
      id: ibTap
      anchors.fill: parent
      hoverEnabled: true
      enabled: ib.interactive
      cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
      onClicked: if (ib.action) body.act(ib.action, "")
    }
  }

  component Switch: Rectangle {
    id: sw
    property bool on: false
    width: 32 * body.u
    height: 18 * body.u
    radius: height / 2
    color: on ? body.cSwitchOn : body.cTrack
    Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 150 } }
    Rectangle {
      width: 12 * body.u
      height: width
      radius: width / 2
      y: 3 * body.u
      x: (sw.on ? 17 : 3) * body.u
      color: sw.on ? body.cOnKnob : body.cKnob
      Behavior on x {
        NumberAnimation { duration: body.reduceMotion ? 0 : 160; easing.type: Easing.OutCubic }
      }
    }
  }

  component InlineToggle: Item {
    id: it
    property string label: ""
    property bool on: false
    property string action: ""
    property bool interactive: true
    implicitWidth: itRow.implicitWidth
    implicitHeight: 24 * body.u
    opacity: interactive ? 1 : 0.45
    Row {
      id: itRow
      anchors.verticalCenter: parent.verticalCenter
      anchors.right: parent.right
      spacing: 7 * body.u
      T {
        anchors.verticalCenter: parent.verticalCenter
        text: it.label
        px: 11.5
        w: 500
        color: it.on ? body.cText : body.cMuted
      }
      Switch {
        anchors.verticalCenter: parent.verticalCenter
        on: it.on
      }
    }
    Tap {
      anchors.fill: parent
      action: it.action
      enabled: it.interactive
    }
  }

  component ToggleTile: Rectangle {
    id: tile
    property string label: ""
    property bool on: false
    property string action: ""
    property bool interactive: true
    height: 38 * body.u
    radius: body.rr(6)
    color: tileTap.containsMouse && tile.interactive ? body.hoverFill : body.cCard
    border.width: body.hair
    border.color: tile.on ? body.hoverLine : body.cLine
    opacity: tile.interactive ? 1 : 0.5
    scale: tileTap.pressed ? 0.985 : 1.0
    Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 120 } }
    Behavior on border.color { ColorAnimation { duration: body.reduceMotion ? 0 : 150 } }
    Behavior on scale {
      NumberAnimation { duration: body.reduceMotion ? 0 : 110; easing.type: Easing.OutCubic }
    }
    T {
      anchors.left: parent.left
      anchors.leftMargin: 11 * body.u
      anchors.right: sw.left
      anchors.rightMargin: 6 * body.u
      anchors.verticalCenter: parent.verticalCenter
      text: tile.label
      px: 12
      w: 500
    }
    Switch {
      id: sw
      anchors.right: parent.right
      anchors.rightMargin: 9 * body.u
      anchors.verticalCenter: parent.verticalCenter
      on: tile.on
    }
    Tap {
      id: tileTap
      anchors.fill: parent
      action: tile.action
      enabled: tile.interactive
    }
  }

  component Btn: Rectangle {
    id: btn
    property string label: ""
    property string action: ""
    property string value: ""
    property string glyph: ""
    property bool interactive: true
    implicitHeight: 42 * body.u
    radius: body.rr(4)
    color: !btn.interactive ? body.cTrack
      : btnTap.pressed ? Qt.darker(body.cAccent, 1.08)
      : btnTap.containsMouse ? Qt.lighter(body.cAccent, 1.08)
      : body.cAccent
    opacity: btn.interactive ? 1 : 0.5
    scale: btnTap.pressed ? 0.985 : 1.0
    Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 110 } }
    Behavior on scale {
      NumberAnimation { duration: body.reduceMotion ? 0 : 110; easing.type: Easing.OutCubic }
    }
    Row {
      anchors.centerIn: parent
      spacing: 7 * body.u
      DotIcon {
        anchors.verticalCenter: parent.verticalCenter
        visible: btn.glyph !== ""
        glyph: btn.glyph
        size: 13
        color: body.cInk
      }
      T {
        anchors.verticalCenter: parent.verticalCenter
        text: btn.label.toUpperCase()
        px: 11.5
        w: 650
        family: body.monoFamily
        color: body.cInk
        font.letterSpacing: 0.7 * body.u
      }
    }
    Tap {
      id: btnTap
      anchors.fill: parent
      action: btn.action
      value: btn.value
      enabled: btn.interactive
    }
  }

  component ScrollBar: Rectangle {
    property var target: null
    visible: target && target.contentHeight > target.height + 1
    x: body.width - body.pad - 5 * body.u
    width: 3 * body.u
    radius: width / 2
    height: target ? Math.max(18 * body.u, target.height * target.height / Math.max(1, target.contentHeight)) : 0
    y: target ? Math.min(target.height - height, target.contentY / Math.max(1, target.contentHeight - target.height) * (target.height - height)) : 0
    color: body.cMuted
    opacity: target && (target.moving || target.flicking) ? 0.9 : 0.5
    Behavior on opacity { NumberAnimation { duration: body.reduceMotion ? 0 : 160 } }
    z: 3
  }

  // Soft fade over the edge of a scrollable list that still has more to show.
  component ScrollShadow: Rectangle {
    id: shade
    color: "transparent"
    property var target: null
    property bool edgeBottom: true
    x: 0
    y: shade.edgeBottom ? (parent ? parent.height - height : 0) : 0
    width: parent ? parent.width : 0
    height: 22 * body.u
    visible: opacity > 0.001
    opacity: {
      if (!shade.target) return 0
      var over = shade.target.contentHeight - shade.target.height
      if (over <= 1) return 0
      var near = shade.edgeBottom ? over - shade.target.contentY : shade.target.contentY
      return Math.max(0, Math.min(1, near / Math.max(1, height)))
    }
    Behavior on opacity { NumberAnimation { duration: body.reduceMotion ? 0 : 110 } }
    z: 2
    gradient: Gradient {
      GradientStop {
        position: 0
        color: shade.edgeBottom ? Qt.rgba(body.cBg.r, body.cBg.g, body.cBg.b, 0) : body.cBg
      }
      GradientStop {
        position: 1
        color: shade.edgeBottom ? body.cBg : Qt.rgba(body.cBg.r, body.cBg.g, body.cBg.b, 0)
      }
    }
  }

  Rectangle {
    anchors.fill: parent
    color: body.cBg
  }

  // ---------------------------------------------------------------- header

  Item {
    id: header
    x: body.pad
    y: 12 * body.u
    width: body.width - 2 * body.pad
    height: 30 * body.u
    opacity: body.reveal

    Row {
      anchors.left: parent.left
      anchors.verticalCenter: parent.verticalCenter
      spacing: 8 * body.u
      Mark {
        anchors.verticalCenter: parent.verticalCenter
        height: 18 * body.u
        width: height * 21 / 19
        color: body.cAccent
      }
      T {
        anchors.verticalCenter: parent.verticalCenter
        text: body.t("title", "Refect")
        px: 22
        w: 900
        family: body.dotFamily
        color: body.cText
        lh: 1.0
        font.letterSpacing: 0.6 * body.u
      }
    }

    Row {
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      spacing: 8 * body.u
      Dots {
        anchors.verticalCenter: parent.verticalCenter
        visible: body.busy
        running: body.busy
      }
      BypassRocker {
        anchors.verticalCenter: parent.verticalCenter
        on: !body.bypassed
        interactive: !!body.status && !body.busy
      }
      IconBtn {
        anchors.verticalCenter: parent.verticalCenter
        glyph: "refresh"
        action: "refresh"
        interactive: !body.busy
      }
    }
  }

  // ---------------------------------------------------------------- scrollable content

  Flickable {
    id: flick
    x: 0
    y: 58 * body.u
    width: body.width
    height: Math.max(0, (body.height - body.pad - 42 * body.u) - 10 * body.u - y)
    opacity: body.reveal
    contentWidth: width
    contentHeight: column.height + 8 * body.u
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    flickableDirection: Flickable.VerticalFlick

    Column {
      id: column
      x: body.pad
      width: flick.width - 2 * body.pad
      spacing: 0

      Item { width: 1; height: 8 * body.u }

      // Hero: preset name and a line of status details.
      Column {
        id: heroCol
        width: parent.width
        spacing: 6 * body.u

        T {
          width: parent.width
          text: body.activeTitle
          px: 27
          lh: 1.04
          w: 900
          family: body.dotFamily
          color: body.cText
          font.letterSpacing: 0.54 * body.u
          wrapMode: Text.Wrap
          maximumLineCount: 2
          elide: Text.ElideRight
        }

        Item {
          width: parent.width
          height: Math.max(subtitleRow.implicitHeight, preampText.implicitHeight)

          Row {
            id: subtitleRow
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            spacing: 6 * body.u
            Rectangle {
              visible: !!body.preset
              anchors.verticalCenter: parent.verticalCenter
              width: 6 * body.u
              height: width
              radius: width / 2
              color: body.activeTint
            }
            T {
              anchors.verticalCenter: parent.verticalCenter
              visible: !!body.preset
              text: body.preset ? String(body.preset.group || body.t("group.saved", "My presets")) : ""
              px: 11.5
              w: 650
              color: body.activeTint
            }
            T {
              anchors.verticalCenter: parent.verticalCenter
              visible: !!body.preset
              text: "·"
              px: 11.5
              color: body.cFaint
            }
            T {
              anchors.verticalCenter: parent.verticalCenter
              visible: !!body.preset
              text: body.bypassed ? body.t("status.bypassed", "Bypassed") : body.t("status.on", "On")
              px: 11.5
              w: 500
              color: body.bypassed ? body.cRed : body.cMuted
            }
            Row {
              anchors.verticalCenter: parent.verticalCenter
              visible: !!body.preset && body.preset.modified === true
              spacing: 3 * body.u
              T {
                anchors.verticalCenter: parent.verticalCenter
                text: "·"
                px: 11.5
                color: body.cFaint
              }
              DotIcon {
                anchors.verticalCenter: parent.verticalCenter
                glyph: "edit"
                size: 10
                color: body.cAccent
              }
              T {
                anchors.verticalCenter: parent.verticalCenter
                text: body.t("status.edited", "Edited")
                px: 11.5
                w: 600
                color: body.cAccent
              }
            }
          }

          T {
            id: preampText
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            visible: !!body.preset && body.preset.preamp !== undefined
            text: body.preset ? body.t("preamp", "Preamp %1 dB").arg(body.dbText(body.preset.preamp)) : ""
            px: 10.5
            num: true
            color: body.cMuted
          }
        }

        T {
          visible: !!body.status && body.errorText !== ""
          width: parent.width
          text: body.errorText
          px: 12
          lh: 1.35
          color: body.cRed
          wrapMode: Text.Wrap
          maximumLineCount: 2
          elide: Text.ElideRight
        }
      }

      Item { width: 1; height: 20 * body.u }

      // Presets section header
      Item {
        width: parent.width
        height: 24 * body.u
        T {
          anchors.left: parent.left
          anchors.verticalCenter: parent.verticalCenter
          text: body.t("section.preset", "Presets")
          px: 10
          w: 700
          family: body.monoFamily
          color: body.cMuted
          font.letterSpacing: 1.0 * body.u
        }
        T {
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          visible: body.libraryTotal > 0
          text: String(body.libraryTotal)
          px: 10.5
          num: true
          color: body.cMuted
        }
      }

      Item { width: 1; height: 8 * body.u }

      Item {
        width: parent.width
        height: body.presetRows.length > 0 ? Math.min(body.presetRowsHeight, body.listMaxH) : 40 * body.u

        ListView {
          id: presetList
          anchors.fill: parent
          visible: body.presetRows.length > 0
          clip: true
          spacing: 0
          boundsBehavior: Flickable.StopAtBounds
          model: body.presetRows
          property int lastActive: -1

          function syncActive() {
            if (body.activeRowIndex >= 0 && body.activeRowIndex !== lastActive) {
              lastActive = body.activeRowIndex
              positionViewAtIndex(body.activeRowIndex, ListView.Contain)
            }
          }
          Component.onCompleted: Qt.callLater(syncActive)
          onCountChanged: if (count > 0) Qt.callLater(syncActive)
          Connections {
            target: body
            function onActiveRowIndexChanged() { Qt.callLater(presetList.syncActive) }
          }

          delegate: Item {
            id: prow
            required property var modelData
            required property int index
            readonly property bool isHeader: modelData.kind === "header"
            readonly property var entry: isHeader ? null : modelData.entry
            readonly property bool active: !prow.isHeader && body.activeRowIndex === index
            readonly property bool edited: !prow.isHeader && entry.modified === true
            readonly property color tint: body.groupColor(prow.isHeader
              ? String(prow.modelData.key || "") : String(modelData.group || ""))
            width: ListView.view.width
            height: prow.isHeader ? body.groupRowH : body.presetRowH

            // Group heading: coloured name in a tinted pill, dotted chevron, count.
            Item {
              visible: prow.isHeader
              anchors.fill: parent
              Row {
                anchors.left: parent.left
                anchors.leftMargin: 1 * body.u
                anchors.verticalCenter: parent.verticalCenter
                Rectangle {
                  width: groupChipRow.implicitWidth + 10 * body.u
                  height: 24 * body.u
                  radius: body.rr(4)
                  color: headerTap.containsMouse
                    ? Qt.rgba(prow.tint.r, prow.tint.g, prow.tint.b, 0.16) : "transparent"
                  border.width: headerTap.containsMouse ? body.hair : 0
                  border.color: Qt.rgba(prow.tint.r, prow.tint.g, prow.tint.b, 0.6)
                  Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 100 } }
                  Row {
                    id: groupChipRow
                    anchors.centerIn: parent
                    spacing: 4 * body.u
                    DotIcon {
                      anchors.verticalCenter: parent.verticalCenter
                      glyph: prow.isHeader && prow.modelData.folded === true ? "chevronRight" : "chevronDown"
                      size: 10
                      color: headerTap.containsMouse ? body.cText : body.cMuted
                    }
                    T {
                      anchors.verticalCenter: parent.verticalCenter
                      text: prow.isHeader ? String(prow.modelData.label || "") : ""
                      px: 11.5
                      w: 650
                      color: prow.tint
                    }
                  }
                }
              }
              T {
                anchors.right: parent.right
                anchors.rightMargin: 4 * body.u
                anchors.verticalCenter: parent.verticalCenter
                text: prow.isHeader ? String(prow.modelData.count) : ""
                px: 10.5
                num: true
                color: headerTap.containsMouse ? body.cText : body.cMuted
              }
              MouseArea {
                id: headerTap
                anchors.fill: parent
                hoverEnabled: true
                enabled: body.online
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: if (prow.isHeader) body.toggleGroup(String(prow.modelData.key || ""))
              }
            }

            // Preset row
            Rectangle {
              id: rowBg
              visible: !prow.isHeader
              anchors.fill: parent
              radius: body.rr(6)
              color: prowTap.containsMouse && !prow.active && body.interactive ? body.hoverFill
                : prow.active ? body.cAccentSoft : "transparent"
              border.width: prowTap.containsMouse && !prow.active && body.interactive ? body.hair : 0
              border.color: body.hoverLine
              Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 120 } }

              Rectangle {
                visible: prow.active
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                width: 3 * body.u
                height: 20 * body.u
                radius: width / 2
                color: body.cAccent
              }

              Row {
                anchors.left: parent.left
                anchors.leftMargin: 11 * body.u
                anchors.right: actions.left
                anchors.rightMargin: 6 * body.u
                anchors.verticalCenter: parent.verticalCenter
                spacing: 5 * body.u
                T {
                  anchors.verticalCenter: parent.verticalCenter
                  width: parent.width - (prow.edited ? 15 * body.u : 0)
                  text: prow.entry ? String(prow.entry.name || "") : ""
                  px: 13
                  w: prow.active ? 650 : 500
                  color: prow.active || prowTap.containsMouse ? body.cText : body.cMuted
                }
                DotIcon {
                  visible: prow.edited
                  anchors.verticalCenter: parent.verticalCenter
                  glyph: "edit"
                  size: 10
                  color: body.cAccent
                }
              }

              Row {
                id: actions
                anchors.right: parent.right
                anchors.rightMargin: 6 * body.u
                anchors.verticalCenter: parent.verticalCenter
                spacing: 3 * body.u
                z: 2

                Item {
                  visible: prow.edited
                  width: 24 * body.u
                  height: 24 * body.u
                  Rectangle {
                    anchors.fill: parent
                    radius: body.rr(5)
                    color: revTap.containsMouse && body.interactive ? body.hoverFill : "transparent"
                  }
                  DotIcon {
                    anchors.centerIn: parent
                    glyph: "undo"
                    size: 12
                    color: body.cAccent
                    opacity: body.interactive ? 1 : 0.4
                  }
                  MouseArea {
                    id: revTap
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: body.interactive && prow.edited
                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: body.act("revert", String(prow.entry ? prow.entry.name || "" : ""))
                  }
                }

                DotIcon {
                  visible: prow.active
                  anchors.verticalCenter: parent.verticalCenter
                  glyph: "check"
                  size: 13
                  color: body.cAccent
                }
              }

              MouseArea {
                id: prowTap
                anchors.left: parent.left
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.right: prow.edited ? actions.left : parent.right
                hoverEnabled: true
                enabled: body.interactive && !prow.active
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: body.act("preset", String(prow.entry ? prow.entry.name || "" : ""))
              }
            }
          }
        }

        T {
          visible: body.presetRows.length === 0
          anchors.fill: parent
          verticalAlignment: Text.AlignVCenter
          text: body.t("presets.empty", "No presets found")
          px: 12
          color: body.cMuted
        }
        ScrollShadow { target: presetList; edgeBottom: false }
        ScrollShadow { target: presetList; edgeBottom: true }
        ScrollBar { target: presetList }
      }

      Item { width: 1; height: 22 * body.u }

      // Outputs section header with auto-output toggle
      Item {
        width: parent.width
        height: Math.max(26 * body.u, outputToggle.implicitHeight)
        T {
          anchors.left: parent.left
          anchors.verticalCenter: parent.verticalCenter
          text: body.t("section.output", "Output")
          px: 10
          w: 700
          family: body.monoFamily
          color: body.cMuted
          font.letterSpacing: 1.0 * body.u
        }
        InlineToggle {
          id: outputToggle
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          label: body.t("output.auto", "Auto output")
          on: body.autoOutput
          action: "auto-output"
          interactive: body.interactive
        }
      }

      Item { width: 1; height: 8 * body.u }

      Item {
        width: parent.width
        height: body.outputs.length > 0
          ? Math.min(body.outputs.length * body.outputRowH + Math.max(0, body.outputs.length - 1) * 2 * body.u, body.outputListMaxH)
          : 38 * body.u

        ListView {
          id: outputList
          anchors.fill: parent
          visible: body.outputs.length > 0
          clip: true
          spacing: 2 * body.u
          boundsBehavior: Flickable.StopAtBounds
          model: body.outputs

          delegate: Rectangle {
            id: orow
            required property var modelData
            required property int index
            readonly property bool chosen: orow.modelData.selected === true
            readonly property string link: {
              var n = String(orow.modelData.name || "")
              return body.autoload[n] ? String(body.autoload[n]) : ""
            }
            width: ListView.view.width
            height: body.outputRowH
            radius: body.rr(6)
            color: orow.chosen ? body.cAccentSoft
              : orowTap.containsMouse && body.interactive ? body.hoverFill
              : "transparent"
            border.width: orow.chosen ? body.hair : 0
            border.color: orow.chosen ? body.cAccentLine : body.hoverLine
            Behavior on color { ColorAnimation { duration: body.reduceMotion ? 0 : 120 } }

            DotIcon {
              anchors.left: parent.left
              anchors.leftMargin: 9 * body.u
              anchors.verticalCenter: parent.verticalCenter
              glyph: "check"
              size: 13
              opacity: orow.chosen ? 1 : 0
              color: body.cAccent
            }
            T {
              anchors.left: parent.left
              anchors.leftMargin: 27 * body.u
              anchors.right: olink.visible ? olink.left : parent.right
              anchors.rightMargin: 8 * body.u
              anchors.verticalCenter: parent.verticalCenter
              text: String(orow.modelData.label || orow.modelData.name || "")
              px: 12.5
              w: orow.chosen ? 600 : 450
              color: orow.chosen ? body.cText : (orowTap.containsMouse ? body.cText : body.cMuted)
            }
            T {
              id: olink
              visible: orow.link !== ""
              anchors.right: parent.right
              anchors.rightMargin: 9 * body.u
              anchors.verticalCenter: parent.verticalCenter
              width: Math.min(implicitWidth, parent.width * 0.34)
              text: orow.link
              px: 10.5
              color: body.cMuted
            }
            Tap {
              id: orowTap
              anchors.fill: parent
              action: "output"
              value: String(orow.modelData.index)
              enabled: body.interactive && !orow.chosen
            }
          }
        }

        T {
          visible: body.outputs.length === 0
          anchors.fill: parent
          verticalAlignment: Text.AlignVCenter
          text: body.t("outputs.empty", "No output devices")
          px: 12
          color: body.cMuted
        }
        ScrollShadow { target: outputList; edgeBottom: false }
        ScrollShadow { target: outputList; edgeBottom: true }
        ScrollBar { target: outputList }
      }

      Item {
        id: autoloadWrap
        width: parent.width
        clip: true
        height: body.autoloadShown ? 50 * body.u : 0
        Behavior on height { NumberAnimation { duration: body.reduceMotion ? 0 : 150; easing.type: Easing.OutCubic } }

        ToggleTile {
          anchors.left: parent.left
          anchors.right: parent.right
          anchors.bottom: parent.bottom
          height: 40 * body.u
          opacity: body.autoloadShown ? 1 : 0
          label: body.t("autoload.toggle", "Autoload on this output")
          on: body.autoloadOn
          action: "autoload"
          interactive: body.canLink
          Behavior on opacity { NumberAnimation { duration: body.reduceMotion ? 0 : 130 } }
        }
      }

      Item { width: 1; height: 10 * body.u }
    }
  }

  // Bottom shadow hint when the panel itself has more content below.
  Rectangle {
    x: 0
    y: flick.y + flick.height - height
    width: body.width
    height: 24 * body.u
    z: 2
    visible: opacity > 0.001
    opacity: {
      var over = flick.contentHeight - flick.height
      if (over <= 1) return 0
      return Math.max(0, Math.min(1, (over - flick.contentY) / height))
    }
    Behavior on opacity { NumberAnimation { duration: body.reduceMotion ? 0 : 110 } }
    gradient: Gradient {
      GradientStop { position: 0; color: Qt.rgba(body.cBg.r, body.cBg.g, body.cBg.b, 0) }
      GradientStop { position: 1; color: body.cBg }
    }
  }

  // ---------------------------------------------------------------- footer

  Item {
    id: footer
    x: body.pad
    y: body.height - body.pad - 42 * body.u
    width: body.width - 2 * body.pad
    height: 42 * body.u
    opacity: body.reveal

    Btn {
      anchors.fill: parent
      label: body.t("action.open", "Open Refect")
      action: "open"
      glyph: "arrowRight"
      interactive: true
    }
  }
}
