//! A one-line text field. Enough for URLs and search: typing, paste, arrows, Home/End,
//! Backspace, Delete, Enter, and selection with the mouse (drag, double click for a word,
//! triple click for all, Shift+click) or the keyboard (Shift+arrows, Cmd/Ctrl+A), with
//! copy and cut. No IME composition yet.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, TextRun, Window,
    canvas, div, font, prelude::*, px,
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
    /// A mouse drag is selecting.
    selecting: bool,
    /// Where the text was drawn last, to turn a mouse position into a text index.
    text_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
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
            selecting: false,
            text_bounds: Rc::new(Cell::new(None)),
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
        let shift = keystroke.modifiers.shift;
        // A cursor motion; with Shift it selects what it passes over.
        let motion = |buffer: &mut TextBuffer, step: fn(&mut TextBuffer)| {
            if shift {
                buffer.extend(step);
            } else {
                step(buffer);
            }
            false
        };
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
            "left" if line => motion(&mut self.buffer, TextBuffer::home),
            "right" if line => motion(&mut self.buffer, TextBuffer::end),
            "left" if word => motion(&mut self.buffer, TextBuffer::word_left),
            "right" if word => motion(&mut self.buffer, TextBuffer::word_right),
            "left" => motion(&mut self.buffer, TextBuffer::left),
            "right" => motion(&mut self.buffer, TextBuffer::right),
            "home" | "up" => motion(&mut self.buffer, TextBuffer::home),
            "end" | "down" => motion(&mut self.buffer, TextBuffer::end),
            "a" if command => {
                self.buffer.select_all();
                false
            }
            "c" if command => {
                if let Some(text) = self.buffer.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                }
                false
            }
            "x" if command => match self.buffer.selected_text() {
                Some(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                    self.buffer.delete_selection()
                }
                None => false,
            },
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

    /// The text index under a mouse position, from the text as it was drawn last.
    fn index_at(&self, position: Point<Pixels>, window: &Window) -> usize {
        let Some(bounds) = self.text_bounds.get() else {
            return self.buffer.text().len();
        };
        let text = self.buffer.text();
        if text.is_empty() || position.x <= bounds.left() {
            return 0;
        }
        let (family, size) = self.font();
        let run = TextRun {
            len: text.len(),
            font: font(family),
            ..TextRun::default()
        };
        let line = window.text_system().shape_line(
            SharedString::from(text.to_owned()),
            px(size),
            &[run],
            None,
        );
        line.closest_index_for_x(position.x - bounds.left())
    }

    /// The font family and size the text is drawn in.
    fn font(&self) -> (&'static str, f32) {
        if self.mono {
            (theme::MONO, 12.)
        } else {
            (theme::SANS, 14.)
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let index = self.index_at(event.position, window);
        match event.click_count {
            2 => self.buffer.select_word_at(index),
            3.. => self.buffer.select_all(),
            _ if event.modifiers.shift => self.buffer.select_to(index),
            _ => self.buffer.move_to(index),
        }
        self.selecting = true;
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        let index = self.index_at(event.position, window);
        self.buffer.select_to(index);
        cx.notify();
    }

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.selecting = false;
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let parts = self.buffer.parts();
        let caret = || {
            div()
                .w(px(2.))
                .h(px(18.))
                .flex_none()
                .rounded_full()
                .bg(theme::accent())
        };
        let content = if self.buffer.is_empty() && !focused {
            div()
                .text_color(theme::muted())
                .child(self.placeholder.clone())
        } else {
            div()
                .flex()
                .items_center()
                .child(parts.before.to_owned())
                .when(focused && !parts.cursor_at_end, |line| line.child(caret()))
                .when(!parts.selected.is_empty(), |line| {
                    line.child(
                        div()
                            .rounded(px(2.))
                            .bg(theme::selection())
                            .child(parts.selected.to_owned()),
                    )
                })
                .when(focused && parts.cursor_at_end, |line| line.child(caret()))
                .child(parts.after.to_owned())
        };
        let bounds = self.text_bounds.clone();
        // Remembers where the text is drawn, for clicks and drags.
        let measure = canvas(
            move |area, _window, _cx| bounds.set(Some(area)),
            |_area, (), _window, _cx| {},
        )
        .absolute()
        .size_full();
        let (_, size) = self.font();
        let field = div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .cursor_text()
            .overflow_hidden()
            .whitespace_nowrap()
            .gap_2()
            .text_size(px(size))
            .when(self.mono, |field| field.font_family(theme::MONO));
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
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(measure)
                    .child(content),
            )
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
