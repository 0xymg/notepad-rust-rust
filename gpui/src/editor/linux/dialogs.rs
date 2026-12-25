//! Message boxes and questions. A Linux desktop has no system dialogs for them.
use super::*;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
};
use std::cell::RefCell;

thread_local! {
    // The field of the question that `ask` is about to open.
    static FIELD: RefCell<Option<Field>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct Field {
    label: SharedString,
    text: Entity<InputState>,
}

struct MessageBox {
    title: SharedString,
    detail: Option<SharedString>,
    answers: Vec<(SharedString, FocusHandle)>,
    cancel: Option<usize>,
    // Has the colour of the theme and answers to Enter.
    preferred: usize,
    field: Option<Field>,
    // The part that has the focus first, and everything.
    focus: FocusHandle,
    all: FocusHandle,
    // What the editor wanted to focus in the meantime, such as a file from the desktop.
    later: Option<FocusHandle>,
}

impl EventEmitter<PromptResponse> for MessageBox {}
impl Focusable for MessageBox {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The answers from left to right, as Linux desktops order them.
fn order(count: usize, cancel: Option<usize>) -> Vec<usize> {
    let others = (0..count).rev().filter(|i| Some(*i) != cancel);
    cancel.into_iter().chain(others).collect()
}

/// Draw `Window::prompt` like the rest of the editor.
pub(super) fn message_boxes(cx: &mut App) {
    cx.set_prompt_builder(|level, title, detail, answers, handle, w, cx| {
        let cancel = [i18n::labels(false), i18n::labels(true)].map(|tr| tr("Cancel"));
        let cancel = answers
            .iter()
            .position(|a| a.is_cancel() || cancel.contains(&a.label().as_ref()));
        // The first answer is the safe one when another would lose something.
        let preferred = match cancel {
            Some(0) if !matches!(level, PromptLevel::Info) => 0,
            _ => (0..answers.len())
                .find(|i| Some(*i) != cancel)
                .unwrap_or_default(),
        };
        let field = FIELD.take();
        let title = SharedString::from(title.to_owned());
        let detail = detail.map(|text| SharedString::from(text.to_owned()));
        let view = cx.new(|cx| {
            let answers: Vec<_> = answers
                .iter()
                .map(|answer| (answer.label().clone(), cx.focus_handle()))
                .collect();
            let focus = match &field {
                Some(field) => field.text.focus_handle(cx),
                None => answers[preferred].1.clone(),
            };
            if let Some(field) = &field {
                cx.subscribe_in(
                    &field.text,
                    w,
                    move |this: &mut MessageBox, _, event, w, cx| {
                        if matches!(event, InputEvent::PressEnter { .. }) {
                            this.answer(preferred, w, cx);
                        }
                    },
                )
                .detach();
            }
            MessageBox {
                title,
                detail,
                answers,
                cancel,
                preferred,
                field,
                focus,
                all: cx.focus_handle(),
                later: None,
            }
        });
        handle.with_view(view, w, cx)
    });
}

impl MessageBox {
    fn answer(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PromptResponse(index));
        if let Some(focus) = self.later.take() {
            // The window first returns the focus to where it was before the message.
            w.defer(cx, move |w, cx| w.focus(&focus, cx));
        }
    }

    // Keys belong to the message until it has an answer. A menu that closes gives the focus back
    // to the text, and a file from the desktop takes it.
    fn hold(&self, w: &Window, cx: &mut Context<Self>) {
        if self.all.contains_focused(w, cx) {
            return;
        }
        let this = cx.weak_entity();
        // Only then the window knows where this frame has the focused part.
        w.on_next_frame(move |w, cx| {
            let _ = this.update(cx, |this, cx| {
                if !this.all.contains_focused(w, cx) {
                    this.later = w.focused(cx);
                    w.focus(&this.focus, cx);
                }
            });
        });
    }

    fn stops(&self, cx: &App) -> Vec<FocusHandle> {
        let field = self.field.iter().map(|field| field.text.focus_handle(cx));
        let answers = order(self.answers.len(), self.cancel);
        field
            .chain(answers.into_iter().map(|i| self.answers[i].1.clone()))
            .collect()
    }

    fn step(&self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let stops = self.stops(cx);
        let at = stops.iter().position(|stop| stop.is_focused(w));
        let next = match at {
            Some(at) if back => (at + stops.len() - 1) % stops.len(),
            Some(at) => (at + 1) % stops.len(),
            None => 0,
        };
        w.focus(&stops[next], cx);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let typing = self
            .field
            .as_ref()
            .is_some_and(|field| field.text.focus_handle(cx).is_focused(w));
        match event.keystroke.key.as_str() {
            "escape" => {
                // A box with one answer has nothing else to say.
                let only = (self.answers.len() == 1).then_some(0);
                if let Some(answer) = self.cancel.or(only) {
                    self.answer(answer, w, cx);
                }
            }
            "tab" => self.step(event.keystroke.modifiers.shift, w, cx),
            "left" | "up" if !typing => self.step(true, w, cx),
            "right" | "down" if !typing => self.step(false, w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for MessageBox {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hold(w, cx);
        let theme = cx.theme();
        let (bg, ink, muted, line) = (
            theme.popover,
            theme.popover_foreground,
            theme.muted_foreground,
            theme.border,
        );
        let size = chrome::viewport(w);
        let buttons = order(self.answers.len(), self.cancel)
            .into_iter()
            .map(|index| {
                let (label, focus) = &self.answers[index];
                Button::new(("answer", index))
                    .label(label.clone())
                    .track_focus(focus)
                    .when(index == self.preferred, |button| button.primary())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.answer(index, w, cx);
                        cx.stop_propagation();
                    }))
            })
            .collect::<Vec<_>>();
        let card = div()
            .id("message-box")
            .role(Role::AlertDialog)
            .aria_label(self.title.clone())
            .occlude()
            .flex()
            .flex_col()
            .gap_3()
            .w((size.width - px(32.)).min(px(420.)))
            .max_h(size.height - px(32.))
            .p_4()
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(line)
            .bg(bg)
            .text_color(ink)
            .text_size(px(13.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .children(self.detail.clone().map(|detail| {
                div()
                    .id("message-detail")
                    .min_h_0()
                    .overflow_y_scroll()
                    .text_color(muted)
                    .child(detail)
            }))
            .children(self.field.as_ref().map(|field| {
                div()
                    .flex_shrink_0()
                    .child(Input::new(&field.text).aria_label(field.label.clone()))
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_shrink_0()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .children(buttons),
            );
        // The shadow around the window keeps its colour.
        let shadow = gpui_kit::component::window_paddings(w);
        div()
            .size_full()
            .occlude()
            .pt(shadow.top)
            .pr(shadow.right)
            .pb(shadow.bottom)
            .pl(shadow.left)
            .track_focus(&self.all)
            .capture_key_down(cx.listener(Self::key))
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x00000040))
                    .child(card),
            )
    }
}

/// One line of text from the user, or none when they change their mind.
pub(super) struct Question<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    pub label: &'a str,
    pub value: &'a str,
    pub selected: std::ops::Range<usize>,
    pub confirm: &'a str,
    pub cancel: &'a str,
}

pub(super) fn ask(
    question: Question,
    w: &mut Window,
    cx: &mut App,
) -> async_channel::Receiver<Option<String>> {
    let (sender, receiver) = async_channel::bounded(1);
    let text = cx.new(|cx| InputState::new(w, cx).default_value(question.value.to_owned()));
    text.update(cx, |text, cx| {
        text.set_selected_range(question.selected, cx);
    });
    let label = question.label.to_owned().into();
    FIELD.set(Some(Field {
        label,
        text: text.clone(),
    }));
    let answer = w.prompt(
        PromptLevel::Info,
        question.title,
        Some(question.detail),
        &[
            PromptButton::ok(question.confirm.to_owned()),
            PromptButton::cancel(question.cancel.to_owned()),
        ],
        cx,
    );
    cx.spawn(async move |cx| {
        let confirmed = matches!(answer.await, Ok(0));
        let value = cx.update(|cx| text.read(cx).value().to_string());
        let _ = sender.send(confirmed.then_some(value)).await;
    })
    .detach();
    receiver
}

/// A new name for the file, without its folder.
pub(in crate::editor) fn rename(
    name: &str,
    turkish: bool,
    w: &mut Window,
    cx: &mut App,
) -> async_channel::Receiver<Option<String>> {
    let tr = i18n::labels(turkish);
    let stem = std::path::Path::new(name).file_stem();
    ask(
        Question {
            title: tr("Rename File"),
            detail: tr("The file stays in its current folder. Unsaved edits stay in this tab."),
            label: tr("New filename"),
            value: name,
            selected: 0..stem.map_or(name.len(), |stem| stem.len().min(name.len())),
            confirm: tr("Rename"),
            cancel: tr("Cancel"),
        },
        w,
        cx,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn answers_start_with_cancel_and_end_with_the_suggested_one() {
        assert_eq!(super::order(3, Some(0)), [0, 2, 1]);
        assert_eq!(super::order(2, Some(1)), [1, 0]);
        assert_eq!(super::order(1, None), [0]);
    }
}
