//! Local completion. Never flatten a large document on the UI thread.
use super::*;
use input::{CompletionProvider, HoverProvider, Rope, RopeExt};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    CompletionTriggerKind, TextEdit,
};
use rspad::recovery::preferences::Preferences;
use std::{collections::BTreeMap, path::Path, rc::Rc};

mod pairs;
pub(super) use pairs::PairFields;
mod paths;
mod signatures;

#[derive(Clone)]
struct Local {
    words: String,
    minimum: usize,
    automatic: bool,
    include_words: bool,
    directory: Option<PathBuf>,
}

fn keywords(id: &str) -> &'static str {
    match id {
        "rust" => {
            "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while Option Some None Result Ok Err String Vec"
        }
        "python" => {
            "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield print range"
        }
        "javascript" | "typescript" | "tsx" | "svelte" | "vue" | "astro" | "ejs" => {
            "async await break case catch class const continue default delete else export extends false finally for from function if import in instanceof let new null of return static super switch this throw true try typeof undefined var while yield"
        }
        "go" => {
            "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var nil true false"
        }
        "java" | "csharp" | "c" | "cpp" | "objc" | "php" | "dart" | "kotlin" | "swift"
        | "scala" => {
            "break case catch class const continue default do double else enum false float for if int long new private public return static struct switch this throw true try void while"
        }
        "sql" => {
            "SELECT FROM WHERE INSERT INTO VALUES UPDATE SET DELETE JOIN LEFT RIGHT INNER OUTER ORDER GROUP BY LIMIT OFFSET ASC DESC HAVING AS AND OR NOT NULL DISTINCT COUNT CREATE TABLE DROP ALTER INDEX PRIMARY KEY"
        }
        "bash" | "fish" => {
            "echo export function if then elif else fi for in do done while case esac return local source exit"
        }
        "ruby" | "erb" => {
            "class module def begin rescue ensure end true false nil do while if elsif else unless require include return yield"
        }
        "lua" => {
            "and break do else elseif end false for function goto if in local nil not or repeat return then true until while"
        }
        "html" => {
            "html head body meta title style script link article aside section header footer main button input label form table span div class href"
        }
        "css" | "less" | "sass" | "scss" => {
            "background border color display flex font gap grid height margin padding position width absolute relative"
        }
        "json" | "json5" | "yaml" | "toml" => "true false null",
        _ => languages::keywords::words(id),
    }
}

impl Local {
    fn new(id: &str, defs: &[UserLanguage], prefs: Preferences) -> Self {
        let mut words = keywords(id).to_owned();
        if let Some(def) = udl::find(defs, id) {
            words = format!("{} {}", def.keywords, def.function_word);
        }
        if let Some(api) = definitions::api(id) {
            words.push_str(&api.names);
        }
        words.push_str(match id {
            "typescript" | "tsx" => " interface type implements readonly public private protected declare namespace keyof unknown number string boolean",
            "swift" => " func let var guard import protocol extension defer throws async await",
            "kotlin" => " fun val var object package import when suspend override",
            "php" => " function echo require include namespace use foreach",
            "java" => " extends implements import package interface final synchronized",
            "cpp" => " namespace template using constexpr virtual override nullptr typename",
            "csharp" => " using namespace async await string interface readonly override",
            "scala" => " def val var trait object extends match",
            _ => "",
        });
        Self {
            words: if prefs.completion_keywords {
                words
            } else {
                String::new()
            },
            include_words: prefs.completion_words,
            minimum: prefs.completion_min.into(),
            automatic: prefs.auto_complete,
            directory: None,
        }
    }
    fn items(&self, text: &Rope, offset: usize, manual: bool) -> Vec<CompletionItem> {
        if offset > text.len() || !text.is_char_boundary(offset) {
            return vec![];
        }
        let ident = |c: char| c.is_alphanumeric() || c == '_';
        let prefix: String = text
            .chars_at(offset)
            .reversed()
            .take_while(|c| ident(*c))
            .take(129)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if prefix.len() > 128
            || (!manual && (!self.automatic || prefix.chars().count() < self.minimum))
        {
            return vec![];
        }
        let start = offset - prefix.len();
        let suffix: usize = text
            .chars_at(offset)
            .take_while(|c| ident(*c))
            .map(char::len_utf8)
            .take(129)
            .sum();
        if suffix > 128 {
            return vec![];
        }
        let end = offset + suffix;
        let needle = prefix.to_lowercase();
        let current = text.slice(start..end).to_string();
        let mut hits = BTreeMap::new();
        let mut add = |word: &str, keyword: bool| {
            if word.is_empty()
                || word.len() > 128
                || word == current
                || (!keyword && word.starts_with(|c: char| c.is_numeric()))
            {
                return;
            }
            if word.to_lowercase().starts_with(&needle) {
                hits.entry(word.to_owned()).or_insert(keyword);
            }
        };
        for word in self.words.split_whitespace() {
            add(word, true);
        }
        if self.include_words {
            // Include both sides of the caret. Drop partial words at the window edges.
            let center = text.byte_to_char_idx(offset);
            let lo = text.char_to_byte_idx(center.saturating_sub(32768));
            let hi = text.char_to_byte_idx((center + 32768).min(text.len_chars()));
            let sample = text.slice(lo..hi).to_string();
            let mut words = sample.split(|c| !ident(c));
            if lo != 0 {
                words.next();
            }
            if hi != text.len() {
                words.next_back();
            }
            for word in words.filter(|word| word.len() >= 2) {
                add(word, false);
            }
        }
        let mut items: Vec<_> = hits.into_iter().collect();
        items.sort_by_key(|(name, keyword)| (!name.starts_with(&prefix), !keyword, name.len()));
        // Use the editor's own position conversion, including non-ASCII text.
        let range =
            lsp_types::Range::new(text.offset_to_position(start), text.offset_to_position(end));
        items
            .into_iter()
            .take(48)
            .map(|(label, keyword)| CompletionItem {
                kind: Some(if keyword {
                    CompletionItemKind::KEYWORD
                } else {
                    CompletionItemKind::TEXT
                }),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
                    range,
                    label.clone(),
                ))),
                label,
                ..Default::default()
            })
            .collect()
    }
}

impl CompletionProvider for Local {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let manual = trigger.trigger_kind == CompletionTriggerKind::INVOKED;
        let provider = self.clone();
        let text = text.clone();
        cx.background_spawn(async move {
            let paths = paths::items(&text, offset, provider.directory.as_deref(), manual);
            Ok(CompletionResponse::Array(if paths.is_empty() {
                provider.items(&text, offset, manual)
            } else {
                paths
            }))
        })
    }
    fn is_completion_trigger(&self, _: usize, added: &str, _: &mut App) -> bool {
        self.automatic
            && added.chars().count() == 1
            && added.starts_with(|c: char| c.is_alphanumeric() || "_./~-".contains(c))
    }
}

pub(super) fn configure(
    editor: &mut EditorState,
    id: &str,
    defs: &[UserLanguage],
    prefs: Preferences,
    paged: bool,
    source: Option<&Path>,
) {
    let paged = paged || (prefs.limit_completion && prefs.restrict(editor.text().len()));
    pairs::install(editor, id, prefs, paged);
    let lsp = editor.lsp_mut();
    lsp.completion_provider = (!paged).then(|| {
        let mut provider = Local::new(id, defs, prefs);
        provider.directory = source.and_then(Path::parent).map(Path::to_owned);
        Rc::new(provider) as Rc<dyn CompletionProvider>
    });
    lsp.hover_provider = (!paged && (signatures::supported(id) || definitions::api(id).is_some()))
        .then(|| Rc::new(signatures::Provider(id.to_owned(), 0)) as Rc<dyn HoverProvider>);
}

impl Pad {
    pub(super) fn complete(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.comparing()
            || self.tabs.get(self.active).is_none_or(|tab| {
                tab.read_only || tab.file.as_ref().and_then(Source::page).is_some()
            })
        {
            return;
        }
        self.close_tools(w, cx);
        self.tabs[self.active]
            .editor
            .update(cx, |state, cx| state.show_completions(w, cx));
    }

    pub(super) fn cycle_signature(&mut self, step: i32, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.comparing() {
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let editor = &tab.editor;
        let id = editor.entity_id();
        let cursor = editor.read(cx).cursor();
        let current = self
            .settings
            .signature_index
            .filter(|(e, c, _)| *e == id && *c == cursor)
            .map_or(0, |(_, _, i)| i);
        let index = current.saturating_add(step);
        self.settings.signature_index = Some((id, cursor, index));
        editor.update(cx, |state, cx| {
            let Some(provider) = state.lsp_mut().hover_provider.take() else {
                return;
            };
            let lang = state.language_name().to_string();
            state.dismiss_hover_popover(cx);
            state.lsp_mut().hover_provider = Some(Rc::new(signatures::Provider(lang, index)));
            state.show_hover(w, cx);
            state.lsp_mut().hover_provider = Some(provider);
        });
    }

    pub(super) fn signature_hint(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.settings.signature_index = None;
        if !self.panes.comparing()
            && let Some(tab) = self.tabs.get(self.active)
        {
            tab.editor.update(cx, |state, cx| {
                state.dismiss_hover_popover(cx);
                state.show_hover(w, cx)
            });
        }
    }

    pub(super) fn refresh_signature(
        &mut self,
        editor: &Entity<EditorState>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.signature_index = None;
        if self.settings.prefs.auto_complete
            && !self.panes.comparing()
            && self
                .tabs
                .get(self.active)
                .is_some_and(|tab| tab.editor == *editor && !tab.read_only)
            && editor.read(cx).lsp().hover_provider.is_some()
            && editor.focus_handle(cx).is_focused(w)
        {
            editor.update(cx, |state, cx| {
                if state.selected_range().is_empty() && !state.completion_menu_state().open {
                    state.show_hover(w, cx);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CompletionTextEdit, Local, Preferences, Rope, RopeExt, UserLanguage};
    #[test]
    fn unicode_range_prefix_and_duplicate_words() {
        let text = Rope::from("İstanbul İstanbul\n🦀 İzmir İstzz");
        let p = Local::new("text", &[], Preferences::default());
        let items = p.items(&text, text.len() - 2, false);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "İstanbul");
        let Some(CompletionTextEdit::Edit(edit)) = &items[0].text_edit else {
            panic!()
        };
        let r =
            text.position_to_offset(&edit.range.start)..text.position_to_offset(&edit.range.end);
        assert_eq!(text.slice(r).to_string(), "İstzz");
    }
    #[test]
    fn completion_sources_are_independent() {
        let text = Rope::from("matrix mat");
        for (keywords, words, expected) in [(true, false, "match"), (false, true, "matrix")] {
            let p = Local::new(
                "rust",
                &[],
                Preferences {
                    completion_keywords: keywords,
                    completion_words: words,
                    ..Default::default()
                },
            );
            let hits = p.items(&text, text.len(), false);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].label, expected);
        }
    }
    #[test]
    fn settings_manual_keywords_and_custom() {
        let mut p = Local::new("rust", &[], Preferences::default());
        assert!(p.items(&Rope::from("ma"), 2, false).is_empty());
        assert_eq!(p.items(&Rope::from("mat"), 3, false)[0].label, "match");
        p.automatic = false;
        assert!(p.items(&Rope::from("mat"), 3, false).is_empty());
        assert_eq!(p.items(&Rope::from("mat"), 3, true)[0].label, "match");
        let custom = UserLanguage {
            name: "Demo".into(),
            keywords: "Define".into(),
            ..Default::default()
        };
        let p = Local::new("udl:Demo", &[custom], Preferences::default());
        assert_eq!(p.items(&Rope::from("def"), 3, false)[0].label, "Define");
    }
}
