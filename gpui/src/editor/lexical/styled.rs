//! Resolve style overrides during painting without reparsing, replacing the
//! original theme or disturbing the engine's incremental edit and folding path.
use super::super::settings::styles::applied;
use super::*;
use gpui_kit::{FontStyle, FontWeight, UnderlineStyle, px, rgb};
use rspad::recovery::styles::Palette;

pub(super) fn wrap(factory: InputHighlighterFactory) -> InputHighlighterFactory {
    Rc::new(move |id| {
        let engine = factory(id)?;
        Some(Box::new(StyledEngine {
            engine,
            id: id.to_owned(),
        }))
    })
}

struct Resolver<'a> {
    theme: &'a dyn HighlightStyleResolver,
    palette: &'a Palette,
    language: &'a str,
}

impl HighlightStyleResolver for Resolver<'_> {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        let base = self.theme.style(name);
        let class = match name.split('.').next().unwrap_or(name) {
            "constructor" | "method" => "function",
            "field" => "property",
            "boolean" => "constant",
            "float" => "number",
            "character" => "string",
            "include" | "conditional" | "repeat" | "exception" => "keyword",
            "string" if name == "string.regex" => "regex",
            value => value,
        };
        let custom = self.palette.effective(self.language, class);
        if custom == Default::default() {
            return base;
        }
        let mut style = base.unwrap_or_default();
        if let Some(color) = custom.foreground {
            style.color = Some(rgb(color).into());
        }
        if let Some(color) = custom.background {
            style.background_color = Some(rgb(color).into());
        }
        if let Some(flags) = custom.font {
            style.font_weight = Some(if flags & 1 != 0 {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            });
            style.font_style = Some(if flags & 2 != 0 {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            });
            style.strikethrough = (flags & 8 != 0).then_some(gpui_kit::StrikethroughStyle {
                thickness: px(1.),
                ..Default::default()
            });
            style.underline = (flags & 4 != 0).then_some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            });
        }
        Some(style)
    }
}

struct StyledEngine {
    engine: Box<dyn InputHighlighter>,
    id: String,
}
impl InputHighlighter for StyledEngine {
    fn language(&self) -> SharedString {
        self.engine.language()
    }
    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        w: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.engine.update(edit, text, folding, w, cx)
    }
    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        folding: bool,
        w: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.engine.update_batch(edits, folding, w, cx)
    }
    fn styles(
        &self,
        range: &Range<usize>,
        theme: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let palette = applied();
        if palette.is_empty() {
            return self.engine.styles(range, theme);
        }
        self.engine.styles(
            range,
            &Resolver {
                theme,
                palette: &palette,
                language: &self.id,
            },
        )
    }
    fn nrr_finish(&self) {
        self.engine.nrr_finish()
    }
    fn fold_ranges(&self, text: &Rope) -> Vec<FoldRange> {
        self.engine.fold_ranges(text)
    }
    fn fold_ranges_for_edit(&self, range: Range<usize>, text: &Rope) -> Vec<FoldRange> {
        self.engine.fold_ranges_for_edit(range, text)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rspad::recovery::styles::TokenStyle;
    struct Blank;
    impl HighlightStyleResolver for Blank {
        fn style(&self, _: &str) -> Option<HighlightStyle> {
            None
        }
    }

    #[test]
    fn overrides_follow_language_and_token_family() {
        let mut palette = Palette::default();
        palette.set(
            "rust",
            "function",
            TokenStyle {
                foreground: Some(0x001122),
                background: Some(0x334455),
                font: Some(15),
            },
        );
        let mut resolver = Resolver {
            theme: &Blank,
            palette: &palette,
            language: "rust",
        };
        assert_eq!(resolver.style("number"), None);
        let style = resolver.style("function.method").unwrap();
        assert_eq!(style.color, Some(rgb(0x001122).into()));
        assert_eq!(style.background_color, Some(rgb(0x334455).into()));
        assert_eq!(style.font_weight, Some(FontWeight::BOLD));
        assert_eq!(style.font_style, Some(FontStyle::Italic));
        assert!(style.underline.is_some());
        assert!(style.strikethrough.is_some());
        resolver.language = "cpp";
        assert_eq!(resolver.style("function.method"), None);
    }
}
