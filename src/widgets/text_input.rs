//! A one-line text field. Enough for URLs: typing, paste, arrows, Home/End, Backspace,
//! Delete, Enter. No selection and no IME composition yet.

use gpui::{
    Context, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, SharedString, Window, div,
    prelude::*, px,
};

use crate::theme;
use crate::widgets::icon::{Icon, icon};
use crate::widgets::text_buffer::TextBuffer;

/// What the field tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    /// The text changed; carries the new text.
    Changed(String),
    /// Enter was pressed.
    Submit,
}

/// The text field entity.
pub struct TextInput {
    focus: FocusHandle,
    buffer: TextBuffer,
    placeholder: SharedString,
    /// Drawn without its own box: the owner draws the frame (the top bar's search pill).
    bare: bool,
    /// Text in the monospace font (manifest URLs).
    mono: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    /// An empty field that shows `placeholder` until something is typed.
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            buffer: TextBuffer::default(),
            placeholder: placeholder.into(),
            bare: false,
            mono: false,
        }
    }

    /// Draws the field without its own box, for owners that draw the frame.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Draws the text in the monospace font.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// The current text.
    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    /// The handle to focus this field from outside, e.g. when its screen opens.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Empties the field and reports it, like typing it away (the × button).
    fn clear_by_user(&mut self, cx: &mut Context<Self>) {
        if self.buffer.is_empty() {
            return;
        }
        self.buffer = TextBuffer::default();
        cx.emit(InputEvent::Changed(String::new()));
        cx.notify();
    }

    /// Replaces the text without reporting a change; the cursor goes to the end.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let mut buffer = TextBuffer::default();
        buffer.insert(text);
        self.buffer = buffer;
        cx.notify();
    }

    /// Empties the field without reporting a change.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.buffer = TextBuffer::default();
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let command = keystroke.modifiers.platform || keystroke.modifiers.control;
        // Word steps: Option on macOS, Ctrl elsewhere.
        let word =
            keystroke.modifiers.alt || (keystroke.modifiers.control && !cfg!(target_os = "macos"));
        let line = keystroke.modifiers.platform;
        let changed = match keystroke.key.as_str() {
            "enter" => {
                cx.emit(InputEvent::Submit);
                cx.stop_propagation();
                return;
            }
            "escape" => {
                window.blur(cx);
                return;
            }
            "backspace" if line => self.buffer.delete_to_start(),
            "backspace" if word => self.buffer.delete_word_back(),
            "backspace" => self.buffer.backspace(),
            "delete" => self.buffer.delete(),
            "left" if line => {
                self.buffer.home();
                false
            }
            "right" if line => {
                self.buffer.end();
                false
            }
            "left" if word => {
                self.buffer.word_left();
                false
            }
            "right" if word => {
                self.buffer.word_right();
                false
            }
            "left" => {
                self.buffer.left();
                false
            }
            "right" => {
                self.buffer.right();
                false
            }
            "home" | "up" => {
                self.buffer.home();
                false
            }
            "end" | "down" => {
                self.buffer.end();
                false
            }
            "v" if command => {
                let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                pasted.is_some_and(|text| self.buffer.insert(&text))
            }
            // Other shortcuts (Cmd+Q, Cmd+W, …) are not ours.
            _ if command => return,
            _ => match &keystroke.key_char {
                Some(text) => self.buffer.insert(text),
                None => return,
            },
        };
        if changed {
            cx.emit(InputEvent::Changed(self.buffer.text().to_owned()));
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let (before, after) = self.buffer.split();
        let content = if self.buffer.is_empty() && !focused {
            div()
                .text_color(theme::muted())
                .child(self.placeholder.clone())
        } else {
            div()
                .flex()
                .items_center()
                .child(before.to_owned())
                .when(focused, |line| {
                    line.child(
                        div()
                            .w(px(2.))
                            .h(px(18.))
                            .rounded_full()
                            .bg(theme::accent()),
                    )
                })
                .child(after.to_owned())
        };
        let field = div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| this.focus.focus(window, cx)),
            )
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .cursor_text()
            .overflow_hidden()
            .whitespace_nowrap()
            .gap_2()
            .when(self.mono, |field| {
                field.font_family(theme::MONO).text_size(px(12.))
            })
            .when(!self.mono, |field| field.text_size(px(14.)));
        let field = if self.bare {
            field
        } else {
            field
                .h(px(40.))
                .px(px(14.))
                .rounded(px(8.))
                .bg(theme::surface())
                .border_1()
                .border_color(if focused {
                    theme::accent()
                } else {
                    theme::border_field()
                })
        };
        field
            .child(div().flex_1().min_w_0().overflow_hidden().child(content))
            .children((!self.buffer.is_empty()).then(|| {
                div()
                    .id("clear")
                    .flex_none()
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::raised()))
                    .child(icon(Icon::Close, 14., theme::muted()))
                    .on_click(cx.listener(|this, _event, _window, cx| this.clear_by_user(cx)))
            }))
    }
}
