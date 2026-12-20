use super::*;
use rspad::recovery::preferences::UserTokenStyle;
type Field = Entity<InputState>;
const STYLES: [&str; 24] = [
    "DEFAULT",
    "COMMENTS",
    "LINE COMMENTS",
    "NUMBERS",
    "OPERATORS",
    "FOLDER IN CODE1",
    "FOLDER IN CODE2",
    "FOLDER IN COMMENT",
    "KEYWORDS1",
    "KEYWORDS2",
    "KEYWORDS3",
    "KEYWORDS4",
    "KEYWORDS5",
    "KEYWORDS6",
    "KEYWORDS7",
    "KEYWORDS8",
    "DELIMITERS1",
    "DELIMITERS2",
    "DELIMITERS3",
    "DELIMITERS4",
    "DELIMITERS5",
    "DELIMITERS6",
    "DELIMITERS7",
    "DELIMITERS8",
];
const NEST: [&str; 27] = [
    "Delimiter 1",
    "Delimiter 2",
    "Delimiter 3",
    "Delimiter 4",
    "Delimiter 5",
    "Delimiter 6",
    "Delimiter 7",
    "Delimiter 8",
    "Block comments",
    "Line comments",
    "Keywords 1",
    "Keywords 2",
    "Keywords 3",
    "Keywords 4",
    "Keywords 5",
    "Keywords 6",
    "Keywords 7",
    "Keywords 8",
    "Code open",
    "Code middle",
    "Code close",
    "Comment open",
    "Comment middle",
    "Comment close",
    "Operators 1",
    "Operators 2",
    "Numbers",
];

pub(super) struct Advanced {
    grammar: UserLanguageGrammar,
    keywords: [Field; 8],
    comments: [Field; 5],
    operators: [Field; 2],
    folders: [[Field; 3]; 3],
    delimiters: [[Field; 3]; 8],
    selected: usize,
    colors: [[Field; 2]; 24],
}

impl Advanced {
    pub(super) fn new(grammar: UserLanguageGrammar, w: &mut Window, cx: &mut App) -> Self {
        let mut input = |value: String| cx.new(|cx| InputState::new(w, cx).default_value(value));
        let colors = STYLES.map(|name| {
            let s = grammar.styles.get(name).cloned().unwrap_or_default();
            [s.foreground, s.background]
                .map(|c| input(c.map(|v| format!("#{v:06X}")).unwrap_or_default()))
        });
        let mut field = |v: &Vec<String>| input(xml::list(v));
        Self {
            keywords: grammar.keywords.each_ref().map(&mut field),
            comments: grammar.comments.each_ref().map(&mut field),
            operators: grammar.operators.each_ref().map(&mut field),
            folders: grammar
                .folders
                .each_ref()
                .map(|f| f.each_ref().map(&mut field)),
            delimiters: grammar
                .delimiters
                .each_ref()
                .map(|f| f.each_ref().map(&mut field)),
            selected: 0,
            colors,
            grammar,
        }
    }

    pub(super) fn read(&self, cx: &App) -> Result<UserLanguageGrammar, String> {
        let mut g = self.grammar.clone();
        let words = |f: &Field| xml::words(&f.read(cx).value(), true);
        let markers = |f: &Field| {
            xml::words(&f.read(cx).value(), false)
                .into_iter()
                .map(|s| if s == "EOL" { "\n".into() } else { s })
                .collect::<Vec<_>>()
        };
        g.keywords = self.keywords.each_ref().map(words);
        g.operators = [
            xml::words(&self.operators[0].read(cx).value(), false),
            words(&self.operators[1]),
        ];
        g.comments = self.comments.each_ref().map(markers);
        g.folders = self.folders.each_ref().map(|f| f.each_ref().map(words));
        g.delimiters = self
            .delimiters
            .each_ref()
            .map(|f| f.each_ref().map(markers));
        for (i, [open, _, close]) in g.delimiters.iter().enumerate() {
            if open.is_empty() != close.is_empty()
                || (g.paired_delimiters[i] && (open.len() != close.len() || open.len() < 2))
            {
                return Err(format!(
                    "Check delimiter {} · enter matching open and close lists.",
                    i + 1
                ));
            }
        }
        if g.comments[3].is_empty() != g.comments[4].is_empty() {
            return Err("Enter both block comment markers.".into());
        }
        for (key, fields) in STYLES.iter().zip(&self.colors) {
            let mut s = g.styles.get(*key).cloned().unwrap_or_default();
            let color = |f: &Field| {
                settings::styles::parse_color(&f.read(cx).value())
                    .map_err(|_| format!("{key} · enter six hex digits or leave blank."))
            };
            s.foreground = color(&fields[0])?;
            s.background = color(&fields[1])?;
            if s != UserTokenStyle::default() || g.styles.contains_key(*key) {
                g.styles.insert(key.to_string(), s);
            }
        }
        Ok(g)
    }

    pub(super) fn panel(
        &self,
        page: usize,
        c: chrome::Colors,
        tr: fn(&'static str) -> &'static str,
        cx: &mut Context<Pad>,
    ) -> AnyElement {
        let row = || div().flex().items_center().gap_2().flex_wrap();
        let field = |label: &'static str, f: &Field| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(110.))
                .child(tr(label))
                .child(Input::new(f).aria_label(tr(label)))
        };
        let toggle = |id: usize, label: &'static str, active: bool| {
            div()
                .id(("udl-choice", id))
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .rounded_sm()
                .px_2()
                .py_1()
                .bg(rgb(if active { c.ink } else { c.soft }))
                .text_color(rgb(if active { c.bg } else { c.ink }))
                .child(tr(label))
                .on_click(cx.listener(move |p, _, _, cx| {
                    if let Some(a) = p.designer.as_mut().and_then(|d| d.advanced.as_mut()) {
                        let g = &mut a.grammar;
                        match id {
                            0..=7 => g.prefix[id] = !active,
                            8 => g.fold_comments = !active,
                            9 => g.fold_compact = !active,
                            10..=17 => g.paired_delimiters[id - 10] = !active,
                            20..=43 => a.selected = id - 20,
                            50..=53 | 60..=86 => {
                                let s = g.styles.entry(STYLES[a.selected].into()).or_default();
                                match id {
                                    50..=52 => {
                                        s.font = Some(s.font.unwrap_or(0) ^ (1 << (id - 50)))
                                    }
                                    53 => s.font = None,
                                    _ => s.nesting ^= 1 << (id - 60),
                                }
                            }
                            _ => {}
                        }
                        cx.notify()
                    }
                }))
        };
        let g = &self.grammar;
        let col = div().flex().flex_col().gap_2();
        match page{
            0=>col.child(tr("Use double quotes for multiline phrases and single quotes for one line."))
                .children(self.keywords.iter().enumerate().map(|(i,f)|row().child(field(STYLES[8+i],f)).child(toggle(i,"Prefix",g.prefix[i]))))
                .child(row().child(field("Operators 1",&self.operators[0])).child(field("Operators 2",&self.operators[1]))),
            1=>col.child(row().children(["Line start","Continuation","Line end","Block start","Block end"].into_iter().zip(&self.comments).map(|(name,f)|field(name,f)))),
            2=>col.child(row().child(toggle(8,"Fold comments",g.fold_comments)).child(toggle(9,"Compact folds",g.fold_compact)))
                .children(self.folders.iter().enumerate().map(|(i,group)|row().child(tr(STYLES[i+5])).children(["Open","Middle","Close"].into_iter().zip(group).map(|(name,f)|field(name,f))))),
            3=>col.child(tr("Separate alternatives with spaces. Pair matches open and close lists by position. Use EOL for end of line."))
                .children(self.delimiters.iter().enumerate().map(|(i,group)|row().child(format!("#{}",i+1)).children(["Open","Escape","Close"].into_iter().zip(group).map(|(name,f)|field(name,f))).child(toggle(i+10,"Pair",g.paired_delimiters[i])))),
            _=>{
                let i=self.selected;
                let s=g.styles.get(STYLES[i]).cloned().unwrap_or_default();
                col.child(row().children(STYLES.iter().enumerate().map(|(j,name)|toggle(20+j,name,i==j))))
                    .child(row().child(field("Foreground",&self.colors[i][0])).child(field("Background",&self.colors[i][1]))
                        .children(["Bold","Italic","Underline"].into_iter().enumerate().map(|(j,name)|toggle(50+j,name,s.font.unwrap_or(0)&(1<<j)!=0))).child(toggle(53,"Inherit font",s.font.is_none())))
                    .when(matches!(i,1|2|16..=23),|el|el.child(tr("Allow inside this region")).child(row().children(NEST.iter().enumerate().map(|(j,name)|toggle(60+j,name,s.nesting&(1<<j)!=0)))))
            }
        }.into_any_element()
    }
}
