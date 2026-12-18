import AppKit

extension Controller {
  func highlight() {
    highlightTask?.cancel()
    let job = DispatchWorkItem {
      guard let d = self.active, let lm = d.pad.layoutManager, let tc = d.pad.textContainer else {
        return
      }
      let vr = lm.characterRange(
        forGlyphRange: lm.glyphRange(forBoundingRect: d.pad.visibleRect, in: tc),
        actualGlyphRange: nil)
      let start = d.starts[d.line(vr.location)]
      let range = NSRange(
        location: start, length: min(65536, min(d.ns.length, NSMaxRange(vr) + 500) - start))
      lm.removeTemporaryAttribute(.foregroundColor, forCharacterRange: range)
      guard d.language != "Plain Text", !d.viewer, d.size < 10_485_760 else { return }
      let sample = d.ns.substring(with: range)
      let keywords =
        "fn|let|pub|self|mut|use|mod|impl|if|else|match|for|in|while|loop|as|struct|enum|trait|const|static|return|var|func|class|export|import|from|def|async|await|try|catch|new|interface|type|function|switch|case|break|continue|guard|private|final|select|where|insert|update|delete|create|table|order|by|group|join|into|and|or|not|do|then|fi|echo"
      let literal = #""(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'"#
      let comment =
        ["Python", "Bash", "TOML", "YAML"].contains(d.language)
        ? "#.*" : d.language == "SQL" ? "--.*" : "//.*|/\\*[\\s\\S]*?\\*/"
      let pat =
        "(\(literal))|(\(comment))|\\b(true|false|null|nil|[0-9]+(?:\\.[0-9]+)?)\\b|\\b(\(d.language=="JSON" ? "true":keywords))\\b"
        + (d.language == "Markdown" ? "|(^#+.*)" : d.language == "HTML" ? "|(</?[\\w-]+)" : "")
      guard
        let re = try? NSRegularExpression(
          pattern: pat, options: [.anchorsMatchLines, .caseInsensitive])
      else { return }
      let t = d.theme
      for m in re.matches(in: sample, range: NSRange(location: 0, length: range.length)) {
        let c =
          m.range(at: 1).location != NSNotFound
          ? t.color(0x187052, 0x93d8b3)
          : m.range(at: 2).location != NSNotFound
            ? t.muted
            : m.range(at: 3).location != NSNotFound
              ? t.color(0x9a4810, 0xf6be87) : t.color(0x743898, 0xcfabfa)
        lm.addTemporaryAttribute(
          .foregroundColor, value: c,
          forCharacterRange: NSRange(location: start + m.range.location, length: m.range.length))
      }
      measure("syntax")
    }
    highlightTask = job
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.055, execute: job)
  }
  func transform(_ action: String) {
    guard let d = active else { return }
    let r = d.pad.selectedRange()
    let a = d.line(r.location)
    let b = d.line(max(r.location, NSMaxRange(r) - 1))
    let n = d.starts.count
    func span(_ start: Int, _ end: Int) -> NSRange {
      NSRange(
        location: d.starts[start],
        length: (end + 1 < n ? d.starts[end + 1] : d.ns.length) - d.starts[start])
    }
    func content(_ i: Int) -> String {
      var end = 0
      d.ns.getLineStart(
        nil, end: nil, contentsEnd: &end, for: NSRange(location: d.starts[i], length: 0))
      return d.ns.substring(with: NSRange(location: d.starts[i], length: max(0, end - d.starts[i])))
    }
    switch action {
    case "Toggle Bookmark":
      d.marks.formSymmetricDifference([a])
      update()
      return
    case "Next Bookmark", "Previous Bookmark":
      let sorted = d.marks.sorted()
      if let i = action.hasPrefix("Next")
        ? (sorted.first { $0 > a } ?? sorted.first) : (sorted.last { $0 < a } ?? sorted.last)
      {
        go(d, i + 1)
      }
      return
    case "Copy Marked Lines", "Delete Marked Lines":
      let ids = d.marks.sorted().filter { $0 < n }
      guard !ids.isEmpty else { return }
      if action.hasPrefix("Copy") {
        let p = NSPasteboard.general
        p.clearContents()
        p.setString(ids.map(content).joined(separator: d.newline), forType: .string)
      } else if d.pad.isEditable {
        let out = NSMutableString(string: d.pad.string)
        for i in ids.reversed() { out.deleteCharacters(in: span(i, i)) }
        d.replace(NSRange(location: 0, length: d.ns.length), out as String)
        d.marks = []
      }
      return
    case "Match Bracket":
      let pairs = "()[]{}".utf16.map { $0 }
      guard r.location < d.ns.length, let j = pairs.firstIndex(of: d.ns.character(at: r.location))
      else { return }
      var depth = 0
      var k = r.location
      while k >= 0 && k < d.ns.length {
        let u = d.ns.character(at: k)
        if u == pairs[j] { depth += 1 }
        if u == pairs[j ^ 1] { depth -= 1 }
        if depth == 0 {
          d.goto(NSRange(location: k, length: 1))
          return
        }
        k += j % 2 == 0 ? 1 : -1
      }
      return
    default: break
    }
    guard d.pad.isEditable else { return }
    var lo = a
    var hi = b
    if action == "Move Lines Up" {
      guard a > 0 else { return }
      lo -= 1
    }
    if action == "Move Lines Down" {
      guard b + 1 < n else { return }
      hi += 1
    }
    if r.length == 0
      && [
        "Sort Lines", "Remove Duplicate Lines", "Trim Trailing Whitespace", "Spaces to Tabs",
        "Tabs to Spaces",
      ].contains(action)
    {
      lo = 0
      hi = n - 1
      if hi > 0 && d.starts[hi] == d.ns.length { hi -= 1 }
    }
    var lines = (lo...hi).map(content)
    let endings = (lo...hi).map { i in
      String(d.ns.substring(with: span(i, i)).dropFirst(lines[i - lo].count))
    }
    let area = span(lo, hi)
    switch action {
    case "Duplicate Lines": lines += lines
    case "Move Lines Up": lines.append(lines.removeFirst())
    case "Move Lines Down": lines.insert(lines.removeLast(), at: 0)
    case "Sort Lines": lines.sort()
    case "Join Lines": lines = [lines.joined(separator: " ")]
    case "Remove Duplicate Lines":
      var seen = Set<String>()
      lines = lines.filter { seen.insert($0).inserted }
    case "Trim Trailing Whitespace":
      lines = lines.map {
        $0.replacingOccurrences(of: "[ \\t]+$", with: "", options: .regularExpression)
      }
    case "Tabs to Spaces": lines = lines.map { $0.replacingOccurrences(of: "\t", with: "    ") }
    case "Spaces to Tabs":
      lines = lines.map {
        let count = $0.prefix { $0 == " " }.count
        return String(repeating: "\t", count: count / 4) + $0.dropFirst(count / 4 * 4)
      }
    case "Toggle Line Comments":
      let prefix =
        ["Python", "Bash", "YAML", "TOML"].contains(d.language)
        ? "# " : d.language == "SQL" ? "-- " : "// "
      let remove = lines.allSatisfy { $0.hasPrefix(prefix) }
      lines = lines.map { remove ? String($0.dropFirst(prefix.count)) : prefix + $0 }
    case "Insert Column…", "Number Column…":
      let numeric = action.hasPrefix("Number")
      guard
        let s = prompt(numeric ? "Start number" : "Insert at selection column", numeric ? "1" : "")
      else { return }
      let col = d.ns.substring(
        with: NSRange(location: d.starts[a], length: r.location - d.starts[a])
      ).count
      for i in lines.indices {
        let row = lines[i]
        let value = numeric ? String((Int(s) ?? 1) &+ i) : s
        lines[i] =
          String(row.prefix(col)) + String(repeating: " ", count: max(0, col - row.count)) + value
          + String(row.dropFirst(col))
      }
    default: return
    }
    var out = ""
    for (i, s) in lines.enumerated() {
      out += s
      if i == lines.count - 1 {
        out += endings.last!
      } else {
        out += (i < endings.count && !endings[i].isEmpty) ? endings[i] : d.newline
      }
    }
    d.replace(area, out)
  }
}
