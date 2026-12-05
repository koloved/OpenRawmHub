//! Non-overlapping dropdown selector widget and overlay for `iced` + `tiny-skia`.
//!
//! Avoids the upstream `iced_tiny_skia` `Text::Cached` clipping bug inside
//! scrolled `pick_list` overlays by using row-aligned discrete scrolling, a 4 px
//! separation from the trigger button, opaque card surfaces, and per-row clip
//! rectangles.

use std::fmt::Display;

use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::text::{self, Renderer as _, Text};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget};
use iced::keyboard;
use iced::{
    Border, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle, Size, Theme, Vector,
    border,
};

use super::style::Tokens;

const MENU_GAP: f32 = 2.0;
const MENU_PAD_V: f32 = 4.0;
const MENU_MAX_H: f32 = 256.0;

/// Non-overlapping dropdown selector backed by a custom row-clipped overlay.
pub struct Dropdown<'a, T, Message> {
    tokens: Tokens,
    options: Vec<T>,
    selected: Option<T>,
    placeholder: Option<String>,
    on_select: Box<dyn Fn(T) -> Message + 'a>,
    width: Length,
    text_size: f32,
    padding: Padding,
}

impl<'a, T, Message> Dropdown<'a, T, Message>
where
    T: Clone + PartialEq + Display + 'a,
    Message: Clone + 'a,
{
    /// Creates a new [`Dropdown`] with theme `tokens`, `options`, `selected`, and `on_select`.
    pub fn new(
        tokens: Tokens,
        options: Vec<T>,
        selected: Option<T>,
        on_select: impl Fn(T) -> Message + 'a,
    ) -> Self {
        Self {
            tokens,
            options,
            selected,
            placeholder: None,
            on_select: Box::new(on_select),
            width: Length::Shrink,
            text_size: 12.0,
            padding: Padding::from([5, 9]),
        }
    }

    /// Sets the dropdown trigger width.
    #[must_use]
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Sets the font size for trigger and menu rows.
    #[must_use]
    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    /// Sets placeholder text shown when no item is selected.
    #[must_use]
    pub fn placeholder(mut self, label: impl Into<String>) -> Self {
        self.placeholder = Some(label.into());
        self
    }
}

#[derive(Debug, Default)]
struct State {
    is_open: bool,
    hovered_option: Option<usize>,
    scroll_row: usize,
    is_trigger_hovered: bool,
}

impl<T, Message> Widget<Message, Theme, iced::Renderer> for Dropdown<'_, T, Message>
where
    T: Clone + PartialEq + Display,
    Message: Clone,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: Length::Shrink,
        }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let intrinsic_h = self.text_size * 1.35 + self.padding.y();
        let max_chars = self
            .options
            .iter()
            .map(|o| o.to_string().chars().count())
            .chain(self.placeholder.iter().map(|s| s.chars().count()))
            .max()
            .unwrap_or(8);
        let intrinsic_w = (max_chars as f32 * self.text_size * 0.58) + self.padding.x() + 20.0;
        let size = limits
            .width(self.width)
            .height(Length::Fixed(intrinsic_h))
            .resolve(
                self.width,
                Length::Fixed(intrinsic_h),
                Size::new(intrinsic_w, intrinsic_h),
            );
        layout::Node::new(size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let hovered_now = cursor.is_over(layout.bounds());
        if state.is_trigger_hovered != hovered_now {
            state.is_trigger_hovered = hovered_now;
            shell.request_redraw();
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if state.is_open {
                    state.is_open = false;
                    shell.capture_event();
                    shell.request_redraw();
                } else if hovered_now && !self.options.is_empty() {
                    let selected_idx = self
                        .selected
                        .as_ref()
                        .and_then(|sel| self.options.iter().position(|o| o == sel));
                    state.is_open = true;
                    state.hovered_option = selected_idx;
                    state.scroll_row = selected_idx.unwrap_or(0).saturating_sub(2);
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if state.is_open => {
                state.is_open = false;
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();

        let bg = if state.is_open || state.is_trigger_hovered {
            self.tokens.control_hover
        } else {
            self.tokens.control_bg
        };
        let border_color = if state.is_open {
            self.tokens.accent
        } else {
            self.tokens.border
        };

        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: border::Radius::from(7.0),
                },
                ..renderer::Quad::default()
            },
            bg,
        );

        let (label, label_color) = if let Some(selected) = &self.selected {
            (selected.to_string(), self.tokens.text)
        } else if let Some(ph) = &self.placeholder {
            (ph.clone(), self.tokens.text_muted)
        } else {
            (String::new(), self.tokens.text_muted)
        };

        let arrow_reserve = 18.0;
        let text_clip = Rectangle {
            x: bounds.x + self.padding.left,
            y: bounds.y,
            width: (bounds.width - self.padding.x() - arrow_reserve).max(4.0),
            height: bounds.height,
        };
        if let Some(clipped) = text_clip.intersection(viewport) {
            renderer.fill_text(
                Text {
                    content: label,
                    bounds: Size::new(text_clip.width, bounds.height),
                    size: Pixels(self.text_size),
                    line_height: text::LineHeight::default(),
                    font: Font::DEFAULT,
                    align_x: text::Alignment::Left,
                    align_y: iced::alignment::Vertical::Center,
                    shaping: text::Shaping::Auto,
                    wrapping: text::Wrapping::None,
                },
                Point::new(text_clip.x, bounds.center_y()),
                label_color,
                clipped,
            );
        }

        renderer.fill_text(
            Text {
                content: "▾".to_owned(),
                bounds: Size::new(arrow_reserve, bounds.height),
                size: Pixels(self.text_size),
                line_height: text::LineHeight::default(),
                font: Font::DEFAULT,
                align_x: text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                shaping: text::Shaping::Auto,
                wrapping: text::Wrapping::None,
            },
            Point::new(
                bounds.x + bounds.width - self.padding.right - arrow_reserve * 0.5,
                bounds.center_y(),
            ),
            self.tokens.text_muted,
            *viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'_>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        if !state.is_open || self.options.is_empty() {
            return None;
        }
        let bounds = layout.bounds();
        let selected_idx = self
            .selected
            .as_ref()
            .and_then(|sel| self.options.iter().position(|o| o == sel));
        Some(overlay::Element::new(Box::new(DropdownOverlay {
            position: layout.position() + translation,
            target_width: bounds.width.max(120.0),
            target_height: bounds.height,
            tokens: self.tokens,
            options: &self.options,
            selected_idx,
            text_size: self.text_size,
            state,
            on_select: &*self.on_select,
        })))
    }
}

impl<'a, T, Message> From<Dropdown<'a, T, Message>> for Element<'a, Message, Theme, iced::Renderer>
where
    T: Clone + PartialEq + Display + 'a,
    Message: Clone + 'a,
{
    fn from(dropdown: Dropdown<'a, T, Message>) -> Self {
        Self::new(dropdown)
    }
}

/// Convenience helper creating a styled [`Dropdown`].
pub fn dropdown<'a, T, Message>(
    tokens: Tokens,
    options: Vec<T>,
    selected: Option<T>,
    on_select: impl Fn(T) -> Message + 'a,
) -> Dropdown<'a, T, Message>
where
    T: Clone + PartialEq + Display + 'a,
    Message: Clone + 'a,
{
    Dropdown::new(tokens, options, selected, on_select)
}

struct DropdownOverlay<'a, T, Message> {
    position: Point,
    target_width: f32,
    target_height: f32,
    tokens: Tokens,
    options: &'a [T],
    selected_idx: Option<usize>,
    text_size: f32,
    state: &'a mut State,
    on_select: &'a (dyn Fn(T) -> Message + 'a),
}

impl<T, Message> DropdownOverlay<'_, T, Message> {
    fn row_height(&self) -> f32 {
        (self.text_size * 1.45 + 8.0).round()
    }

    fn visible_rows(&self, menu_bounds: Rectangle) -> usize {
        let inner_h = (menu_bounds.height - MENU_PAD_V * 2.0).max(self.row_height());
        ((inner_h / self.row_height()).floor() as usize)
            .max(1)
            .min(self.options.len())
    }

    fn max_scroll(&self, visible: usize) -> usize {
        self.options.len().saturating_sub(visible)
    }
}

impl<T, Message> iced::advanced::Overlay<Message, Theme, iced::Renderer>
    for DropdownOverlay<'_, T, Message>
where
    T: Clone + Display,
    Message: Clone,
{
    fn layout(&mut self, _renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let row_h = self.row_height();
        let space_below =
            (bounds.height - (self.position.y + self.target_height + MENU_GAP + 6.0)).max(0.0);
        let space_above = (self.position.y - MENU_GAP - 6.0).max(0.0);

        let open_below = space_below
            >= MENU_MAX_H.min(self.options.len() as f32 * row_h + MENU_PAD_V * 2.0)
            || space_below >= space_above;
        let max_avail = if open_below { space_below } else { space_above }.min(MENU_MAX_H);
        let visible_rows = (((max_avail - MENU_PAD_V * 2.0) / row_h).floor().max(1.0) as usize)
            .min(self.options.len());
        let menu_h = visible_rows as f32 * row_h + MENU_PAD_V * 2.0;

        let max_scroll = self.max_scroll(visible_rows);
        if self.state.scroll_row > max_scroll {
            self.state.scroll_row = max_scroll;
        }

        let x = self
            .position
            .x
            .min((bounds.width - self.target_width - 4.0).max(0.0));
        let y = if open_below {
            self.position.y + self.target_height + MENU_GAP
        } else {
            (self.position.y - menu_h - MENU_GAP).max(4.0)
        };

        layout::Node::new(Size::new(self.target_width, menu_h)).move_to(Point::new(x, y))
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        let row_h = self.row_height();
        let visible = self.visible_rows(bounds);
        let max_scroll = self.max_scroll(visible);

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    let rel_y = pos.y - (bounds.y + MENU_PAD_V);
                    let next = if rel_y >= 0.0 {
                        let slot = (rel_y / row_h) as usize;
                        if slot < visible {
                            let idx = self.state.scroll_row + slot;
                            (idx < self.options.len()).then_some(idx)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if self.state.hovered_option != next {
                        self.state.hovered_option = next;
                        shell.request_redraw();
                    }
                } else if self.state.hovered_option.is_some() {
                    self.state.hovered_option = None;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let step_y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / row_h,
                };
                if step_y < 0.0 {
                    self.state.scroll_row = (self.state.scroll_row + 1).min(max_scroll);
                } else if step_y > 0.0 {
                    self.state.scroll_row = self.state.scroll_row.saturating_sub(1);
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    let rel_y = pos.y - (bounds.y + MENU_PAD_V);
                    if rel_y >= 0.0 {
                        let slot = (rel_y / row_h) as usize;
                        let idx = self.state.scroll_row + slot;
                        if slot < visible
                            && let Some(option) = self.options.get(idx)
                        {
                            self.state.is_open = false;
                            shell.publish((self.on_select)(option.clone()));
                            shell.capture_event();
                            return;
                        }
                    }
                    shell.capture_event();
                } else {
                    self.state.is_open = false;
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        let row_h = self.row_height();
        let visible = self.visible_rows(bounds);
        let has_scroll = self.options.len() > visible;
        let scrollbar_w = if has_scroll { 6.0 } else { 0.0 };

        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: self.tokens.border,
                    width: 1.0,
                    radius: border::Radius::from(6.0),
                },
                ..renderer::Quad::default()
            },
            self.tokens.card_bg,
        );

        let start = self.state.scroll_row.min(self.max_scroll(visible));
        for slot in 0..visible {
            let idx = start + slot;
            let Some(option) = self.options.get(idx) else {
                break;
            };
            let row_bounds = Rectangle {
                x: bounds.x + 3.0,
                y: bounds.y + MENU_PAD_V + slot as f32 * row_h,
                width: (bounds.width - 6.0 - scrollbar_w).max(20.0),
                height: row_h,
            };

            let is_hovered = self.state.hovered_option == Some(idx);
            let is_selected = self.selected_idx == Some(idx);
            let text_color = if is_hovered {
                self.tokens.accent_text
            } else if is_selected {
                self.tokens.accent
            } else {
                self.tokens.text
            };

            if is_hovered || is_selected {
                let row_bg = if is_hovered {
                    self.tokens.accent
                } else {
                    self.tokens.control_bg
                };
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: row_bounds,
                        border: Border {
                            radius: border::Radius::from(4.0),
                            ..Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    row_bg,
                );
            }

            let text_clip = Rectangle {
                x: row_bounds.x + 6.0,
                y: row_bounds.y,
                width: (row_bounds.width - 12.0).max(4.0),
                height: row_bounds.height,
            };
            renderer.fill_text(
                Text {
                    content: option.to_string(),
                    bounds: Size::new(text_clip.width, row_bounds.height),
                    size: Pixels(self.text_size),
                    line_height: text::LineHeight::default(),
                    font: Font::DEFAULT,
                    align_x: text::Alignment::Left,
                    align_y: iced::alignment::Vertical::Center,
                    shaping: text::Shaping::Auto,
                    wrapping: text::Wrapping::None,
                },
                Point::new(text_clip.x, row_bounds.center_y()),
                text_color,
                text_clip,
            );
        }

        if has_scroll {
            let track_h = bounds.height - MENU_PAD_V * 2.0;
            let frac_vis = visible as f32 / self.options.len() as f32;
            let thumb_h = (track_h * frac_vis).max(16.0);
            let max_s = self.max_scroll(visible).max(1) as f32;
            let thumb_y = bounds.y + MENU_PAD_V + (start as f32 / max_s) * (track_h - thumb_h);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: bounds.x + bounds.width - 6.0,
                        y: thumb_y,
                        width: 3.0,
                        height: thumb_h,
                    },
                    border: Border {
                        radius: border::Radius::from(2.0),
                        ..Border::default()
                    },
                    ..renderer::Quad::default()
                },
                self.tokens.text_muted,
            );
        }
    }
}
