//! Searches the diagnostics run, with the fields and buttons of the panel.
use super::*;

#[derive(Clone)]
pub(in crate::editor) struct Search {
    action: SearchAction,
    needle: String,
    replacement: String,
    regex: bool,
    backward: bool,
    /// The selected text or the message once it is done.
    pub(in crate::editor) expected: String,
}

impl Search {
    fn new(action: SearchAction, needle: &str, replacement: &str, expected: String) -> Self {
        Self {
            action,
            needle: needle.into(),
            replacement: replacement.into(),
            regex: false,
            backward: false,
            expected,
        }
    }

    pub(in crate::editor) fn next(needle: &str) -> Self {
        Self::new(SearchAction::Step, needle, "", needle.into())
    }

    pub(in crate::editor) fn count(needle: &str, count: usize) -> Self {
        let message = format!("Matches: {count}");
        Self::new(SearchAction::Count, needle, "", message)
    }

    pub(in crate::editor) fn all(needle: &str) -> Self {
        Self::new(SearchAction::Find, needle, "", "1 match".into())
    }

    pub(in crate::editor) fn replace_one(needle: &str, replacement: &str) -> Self {
        let message = "1 replacement".into();
        Self::new(SearchAction::ReplaceOne, needle, replacement, message)
    }

    pub(in crate::editor) fn replace_all(needle: &str, replacement: &str, count: usize) -> Self {
        let message = format!("{count} replacements");
        Self::new(SearchAction::Replace, needle, replacement, message)
    }

    pub(in crate::editor) fn regex(mut self) -> Self {
        self.regex = true;
        self
    }

    pub(in crate::editor) fn backward(mut self) -> Self {
        self.backward = true;
        self
    }
}

impl Pad {
    pub(in crate::editor) fn probe_search(
        &mut self,
        search: &Search,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.find.is_none() {
            self.show_find(TabKind::Replace, w, cx);
        }
        let panel = self.find.as_mut().expect("open the panel");
        panel.mode = if search.regex {
            Mode::Regex
        } else {
            Mode::Literal
        };
        for (field, value) in [
            (&panel.needle, &search.needle),
            (&panel.replacement, &search.replacement),
        ] {
            field.update(cx, |field, cx| field.set_value(value.clone(), w, cx));
        }
        self.search_directed(search.action, Some(search.backward), w, cx);
    }

    /// The outcome of the last search, once there is one.
    pub(in crate::editor) fn probe_message(&self) -> Option<&str> {
        let panel = self.find.as_ref()?;
        panel.job.is_none().then_some(panel.message.as_str())
    }
}
