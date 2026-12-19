//! The line-oriented declarations and block delimiters in the bundled modes.
use super::super::languages::hex_record;
use super::FoldRange;
use regex::Regex;
use std::sync::LazyLock;

pub(super) const MAX_BYTES: usize = 2 * 1024 * 1024;

pub(in super::super) struct Symbol {
    pub name: String,
    pub kind: &'static str,
    pub offset: usize,
    pub line: usize,
}

#[derive(Default)]
pub(in super::super) struct Structure {
    pub symbols: Vec<Symbol>,
    pub folds: Vec<FoldRange>,
}

struct Block<'a> {
    row: usize,
    kind: &'static str,
    name: &'a str,
}

#[derive(Default)]
struct Scan<'a> {
    result: Structure,
    blocks: Vec<Block<'a>>,
    sections: Vec<(usize, usize)>,
    symbols: usize,
}

impl<'a> Scan<'a> {
    fn add_symbol(&mut self, kind: &'static str, name: &str, offset: usize, row: usize) {
        if self.result.symbols.len() < self.symbols {
            self.result.symbols.push(Symbol {
                name: name.chars().take(160).collect(),
                kind,
                offset,
                line: row + 1,
            });
        }
    }

    fn open(&mut self, kind: &'static str, name: &'a str, row: usize) {
        self.blocks.push(Block { row, kind, name });
    }

    fn close(&mut self, name: &str, row: usize) {
        if let Some(i) = self.blocks.iter().rposition(|b| {
            name.is_empty()
                || b.kind.eq_ignore_ascii_case(name)
                || b.name.eq_ignore_ascii_case(name)
        }) {
            let start = self.blocks[i].row;
            self.blocks.truncate(i);
            self.add_fold(start, row);
        }
    }

    fn sections_through(&mut self, depth: usize, through: usize) {
        while self
            .sections
            .last()
            .is_some_and(|&(level, _)| level >= depth)
        {
            let (_, start) = self.sections.pop().unwrap();
            self.add_fold(start, through);
        }
    }

    fn section(&mut self, depth: usize, row: usize) {
        self.sections_through(depth, row.saturating_sub(1));
        self.sections.push((depth, row));
    }

    fn add_fold(&mut self, start: usize, end: usize) {
        if end > start {
            self.result.folds.push(FoldRange::new(start, end));
        }
    }
}

macro_rules! patterns {
    ($($name:ident = $pattern:literal);+ $(;)?) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());)+
    }
}

patterns! {
    AUTO_FUNC = r"(?i)^func\s+([a-z_]\w*)";
    AUTO_REGION = r"(?i)^#region(?:\s+(.*\S))?\s*$";
    AUTO_IF = r#"(?i)^if\b(?:[^;"']|"[^"]*"|'[^']*')*\bthen\s*(?:;.*)?$"#;
    COBOL_SEQ = r"^[ 0-9]{6}[ Dd\-*/]";
    COBOL_DIVISION = r"(?i)^([a-z][\w-]*\s+division)\b";
    COBOL_SECTION = r"(?i)^([a-z][\w-]*\s+section)\b";
    COBOL_PROGRAM = r"(?i)^program-id\.\s*([a-z0-9][\w-]*)";
    COBOL_DATA = r"(?i)^(01|77|78)\s+([a-z0-9][\w-]*)\b";
    COBOL_PARAGRAPH = r"(?i)^([a-z0-9][\w-]*)\.(?:\s*\*>.*)?\s*$";
    INNO_SECTION = r"^\[([\w.]+)\]\s*(?:;.*)?$";
    INNO_ROUTINE = r"(?i)^(function|procedure)\s+([a-z_]\w*)";
    VHDL_DECL = r"(?i)^(entity|architecture|package(?:\s+body)?|configuration|component|(?:pure\s+|impure\s+)?(?:procedure|function))\s+([a-z_]\w*)\b(.*)";
    VHDL_RECORD = r"(?i)^type\s+([a-z_]\w*)\s+is\s+record\s*$";
    VHDL_LABEL = r"(?i)^([a-z_]\w*)\s*:\s*(?:postponed\s+)?(process|block|for|if|case)\b(.*)";
    VHDL_BODY = r"(?i)^(process|if|case|for|while|loop)\b(.*)";
    VHDL_END = r"(?i)^end\b(?:\s+(postponed|package)\b)?\s*([a-z_]\w*)?[^;]*;";
}

fn first_word(line: &str) -> &str {
    line.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '#' | '-'))
        .next()
        .unwrap_or_default()
}

pub(super) fn autoit_comment(line: &str, in_block: bool) -> (bool, bool) {
    let word = first_word(line.trim_start());
    let starts = word.eq_ignore_ascii_case("#cs") || word.eq_ignore_ascii_case("#comments-start");
    let ends = word.eq_ignore_ascii_case("#ce") || word.eq_ignore_ascii_case("#comments-end");
    (in_block || starts || ends, !ends && (in_block || starts))
}

pub(super) fn supports(id: &str) -> bool {
    matches!(id, "autoit" | "cobol" | "inno" | "ihex" | "vhdl")
}

pub(in super::super) fn analyze(id: &str, text: &str, symbols: usize) -> Option<Structure> {
    if !supports(id) {
        return None;
    }
    let mut scan = Scan {
        symbols,
        ..Default::default()
    };
    let (mut offset, mut last) = (0, 0);
    let (mut comment, mut code_section, mut procedure) = (false, false, false);
    for (row, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\r', '\n']);
        let mut start = offset;
        offset += raw.len();
        last = row;
        let line = if row == 0 {
            line.strip_prefix('\u{feff}').unwrap_or(line)
        } else {
            line
        };
        start += raw.trim_end_matches(['\r', '\n']).len() - line.len();
        let line = if id == "cobol" {
            if let Some(seq) = COBOL_SEQ.find(line).filter(|_| {
                !matches!(line.as_bytes()[6], b'D' | b'd')
                    || line.as_bytes().get(7).is_none_or(u8::is_ascii_whitespace)
            }) {
                if matches!(line.as_bytes()[6], b'*' | b'/') {
                    continue;
                }
                start += seq.end();
                &line[seq.end()..]
            } else {
                line
            }
        } else {
            line
        };
        let trimmed = line.trim_start();
        start += line.len() - trimmed.len();
        let line = trimmed;
        let word = first_word(line).to_ascii_lowercase();
        match id {
            "autoit" => {
                let (skip, next) = autoit_comment(line, comment);
                if skip {
                    if next && !comment {
                        scan.open("comment", "", row);
                    }
                    if comment && !next {
                        scan.close("comment", row);
                    }
                    comment = next;
                    continue;
                }
                if let Some(name) = AUTO_FUNC.captures(line).and_then(|c| c.get(1)) {
                    scan.add_symbol("fn", name.as_str(), start + name.start(), row);
                    scan.open("func", name.as_str(), row);
                } else if let Some(region) = AUTO_REGION.captures(line) {
                    if let Some(name) = region.get(1) {
                        scan.add_symbol("region", name.as_str(), start + name.start(), row);
                    }
                    scan.open("region", "", row);
                } else if AUTO_IF.is_match(line) {
                    scan.open("if", "", row);
                } else {
                    match word.as_str() {
                        "for" => scan.open("for", "", row),
                        "while" => scan.open("while", "", row),
                        "do" => scan.open("do", "", row),
                        "select" => scan.open("select", "", row),
                        "switch" => scan.open("switch", "", row),
                        "with" => scan.open("with", "", row),
                        "next" => scan.close("for", row),
                        "wend" => scan.close("while", row),
                        "until" => scan.close("do", row),
                        "#endregion" => scan.close("region", row),
                        end @ ("endfunc" | "endif" | "endselect" | "endswitch" | "endwith") => {
                            scan.close(&end[3..], row);
                        }
                        _ => {}
                    }
                }
            }
            "cobol" => {
                if let Some(name) = COBOL_DIVISION.captures(line).and_then(|c| c.get(1)) {
                    procedure = word == "procedure";
                    scan.add_symbol("division", name.as_str(), start + name.start(), row);
                    scan.section(0, row);
                } else if let Some(name) = COBOL_SECTION.captures(line).and_then(|c| c.get(1)) {
                    scan.add_symbol("section", name.as_str(), start + name.start(), row);
                    scan.section(1, row);
                } else if let Some(name) = COBOL_PROGRAM.captures(line).and_then(|c| c.get(1)) {
                    scan.add_symbol("program", name.as_str(), start + name.start(), row);
                } else if !procedure && let Some(data) = COBOL_DATA.captures(line) {
                    let name = data.get(2).unwrap();
                    scan.add_symbol("data", name.as_str(), start + name.start(), row);
                    if &data[1] == "01" {
                        scan.section(2, row);
                    } else {
                        scan.sections_through(2, row.saturating_sub(1));
                    }
                } else if procedure
                    && !word.starts_with("end-")
                    && !matches!(
                        word.as_str(),
                        "exit" | "goback" | "continue" | "return" | "stop"
                    )
                    && let Some(name) = COBOL_PARAGRAPH.captures(line).and_then(|c| c.get(1))
                {
                    scan.add_symbol("paragraph", name.as_str(), start + name.start(), row);
                    scan.section(2, row);
                }
            }
            "inno" => {
                if comment || line.starts_with("(*") || (code_section && line.starts_with('{')) {
                    let end = if comment {
                        if scan.blocks.last().is_some_and(|b| b.name == "}") {
                            "}"
                        } else {
                            "*)"
                        }
                    } else if line.starts_with('{') {
                        "}"
                    } else {
                        "*)"
                    };
                    if !comment && !line.contains(end) {
                        scan.open("comment", end, row);
                    }
                    if comment && line.contains(end) {
                        scan.close("comment", row);
                    }
                    comment = !line.contains(end);
                    continue;
                }
                if let Some(name) = INNO_SECTION.captures(line).and_then(|c| c.get(1)) {
                    scan.blocks.clear();
                    code_section = name.as_str().eq_ignore_ascii_case("code");
                    scan.add_symbol("section", name.as_str(), start + name.start(), row);
                    scan.section(0, row);
                } else if code_section {
                    if let Some(c) = INNO_ROUTINE.captures(line) {
                        let name = c.get(2).unwrap();
                        let kind = if c[1].eq_ignore_ascii_case("function") {
                            "fn"
                        } else {
                            "procedure"
                        };
                        scan.add_symbol(kind, name.as_str(), start + name.start(), row);
                    }
                    match word.as_str() {
                        "begin" | "try" | "case" | "record" => scan.open("end", "", row),
                        "end" => scan.close("end", row),
                        "repeat" => scan.open("repeat", "", row),
                        "until" => scan.close("repeat", row),
                        _ => {}
                    }
                }
            }
            "vhdl" => {
                if comment || line.starts_with("/*") {
                    if !comment && !line.contains("*/") {
                        scan.open("comment", "", row);
                    }
                    if comment && line.contains("*/") {
                        scan.close("comment", row);
                    }
                    comment = !line.contains("*/");
                    continue;
                }
                let line = line.split("--").next().unwrap_or(line).trim_end();
                if let Some(c) = VHDL_END.captures(line) {
                    let target = c.get(2).or_else(|| c.get(1)).map_or("", |m| m.as_str());
                    scan.close(
                        if target.eq_ignore_ascii_case("body") {
                            "package"
                        } else {
                            target
                        },
                        row,
                    );
                } else if let Some(c) = VHDL_DECL.captures(line) {
                    let name = c.get(2).unwrap();
                    let declaration = c[1].to_ascii_lowercase();
                    let kind = match declaration.as_str() {
                        "entity" => "entity",
                        "architecture" => "architecture",
                        "component" => "component",
                        "configuration" => "configuration",
                        value if value.starts_with("package") => "package",
                        value if value.ends_with("procedure") => "procedure",
                        _ => "function",
                    };
                    scan.add_symbol(kind, name.as_str(), start + name.start(), row);
                    if !line.ends_with(';')
                        && !c[3]
                            .trim_start()
                            .to_ascii_lowercase()
                            .starts_with("is new ")
                    {
                        scan.open(kind, name.as_str(), row);
                    }
                } else if let Some(name) = VHDL_RECORD.captures(line).and_then(|c| c.get(1)) {
                    scan.add_symbol("type", name.as_str(), start + name.start(), row);
                    scan.open("record", name.as_str(), row);
                } else if let Some(c) = VHDL_LABEL.captures(line) {
                    let name = c.get(1).unwrap();
                    let kind = match c[2].to_ascii_lowercase().as_str() {
                        "process" => Some("process"),
                        "block" => Some("block"),
                        _ if c[3].to_ascii_lowercase().ends_with("generate") => Some("generate"),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        scan.add_symbol(kind, name.as_str(), start + name.start(), row);
                        scan.open(kind, name.as_str(), row);
                    }
                } else if let Some(c) = VHDL_BODY.captures(line) {
                    let tail = c[2].to_ascii_lowercase();
                    match word.as_str() {
                        "process" => scan.open("process", "", row),
                        "if" if tail.ends_with(" then") => scan.open("if", "", row),
                        "case" if tail.ends_with(" is") => scan.open("case", "", row),
                        "for" | "while" if tail.ends_with(" loop") => scan.open("loop", "", row),
                        "loop" => scan.open("loop", "", row),
                        _ => {}
                    }
                }
            }
            "ihex" => {
                let Some(record) = hex_record(line) else {
                    if !line.is_empty() {
                        scan.sections_through(0, row.saturating_sub(1));
                    }
                    continue;
                };
                match &record[6..8] {
                    "00" if scan.sections.is_empty() => {
                        scan.add_symbol("data", &format!("0x{}", &record[2..6]), start + 3, row);
                        scan.section(0, row);
                    }
                    "02" | "04" if record.len() == 14 => {
                        let segment = &record[6..8] == "02";
                        let base = u32::from_str_radix(&record[8..12], 16).unwrap()
                            << if segment { 4 } else { 16 };
                        scan.add_symbol("address", &format!("0x{base:08X}"), start + 9, row);
                        scan.section(0, row);
                    }
                    "01" | "03" | "05" => scan.sections_through(0, row.saturating_sub(1)),
                    _ => {}
                }
            }
            _ => unreachable!(),
        }
    }
    scan.sections_through(0, last);
    scan.result
        .folds
        .sort_unstable_by_key(|fold| (fold.start_line, std::cmp::Reverse(fold.end_line)));
    Some(scan.result)
}
