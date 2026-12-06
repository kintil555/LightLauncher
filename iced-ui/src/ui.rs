//! Shared widgets: backdrop, title bar and the full-width dock (variant 1).
use crate::theme::{alpha, mix, Look, MUTED, TEXT};
use crate::{App, Choice, Msg, Page, WinOp};
use iced::gradient::Linear;
use iced::widget::{
    button, canvas, column, container, mouse_area, pick_list, row, space, stack, svg, text,
};
use iced::{
    mouse, Alignment, Background, Border, Color, Element, Gradient, Length, Padding, Point, Radians, Rectangle, Shadow,
    Theme, Vector,
};
use iced_glass::widget::{container as glass_container, EdgeType};

const HOME: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path fill="#fff" d="M12 2.8 2 11.6h3V21h5.2v-5.6h3.6V21H19v-9.4h3z"/></svg>"##;
const SEARCH: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="10" cy="10" r="6.2" fill="none" stroke="#fff" stroke-width="2.2"/><path d="M14.8 14.8 21 21" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/></svg>"##;
const CUBE: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M12 2.5 3.5 7.2v9.6l8.5 4.7 8.5-4.7V7.2zM3.5 7.2 12 12l8.5-4.8M12 12v9.5" fill="none" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/></svg>"##;
const GEAR: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="3.4" fill="none" stroke="#fff" stroke-width="2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1" stroke="#fff" stroke-width="2" stroke-linecap="round"/></svg>"##;
const MIN: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M5 12h14" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/></svg>"##;
const MAX: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="5.5" y="5.5" width="13" height="13" rx="2" fill="none" stroke="#fff" stroke-width="1.8"/></svg>"##;
const CLOSE: &str = r##"<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M6 6l12 12M18 6 6 18" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/></svg>"##;

pub fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}

pub fn icon<'a>(src: &'static str, size: f32, color: Color) -> Element<'a, Msg> {
    svg(svg::Handle::from_memory(src.as_bytes()))
        .width(size)
        .height(size)
        .style(move |_: &Theme, _| svg::Style { color: Some(color) })
        .into()
}

pub fn bg_color(c: Color) -> Option<Background> {
    Some(Background::Color(c))
}

pub fn vgrad(a: Color, b: Color) -> Option<Background> {
    Some(Background::Gradient(Gradient::Linear(Linear::new(Radians(std::f32::consts::PI)).add_stop(0.0, a).add_stop(1.0, b))))
}

pub fn dgrad(a: Color, b: Color) -> Option<Background> {
    Some(Background::Gradient(Gradient::Linear(Linear::new(Radians(2.2)).add_stop(0.0, a).add_stop(1.0, b))))
}

fn gap<'a>(w: f32) -> Element<'a, Msg> {
    space().width(w).into()
}

// ---------- backdrop ----------

struct Blobs {
    accent: Color,
}

impl canvas::Program<Msg> for Blobs {
    type State = ();

    fn draw(&self, _s: &(), renderer: &iced::Renderer, _t: &Theme, bounds: Rectangle, _c: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let s = w.max(h);
        let blobs = [
            (0.18, 0.25, 0.42, alpha(self.accent, 0.55)),
            (0.82, 0.15, 0.36, Color::from_rgba8(150, 90, 255, 0.5)),
            (0.60, 0.95, 0.45, Color::from_rgba8(40, 150, 255, 0.45)),
        ];
        const STEPS: usize = 30;
        for (cx, cy, r, c) in blobs {
            for i in 0..STEPS {
                let t = i as f32 / STEPS as f32;
                f.fill(&canvas::Path::circle(Point::new(cx * w, cy * h), s * r * (1.0 - t)), alpha(c, c.a * 0.06));
            }
        }
        vec![f.into_geometry()]
    }
}

/// Window background. In glass mode it is a colourful scene; the glass panels blur whatever is drawn over it.
pub fn backdrop<'a>(look: Look) -> Element<'a, Msg> {
    let base = container(space()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
        background: if look.glass {
            dgrad(Color::from_rgb8(28, 24, 70), Color::from_rgb8(8, 24, 52))
        } else {
            bg_color(look.bg())
        },
        ..Default::default()
    });
    if look.glass {
        stack![base, canvas(Blobs { accent: look.accent() }).width(Length::Fill).height(Length::Fill)].into()
    } else {
        base.into()
    }
}

// ---------- glass / panel wrapper ----------

/// A panel: real backdrop-blur glass when enabled, flat fill otherwise.
pub fn panel<'a>(look: Look, content: Element<'a, Msg>, radius: f32, soft: bool) -> Element<'a, Msg> {
    if look.glass {
        glass_container(content)
            .glass_style(move |_| iced_glass::Style {
                blur_radius: 36.0,
                saturation: 1.15,
                lightness: -0.6,
                edge_radius: radius,
                edge_height: 60.0,
                refractive_index: 1.35,
                chromatic_aberration: 0.04,
                rim_width: 1.2,
                edge_type: if soft { EdgeType::SoftEdge } else { EdgeType::GlassEdge },
                ..Default::default()
            })
            .style(move |_| container::Style {
                background: bg_color(Color::from_rgba8(14, 18, 40, 0.30)),
                border: Border { radius: radius.into(), ..Default::default() },
                ..Default::default()
            })
            .into()
    } else {
        container(content)
            .style(move |_| container::Style {
                background: bg_color(look.panel()),
                border: Border { radius: radius.into(), ..Default::default() },
                ..Default::default()
            })
            .into()
    }
}

// ---------- title bar ----------

fn win_btn<'a>(src: &'static str, op: WinOp, look: Look) -> Element<'a, Msg> {
    button(container(icon(src, 16.0, TEXT)).center(Length::Fill))
        .width(46)
        .height(40)
        .padding(0)
        .on_press(Msg::Win(op))
        .style(move |_, st| button::Style {
            background: match st {
                button::Status::Hovered | button::Status::Pressed => bg_color(if matches!(op, WinOp::Close) {
                    Color::from_rgb8(232, 17, 35)
                } else {
                    look.card_hover()
                }),
                _ => None,
            },
            text_color: TEXT,
            ..Default::default()
        })
        .into()
}

fn chip<'a>(look: Look, label: String, on_press: Option<Msg>) -> Element<'a, Msg> {
    let b = button(text(label).size(13).color(TEXT)).padding([6.0, 12.0]).style(move |_, st| button::Style {
        background: bg_color(if matches!(st, button::Status::Hovered) { look.card_hover() } else { look.card() }),
        text_color: TEXT,
        border: Border { color: look.card_hover(), width: 1.0, radius: 12.0.into() },
        ..Default::default()
    });
    match on_press {
        Some(m) => b.on_press(m).into(),
        None => b.into(),
    }
}

pub fn titlebar<'a>(app: &'a App) -> Element<'a, Msg> {
    let look = app.look;
    let logo = container(text("L").size(18).color(look.on_accent()))
        .center(30)
        .style(move |_| container::Style { background: bg_color(look.accent()), border: Border { radius: 9.0.into(), ..Default::default() }, ..Default::default() });
    let gear = button(container(icon(GEAR, 18.0, TEXT)).center(Length::Fill))
        .width(34)
        .height(34)
        .padding(0)
        .on_press(Msg::Nav(Page::Prefs))
        .style(move |_, st| button::Style {
            background: bg_color(if matches!(st, button::Status::Hovered) { look.card_hover() } else { look.card() }),
            border: Border { color: look.card_hover(), width: 1.0, radius: 11.0.into() },
            ..Default::default()
        });
    let bar = row![
        gap(18.0),
        logo,
        gap(10.0),
        text("LightLauncher").size(20).color(TEXT),
        gap(24.0),
        text(app.page.title()).size(17).color(TEXT),
        space().width(Length::Fill),
        chip(look, "No instances running".into(), None),
        gap(8.0),
        gear,
        gap(14.0),
        win_btn(MIN, WinOp::Minimize, look),
        win_btn(MAX, WinOp::Maximize, look),
        win_btn(CLOSE, WinOp::Close, look),
    ]
    .align_y(Alignment::Center)
    .height(52);
    let framed = panel(look, bar.into(), 0.0, true);
    mouse_area(framed).on_press(Msg::Win(WinOp::Drag)).into()
}

// ---------- dock (variant 1) ----------

fn nav_btn<'a>(look: Look, src: &'static str, label: &'static str, w: f32, active: bool, to: Page) -> Element<'a, Msg> {
    let fg = if active { look.on_accent() } else { TEXT };
    button(
        column![icon(src, 22.0, fg), text(label).size(12).color(fg)]
            .align_x(Alignment::Center)
            .spacing(3),
    )
    .width(w)
    .height(50)
    .padding(0)
    .on_press(Msg::Nav(to))
    .style(move |_, st| {
        let hovered = matches!(st, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if active {
                bg_color(look.accent())
            } else if hovered {
                bg_color(Color::from_rgba(1.0, 1.0, 1.0, 0.095))
            } else {
                None
            },
            text_color: fg,
            border: Border { radius: 14.0.into(), ..Default::default() },
            shadow: if active {
                Shadow { color: alpha(look.accent(), 0.5), offset: Vector::ZERO, blur_radius: 14.0 }
            } else {
                Shadow::default()
            },
            ..Default::default()
        }
    })
    .into()
}

fn divider<'a>(look: Look) -> Element<'a, Msg> {
    container(space()).width(1).height(44).style(move |_| container::Style { background: bg_color(look.card_hover()), ..Default::default() }).into()
}

pub fn dock<'a>(app: &'a App) -> Element<'a, Msg> {
    let look = app.look;
    let acc = look.accent();
    let choices: Vec<Choice> = app.instances.iter().map(|i| Choice { id: i.id.clone(), name: i.name.clone() }).collect();
    let selected = app.selected.as_ref().and_then(|id| choices.iter().find(|c| &c.id == id).cloned());

    let label = container(text("Instance:").size(13).color(TEXT))
        .center_y(34)
        .padding([0.0, 10.0])
        .width(100)
        .style(move |_| container::Style {
            background: bg_color(look.card()),
            border: Border { color: look.card_hover(), width: 1.0, radius: 12.0.into() },
            ..Default::default()
        });

    let selector = pick_list(choices, selected, Msg::Pick)
        .placeholder("No instance")
        .width(150)
        .padding([10.0, 14.0])
        .text_size(14)
        .style(move |_, st| pick_list::Style {
            text_color: TEXT,
            placeholder_color: MUTED,
            handle_color: TEXT,
            background: Background::Color(look.card()),
            border: Border {
                color: if matches!(st, pick_list::Status::Hovered | pick_list::Status::Opened { .. }) { mix(look.card_hover(), acc, 0.7) } else { look.card_hover() },
                width: 1.0,
                radius: 12.0.into(),
            },
        })
        .menu_style(move |_| iced::overlay::menu::Style {
            background: Background::Color(mix(look.card(), Color::BLACK, if look.glass { 0.6 } else { 0.0 })),
            border: Border { color: look.card_hover(), width: 1.0, radius: 12.0.into() },
            text_color: TEXT,
            selected_text_color: look.on_accent(),
            selected_background: Background::Color(acc),
            shadow: Shadow::default(),
        });

    let enabled = app.current().is_some();
    let play = button(container(text("▶ Play").size(17).color(if enabled { look.on_accent() } else { MUTED })).center(Length::Fill))
        .width(108)
        .height(46)
        .padding(0)
        .on_press_maybe(enabled.then_some(Msg::Play))
        .style(move |_, st| {
            let hovered = matches!(st, button::Status::Hovered);
            let (c0, c1) = if enabled { (acc, look.accent_dim()) } else { (look.card_hover(), look.card()) };
            button::Style {
                background: dgrad(c0, c1),
                text_color: TEXT,
                border: Border { radius: 12.0.into(), ..Default::default() },
                shadow: if hovered && enabled { Shadow { color: alpha(acc, 0.45), offset: Vector::ZERO, blur_radius: 12.0 } } else { Shadow::default() },
                ..Default::default()
            }
        });

    let items = row![
        gap(28.0),
        label,
        gap(8.0),
        selector,
        gap(24.0),
        play,
        gap(34.0),
        divider(look),
        gap(34.0),
        nav_btn(look, HOME, "Home", 84.0, app.page == Page::Home, Page::Home),
        gap(6.0),
        nav_btn(look, SEARCH, "Discover", 120.0, app.page == Page::Discover, Page::Discover),
        gap(12.0),
        divider(look),
        gap(12.0),
        nav_btn(look, CUBE, "Instance", 100.0, app.page == Page::Instance, Page::Instance),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .height(66);

    // accent edge on top: 1.5px line plus a soft fade underneath
    let edge = column![
        container(space()).width(Length::Fill).height(1.5).style(move |_| container::Style { background: bg_color(alpha(acc, 0.85)), ..Default::default() }),
        container(space()).width(Length::Fill).height(16).style(move |_| container::Style { background: vgrad(alpha(acc, 0.22), Color::TRANSPARENT), ..Default::default() }),
    ];
    let bar = stack![items, edge].width(Length::Fill).height(66);

    let notice: Element<'a, Msg> = match &app.notice {
        Some(n) => container(text(n.as_str()).size(13).color(TEXT))
            .padding([8.0, 14.0])
            .style(move |_| container::Style {
                background: bg_color(Color::from_rgba8(0, 0, 0, 0.55)),
                border: Border { color: look.card_hover(), width: 1.0, radius: 10.0.into() },
                ..Default::default()
            })
            .into(),
        None => space().height(0).into(),
    };
    column![container(notice).padding(Padding { bottom: 10.0, ..Padding::ZERO }).center_x(Length::Fill), panel(look, bar.into(), 0.0, true)]
        .width(Length::Fill)
        .into()
}
