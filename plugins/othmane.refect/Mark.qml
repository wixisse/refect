import QtQuick

// Refect's dotted equalizer mark: four columns of dots, tall to short, on a common baseline.
Canvas {
  id: mark

  property color color: "#eceae6"

  implicitWidth: 21
  implicitHeight: 19

  onColorChanged: requestPaint()
  onWidthChanged: requestPaint()
  onHeightChanged: requestPaint()

  onPaint: {
    var ctx = getContext("2d")
    ctx.clearRect(0, 0, width, height)
    var counts = [3, 5, 4, 6]
    var rows = 6
    var dot = Math.max(1.2, Math.min(width, height) / 9.2)
    var gapY = Math.max(0.8, (height - rows * dot) / Math.max(1, rows - 1))
    var gapX = Math.max(0.8, (width - counts.length * dot) / Math.max(1, counts.length - 1))
    ctx.fillStyle = color
    for (var col = 0; col < counts.length; col++) {
      var cx = col * (dot + gapX) + dot / 2
      for (var row = 0; row < counts[col]; row++) {
        var cy = height - dot / 2 - row * (dot + gapY)
        ctx.beginPath()
        ctx.arc(cx, cy, dot * 0.46, 0, Math.PI * 2)
        ctx.fill()
      }
    }
  }
}
