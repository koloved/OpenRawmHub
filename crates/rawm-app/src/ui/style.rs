//! Shared colours, cards, rounded pill toggles and segmented controls.

use std::time::Duration;

use iced::widget::{Space, button, column, container, row, rule, slider, text, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, border};
use rawm_profiles::Theme as ThemeChoice;
use rawm_protocol::color::Rgb;

/// Preset accent swatches offered in Settings.
pub const ACCENT_PRESETS: [(&str, Rgb); 6] = [
    ("Blue", Rgb::new(0x25, 0x63, 0xEB)),
    ("Sky", Rgb::new(0x1E, 0x90, 0xFF)),
    ("Emerald", Rgb::new(0x10, 0xB9, 0x81)),
    ("Violet", Rgb::new(0x8B, 0x5C, 0xF6)),
    ("Amber", Rgb::new(0xF5, 0x9E, 0x0B)),
    ("Rose", Rgb::new(0xEF, 0x44, 0x44)),
];

/// Derived surface and text tokens for the active theme.
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub is_dark: bool,
    pub window_bg: Color,
    pub sidebar_bg: Color,
    pub card_bg: Color,
    pub control_bg: Color,
    pub control_hover: Color,
    pub border: Color,
    pub divider: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl Tokens {
    #[must_use]
    pub fn from_choice(choice: ThemeChoice, system_dark: bool, accent: Color) -> Self {
        let is_dark = match choice {
            ThemeChoice::Dark => true,
            ThemeChoice::Light => false,
            ThemeChoice::System => system_dark,
        };
        let accent_soft = Color { a: 0.16, ..accent };
        if is_dark {
            Self {
                is_dark: true,
                window_bg: Color::from_rgb8(0x0E, 0x11, 0x17),
                sidebar_bg: Color::from_rgb8(0x13, 0x17, 0x20),
                card_bg: Color::from_rgb8(0x18, 0x1C, 0x26),
                control_bg: Color::from_rgb8(0x22, 0x28, 0x36),
                control_hover: Color::from_rgb8(0x2B, 0x33, 0x44),
                border: Color::from_rgb8(0x27, 0x2E, 0x3D),
                divider: Color::from_rgb8(0x23, 0x29, 0x37),
                text: Color::from_rgb8(0xED, 0xF0, 0xF7),
                text_muted: Color::from_rgb8(0x8D, 0x96, 0xA8),
                accent,
                accent_text: Color::WHITE,
                accent_soft,
                success: Color::from_rgb8(0x34, 0xD3, 0x99),
                warning: Color::from_rgb8(0xF5, 0x9E, 0x0B),
                danger: Color::from_rgb8(0xEF, 0x44, 0x44),
            }
        } else {
            Self {
                is_dark: false,
                window_bg: Color::from_rgb8(0xF3, 0xF5, 0xF9),
                sidebar_bg: Color::from_rgb8(0xE9, 0xED, 0xF4),
                card_bg: Color::WHITE,
                control_bg: Color::from_rgb8(0xEC, 0xEF, 0xF5),
                control_hover: Color::from_rgb8(0xDF, 0xE4, 0xEE),
                border: Color::from_rgb8(0xD8, 0xDF, 0xEB),
                divider: Color::from_rgb8(0xE6, 0xEA, 0xF2),
                text: Color::from_rgb8(0x14, 0x18, 0x21),
                text_muted: Color::from_rgb8(0x64, 0x6F, 0x82),
                accent,
                accent_text: Color::WHITE,
                accent_soft,
                success: Color::from_rgb8(0x05, 0x96, 0x69),
                warning: Color::from_rgb8(0xD9, 0x77, 0x06),
                danger: Color::from_rgb8(0xDC, 0x26, 0x26),
            }
        }
    }
}

/// Converts a 3-bit hardware DPI stage colour index into a visible swatch.
#[must_use]
pub fn stage_color(code: u8) -> Color {
    match code & 0x07 {
        1 => Color::from_rgb8(0x3B, 0x82, 0xF6), // Blue
        2 => Color::from_rgb8(0x22, 0xC5, 0x5E), // Green
        3 => Color::from_rgb8(0x06, 0xB6, 0xD4), // Cyan
        4 => Color::from_rgb8(0xEF, 0x44, 0x44), // Red
        5 => Color::from_rgb8(0xD9, 0x46, 0xEF), // Magenta
        6 => Color::from_rgb8(0xEA, 0xB3, 0x08), // Yellow
        7 => Color::from_rgb8(0xE5, 0xE7, 0xEB), // White
        _ => Color::from_rgb8(0x6B, 0x72, 0x80), // Neutral
    }
}

pub fn hspace<'a, M: 'a>() -> Element<'a, M> {
    Space::new().width(Length::Fill).into()
}

pub fn vspace<'a, M: 'a>() -> Element<'a, M> {
    Space::new().height(Length::Fill).into()
}

pub fn card_with<'a, M: 'a>(
    tokens: Tokens,
    padding: u16,
    header: Element<'a, M>,
    body: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(column![header, body.into()].spacing(8))
        .padding(padding)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.card_bg)),
            border: Border {
                color: tokens.border,
                width: 1.0,
                radius: border::Radius::from(10.0),
            },
            ..container::Style::default()
        })
        .into()
}

pub fn card<'a, M: 'a>(
    tokens: Tokens,
    title: &'a str,
    body: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let header = text(title).size(12).color(tokens.text_muted).into();
    card_with(tokens, 12, header, body)
}

pub fn compact_card<'a, M: 'a>(
    tokens: Tokens,
    title: &'a str,
    body: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let header = text(title).size(12).color(tokens.text_muted).into();
    card_with(tokens, 10, header, body)
}

pub fn divider<'a, M: 'a>(tokens: Tokens) -> Element<'a, M> {
    container(rule::horizontal(1))
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.divider)),
            ..container::Style::default()
        })
        .height(Length::Fixed(1.0))
        .width(Length::Fill)
        .into()
}

pub fn toggle_row<'a, M: Clone + 'a>(
    tokens: Tokens,
    label: &'a str,
    is_on: bool,
    message: M,
) -> Element<'a, M> {
    row![
        text(label).size(12).color(tokens.text),
        hspace(),
        pill_toggle(tokens, is_on, message),
    ]
    .align_y(Alignment::Center)
    .padding(Padding::from([3, 0]))
    .into()
}

pub fn pill_toggle<'a, M: Clone + 'a>(tokens: Tokens, is_on: bool, message: M) -> Element<'a, M> {
    let knob = container(text(""))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(|_| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: border::Radius::from(7.0),
            },
            ..container::Style::default()
        });
    let content: Element<'a, M> = if is_on {
        row![hspace(), knob].into()
    } else {
        row![knob, hspace()].into()
    };
    let track_color = if is_on {
        tokens.accent
    } else {
        tokens.control_bg
    };
    let track_border = if is_on { tokens.accent } else { tokens.border };
    button(
        container(content)
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(20.0))
            .padding(3)
            .style(move |_| container::Style {
                background: Some(Background::Color(track_color)),
                border: Border {
                    color: track_border,
                    width: 1.0,
                    radius: border::Radius::from(10.0),
                },
                ..container::Style::default()
            }),
    )
    .on_press(message)
    .padding(0)
    .style(|_, _| button::Style {
        background: None,
        ..button::Style::default()
    })
    .into()
}

pub fn neutral_button<'a, M: Clone + 'a>(
    tokens: Tokens,
    label: impl Into<String>,
    size: u32,
    padding: [u16; 2],
    on_press: Option<M>,
) -> Element<'a, M> {
    let mut btn = button(text(label.into()).size(size).wrapping(text::Wrapping::None))
        .padding(Padding::from(padding))
        .style(move |_, status| {
            let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                tokens.control_hover
            } else {
                tokens.control_bg
            };
            let text_color = if matches!(status, button::Status::Disabled) {
                tokens.text_muted
            } else {
                tokens.text
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color,
                border: Border {
                    color: tokens.border,
                    width: 1.0,
                    radius: border::Radius::from(7.0),
                },
                ..button::Style::default()
            }
        });
    if let Some(msg) = on_press {
        btn = btn.on_press(msg);
    }
    btn.into()
}

pub fn accent_button<'a, M: Clone + 'a>(
    tokens: Tokens,
    label: impl Into<String>,
    size: u32,
    padding: [u16; 2],
    message: M,
) -> Element<'a, M> {
    button(text(label.into()).size(size).wrapping(text::Wrapping::None))
        .on_press(message)
        .padding(Padding::from(padding))
        .style(move |_, status| {
            let bg = if matches!(status, button::Status::Hovered) {
                Color {
                    a: 0.9,
                    ..tokens.accent
                }
            } else {
                tokens.accent
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: tokens.accent_text,
                border: Border {
                    color: tokens.accent,
                    width: 1.0,
                    radius: border::Radius::from(7.0),
                },
                ..button::Style::default()
            }
        })
        .into()
}

pub fn segmented_button<'a, M: Clone + 'a>(
    tokens: Tokens,
    label: impl Into<String>,
    selected: bool,
    mono: bool,
    message: M,
) -> Element<'a, M> {
    let mut txt = text(label.into()).size(11).wrapping(text::Wrapping::None);
    if mono {
        txt = txt.font(Font::MONOSPACE);
    }
    button(container(txt).center_x(Length::Fill))
        .on_press(message)
        .width(Length::Fill)
        .padding(Padding::from([5, 6]))
        .style(move |_, status| {
            let bg = if selected {
                tokens.accent
            } else if matches!(status, button::Status::Hovered) {
                tokens.control_hover
            } else {
                tokens.control_bg
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: if selected {
                    tokens.accent_text
                } else {
                    tokens.text
                },
                border: Border {
                    color: if selected {
                        tokens.accent
                    } else {
                        tokens.border
                    },
                    width: 1.0,
                    radius: border::Radius::from(6.0),
                },
                ..button::Style::default()
            }
        })
        .into()
}

pub fn compact_toggle_button<'a, M: Clone + 'a>(
    tokens: Tokens,
    label: impl Into<String>,
    selected: bool,
    message: M,
) -> Element<'a, M> {
    button(text(label.into()).size(11).wrapping(text::Wrapping::None))
        .on_press(message)
        .width(Length::Shrink)
        .padding(Padding::from([5, 10]))
        .style(move |_, status| {
            let bg = if selected {
                tokens.accent
            } else if matches!(status, button::Status::Hovered) {
                tokens.control_hover
            } else {
                tokens.control_bg
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: if selected {
                    tokens.accent_text
                } else {
                    tokens.text
                },
                border: Border {
                    color: if selected {
                        tokens.accent
                    } else {
                        tokens.border
                    },
                    width: 1.0,
                    radius: border::Radius::from(6.0),
                },
                ..button::Style::default()
            }
        })
        .into()
}

pub fn sidebar_nav_button<'a, M: Clone + 'a>(
    tokens: Tokens,
    label: &'a str,
    selected: bool,
    message: M,
) -> Element<'a, M> {
    let bar = container(text(""))
        .width(Length::Fixed(3.0))
        .height(Length::Fixed(14.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(if selected {
                tokens.accent
            } else {
                Color::TRANSPARENT
            })),
            border: Border {
                radius: border::Radius::from(2.0),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let content = row![
        bar,
        text(label).size(13).color(if selected {
            tokens.text
        } else {
            tokens.text_muted
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    button(content)
        .on_press(message)
        .width(Length::Fill)
        .padding(Padding::from([7, 8]))
        .style(move |_, status| {
            let bg = if selected {
                Some(Background::Color(tokens.accent_soft))
            } else if matches!(status, button::Status::Hovered) {
                Some(Background::Color(tokens.control_bg))
            } else {
                None
            };
            button::Style {
                background: bg,
                text_color: if selected {
                    tokens.text
                } else {
                    tokens.text_muted
                },
                border: Border {
                    color: if selected {
                        Color {
                            a: 0.35,
                            ..tokens.accent
                        }
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: border::Radius::from(7.0),
                },
                ..button::Style::default()
            }
        })
        .into()
}

pub fn pill_badge<'a, M: 'a>(
    label: impl Into<String>,
    bg: Color,
    fg: Color,
    mono: bool,
) -> Element<'a, M> {
    let mut txt = text(label.into()).size(10).color(fg);
    if mono {
        txt = txt.font(Font::MONOSPACE);
    }
    container(txt)
        .padding(Padding::from([2, 6]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: border::Radius::from(99.0),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

pub fn with_tooltip<'a, M: 'a>(
    tokens: Tokens,
    content: impl Into<Element<'a, M>>,
    tip: &'a str,
) -> Element<'a, M> {
    let bubble = container(text(tip).size(11).color(tokens.text))
        .max_width(260.0)
        .padding(Padding::from([6, 9]))
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.card_bg)),
            border: Border {
                color: tokens.border,
                width: 1.0,
                radius: border::Radius::from(7.0),
            },
            ..container::Style::default()
        });
    tooltip(content, bubble, tooltip::Position::Top)
        .gap(6)
        .delay(Duration::from_millis(320))
        .into()
}

pub fn titlebar_button<'a, M: Clone + 'a>(
    tokens: Tokens,
    glyph: &'a str,
    danger: bool,
    on_press: M,
) -> iced::widget::Button<'a, M> {
    button(
        container(text(glyph).size(12))
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(30.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if hovered && danger {
            Color::from_rgb8(0xED, 0x42, 0x45)
        } else if hovered {
            tokens.control_hover
        } else {
            Color::TRANSPARENT
        };
        let fg = if hovered && danger {
            Color::WHITE
        } else if hovered {
            tokens.text
        } else {
            tokens.text_muted
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                radius: border::Radius::from(4.0),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
}

pub fn themed_slider<'a, T, M>(
    tokens: Tokens,
    range: std::ops::RangeInclusive<T>,
    value: T,
    on_change: impl Fn(T) -> M + 'a,
) -> iced::widget::Slider<'a, T, M>
where
    T: Copy + From<u8> + PartialOrd + 'a,
    f64: From<T>,
    M: Clone,
{
    slider(range, value, on_change).style(move |_, status| slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(tokens.accent),
                Background::Color(tokens.control_bg),
            ),
            width: 4.0,
            border: Border {
                radius: border::Radius::from(2.0),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 6.5 },
            background: Background::Color(if matches!(status, slider::Status::Dragged) {
                tokens.accent
            } else {
                Color::WHITE
            }),
            border_width: 1.5,
            border_color: tokens.accent,
        },
    })
}
