use super::*;
use gpui_kit::component::{
    IndexPath, Sizable,
    button::{Button, ButtonVariants},
    radio::{Radio, RadioGroup},
    select::{SearchableVec, Select, SelectState},
};
use input::{Input, InputState};
use lines::{ColumnPatch, ColumnTarget, column_bookmarks, column_patch, column_targets};

const MODE_NAMES: [&str; 2] = ["Text to Insert", "Number to Insert"];
const NUMBER_FIELDS: [&str; 3] = ["Initial number", "Increase by", "Repeat"];
const LEADING: [&str; 3] = ["None", "Zeros", "Spaces"];
const CASE: [&str; 2] = ["Upper Case A–F", "Lower Case a–f"];

type Choice = Entity<SelectState<SearchableVec<&'static str>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Decimal,
    Hexadecimal,
    Octal,
    Binary,
}

impl Base {
    const ALL: [Self; 4] = [Self::Decimal, Self::Hexadecimal, Self::Octal, Self::Binary];
    const LABELS: [&str; 4] = ["Dec", "Hex", "Oct", "Bin"];

    fn radix(self) -> u32 {
        match self {
            Self::Decimal => 10,
            Self::Hexadecimal => 16,
            Self::Octal => 8,
            Self::Binary => 2,
        }
    }

    fn parse(self, value: &str) -> Option<i64> {
        i64::from_str_radix(value.trim(), self.radix()).ok()
    }

    fn digits(self, number: u64, lowercase: bool) -> String {
        match self {
            Self::Decimal => number.to_string(),
            Self::Hexadecimal if lowercase => format!("{number:x}"),
            Self::Hexadecimal => format!("{number:X}"),
            Self::Octal => format!("{number:o}"),
            Self::Binary => format!("{number:b}"),
        }
    }

    fn format(self, number: i64, lowercase: bool) -> String {
        let digits = self.digits(number.unsigned_abs(), lowercase);
        if number < 0 {
            format!("-{digits}")
        } else {
            digits
        }
    }
}

#[derive(Clone, Copy)]
enum Leading {
    None,
    Zeros,
    Spaces,
}

struct Numbering {
    initial: i64,
    step: i64,
    repeat: usize,
    base: Base,
    leading: Leading,
    lowercase: bool,
}

impl Numbering {
    fn values(&self, count: usize) -> Result<Vec<String>, &'static str> {
        let value = |index: usize| {
            i128::from(self.initial) + i128::from(self.step) * (index / self.repeat) as i128
        };
        let last =
            i64::try_from(value(count - 1)).map_err(|_| "The number sequence is out of range.")?;
        let width = self
            .base
            .format(self.initial, self.lowercase)
            .len()
            .max(self.base.format(last, self.lowercase).len());
        Ok((0..count)
            .map(|index| {
                // The endpoints fit in i64 and every step falls between them.
                let number = value(index) as i64;
                let formatted = self.base.format(number, self.lowercase);
                match self.leading {
                    Leading::None => formatted,
                    Leading::Spaces => format!("{formatted:>width$}"),
                    Leading::Zeros => {
                        if let Some(digits) = formatted.strip_prefix('-') {
                            let digit_width = width - 1;
                            format!("-{digits:0>digit_width$}")
                        } else {
                            format!("{formatted:0>width$}")
                        }
                    }
                }
            })
            .collect())
    }
}

pub(super) struct Panel {
    editor: Entity<EditorState>,
    revision: u64,
    targets: Vec<ColumnTarget>,
    text: Entity<InputState>,
    numbers: [Entity<InputState>; 3],
    leading: Choice,
    case: Choice,
    numeric: bool,
    base: Base,
    message: &'static str,
    _input: Vec<Subscription>,
}

impl Panel {
    fn patch(&self, text: &input::Rope, cx: &App) -> Result<ColumnPatch, &'static str> {
        let count = self.targets.len();
        if !self.numeric {
            let value = self.text.read(cx).value();
            if value.is_empty() {
                return Err("Enter the text to insert.");
            }
            return column_patch(
                text,
                &self.targets,
                std::iter::repeat_n(value.as_ref(), count),
            );
        }
        let [initial, step, repeat] = self.numbers.each_ref().map(|field| field.read(cx).value());
        let read = |value: &str, default, error| {
            if value.trim().is_empty() {
                Ok(default)
            } else {
                self.base.parse(value).ok_or(error)
            }
        };
        let numbering = Numbering {
            initial: read(
                &initial,
                0,
                "Enter a valid initial number in the selected format.",
            )?,
            step: read(&step, 0, "Enter a valid increment in the selected format.")?,
            repeat: usize::try_from(read(
                &repeat,
                1,
                "Enter a valid repeat count in the selected format.",
            )?)
            .ok()
            .filter(|&repeat| repeat != 0)
            .ok_or("Repeat must be greater than zero.")?,
            base: self.base,
            leading: match self.leading.read(cx).selected_value().copied() {
                Some("Zeros") => Leading::Zeros,
                Some("Spaces") => Leading::Spaces,
                _ => Leading::None,
            },
            lowercase: self.case.read(cx).selected_value() == Some(&CASE[1]),
        };
        let values = numbering.values(count)?;
        column_patch(text, &self.targets, values.iter().map(String::as_str))
    }
}

impl Pad {
    pub(super) fn show_column(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let state = tab.editor.read(cx);
        if tab.file.as_ref().and_then(Source::page).is_some()
            || tab.read_only
            || !state.is_editable()
        {
            self.status = "Column Editor requires an editable document".into();
            cx.notify();
            return;
        }
        let targets = match column_targets(
            state.text(),
            state.selections(),
            self.settings.tab_size().tab_size,
        ) {
            Ok(targets) => targets,
            Err(message) => {
                self.status = message.into();
                cx.notify();
                return;
            }
        };
        let editor = tab.editor.clone();
        let revision = tab.revision;
        self.begin_dialog(w, cx);
        let text = cx.new(|cx| InputState::new(w, cx));
        let numbers =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(w, cx).default_value("1")));
        let mut choice = |values: &[&'static str]| {
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(values.to_vec()),
                    Some(IndexPath::new(0)),
                    w,
                    cx,
                )
            })
        };
        let leading = choice(&LEADING);
        let case = choice(&CASE);
        let input = std::iter::once(&text)
            .chain(&numbers)
            .map(|field| {
                cx.subscribe_in(field, w, |pad, _, event: &InputEvent, w, cx| match event {
                    InputEvent::PressEnter { .. } => pad.apply_column(w, cx),
                    InputEvent::Change => {
                        if let Some(panel) = &mut pad.column {
                            panel.message = "";
                            cx.notify();
                        }
                    }
                    _ => {}
                })
            })
            .collect();
        text.focus_handle(cx).focus(w, cx);
        self.column = Some(Panel {
            editor,
            revision,
            targets,
            text,
            numbers,
            leading,
            case,
            numeric: false,
            base: Base::Decimal,
            message: "",
            _input: input,
        });
        cx.notify();
    }

    fn column_mode(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.column {
            panel.numeric = index == 1;
            panel.message = "";
            let field = if panel.numeric {
                &panel.numbers[0]
            } else {
                &panel.text
            };
            field.focus_handle(cx).focus(w, cx);
            cx.notify();
        }
    }

    fn column_base(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.column {
            let base = Base::ALL[index];
            if base != panel.base {
                let lowercase = panel.case.read(cx).selected_value() == Some(&CASE[1]);
                for field in &panel.numbers {
                    if let Some(number) = panel.base.parse(&field.read(cx).value()) {
                        field.update(cx, |state, cx| {
                            state.set_value(base.format(number, lowercase), w, cx)
                        });
                    }
                }
                panel.base = base;
                panel.message = "";
                cx.notify();
            }
        }
    }

    fn apply_column(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(panel), Some(tab)) = (self.column.as_mut(), self.tabs.get(self.active)) else {
            return;
        };
        let state = tab.editor.read(cx);
        if tab.editor != panel.editor
            || tab.revision != panel.revision
            || tab.read_only
            || !state.is_editable()
        {
            panel.message = "The document changed. Reopen Column Editor to update its selection.";
            cx.notify();
            return;
        }
        let patch = match panel.patch(state.text(), cx) {
            Ok(patch) => patch,
            Err(message) => {
                panel.message = message;
                cx.notify();
                return;
            }
        };
        let count = panel.targets.len();
        if !state
            .text()
            .slice(patch.range.clone())
            .bytes()
            .eq(patch.replacement.bytes())
        {
            let marks = column_bookmarks(state.text(), &panel.targets, tab.marked_rows(cx));
            tab.editor.update(cx, |state, cx| {
                state.set_selected_range(patch.range, cx);
                state.replace(patch.replacement, w, cx);
            });
            tab.set_marks(&marks, cx);
            self.schedule(cx);
        }
        self.close_tools(w, cx);
        self.status = if count == 1 {
            "Column edited at 1 position".into()
        } else {
            format!("Column edited at {count} positions")
        };
    }

    pub(super) fn column_dialog(
        &mut self,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.column.as_ref()?;
        let chrome::Colors { line, muted, .. } = chrome::Colors::current(cx);
        let tr = i18n::labels(self.settings.prefs.turkish);
        let numeric = panel.numeric;
        let row = || div().flex().items_center().gap_3();
        let label = |text| div().w(px(107.)).flex_shrink_0().child(tr(text));
        let mode = |index: usize| {
            Radio::new(("column-mode", index))
                .label(tr(MODE_NAMES[index]))
                .small()
                .checked(numeric == (index == 1))
                .on_change(cx.listener(move |pad, _, w, cx| pad.column_mode(index, w, cx)))
        };
        let modes = (mode(0), mode(1));
        let choice = |field: &Choice, name| {
            Select::new(field)
                .accessibility_label(name)
                .small()
                .disabled(!numeric)
                .w(px(134.))
        };
        let format = RadioGroup::horizontal("column-base")
            .selected_index(Base::ALL.iter().position(|&base| base == panel.base))
            .disabled(!numeric)
            .children(Base::LABELS.map(|name| Radio::new(name).label(name).small()))
            .on_change(cx.listener(|pad, &index, w, cx| pad.column_base(index, w, cx)));
        let numbers = div()
            .flex()
            .flex_col()
            .gap_2()
            .pl_5()
            .children(
                NUMBER_FIELDS
                    .into_iter()
                    .zip(&panel.numbers)
                    .map(|(name, field)| {
                        row().child(label(name)).child(
                            Input::new(field)
                                .aria_label(name)
                                .small()
                                .disabled(!numeric)
                                .w(px(134.)),
                        )
                    }),
            )
            .child(
                row()
                    .child(label("Leading"))
                    .child(choice(&panel.leading, "Leading")),
            )
            .child(
                div()
                    .mt_1()
                    .px_2()
                    .pb_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(line))
                    .child(div().py_1().child(tr("Format")))
                    .child(format)
                    .child(
                        row().mt_2().child(label("Hex case")).child(
                            Select::new(&panel.case)
                                .accessibility_label("Hexadecimal letter case")
                                .small()
                                .disabled(!numeric || panel.base != Base::Hexadecimal)
                                .w(px(155.)),
                        ),
                    ),
            );
        let footer =
            row()
                .pt_2()
                .justify_end()
                .child(div().mr_auto().text_color(rgb(muted)).child(
                    if self.settings.prefs.turkish {
                        format!("{} konum", panel.targets.len())
                    } else if panel.targets.len() == 1 {
                        "1 position".to_owned()
                    } else {
                        format!("{} positions", panel.targets.len())
                    },
                ))
                .child(
                    Button::new("column-cancel")
                        .label(tr("Cancel"))
                        .small()
                        .on_click(cx.listener(|pad, _, w, cx| pad.close_tools(w, cx))),
                )
                .child(
                    Button::new("column-ok")
                        .label(tr("OK"))
                        .primary()
                        .small()
                        .min_w(px(62.))
                        .on_click(cx.listener(|pad, _, w, cx| pad.apply_column(w, cx))),
                );
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .text_size(px(13.))
            .child(modes.0)
            .child(
                div().pl_5().child(
                    Input::new(&panel.text)
                        .aria_label(MODE_NAMES[0])
                        .small()
                        .disabled(numeric),
                ),
            )
            .child(div().mt_2().child(modes.1))
            .child(numbers)
            .when(!panel.message.is_empty(), |body| {
                body.child(div().pt_1().text_color(rgb(muted)).child(panel.message))
            })
            .child(footer);
        Some(self.tool_card("Column Editor", 388., body, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Base, Leading, Numbering};

    #[test]
    fn numbers_repeat_before_changing_and_pad_to_the_widest_value() {
        let mut numbering = Numbering {
            initial: 9,
            step: 1,
            repeat: 2,
            base: Base::Decimal,
            leading: Leading::Zeros,
            lowercase: false,
        };
        assert_eq!(numbering.values(5).unwrap(), ["09", "09", "10", "10", "11"]);
        numbering.leading = Leading::Spaces;
        assert_eq!(numbering.values(3).unwrap(), [" 9", " 9", "10"]);
        numbering.leading = Leading::None;
        assert_eq!(numbering.values(3).unwrap(), ["9", "9", "10"]);
    }

    #[test]
    fn every_base_parses_and_formats_with_the_same_radix() {
        for (base, formatted) in [
            (Base::Decimal, "15"),
            (Base::Hexadecimal, "F"),
            (Base::Octal, "17"),
            (Base::Binary, "1111"),
        ] {
            assert_eq!(base.format(15, false), formatted);
            assert_eq!(base.parse(formatted), Some(15));
        }
        assert_eq!(Base::Hexadecimal.format(15, true), "f");
        assert_eq!(Base::Binary.parse("2"), None);
    }

    #[test]
    fn sequences_allow_signed_steps_and_reject_overflow() {
        let mut numbering = Numbering {
            initial: 0,
            step: -6,
            repeat: 1,
            base: Base::Decimal,
            leading: Leading::Zeros,
            lowercase: false,
        };
        assert_eq!(numbering.values(3).unwrap(), ["000", "-06", "-12"]);
        numbering.initial = i64::MIN;
        assert!(numbering.values(2).is_err());
    }
}
