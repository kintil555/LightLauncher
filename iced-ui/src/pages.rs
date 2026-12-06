//! Home, Discover, Instance and Preferences pages.
use crate::theme::{self, alpha, rgb, Look, MUTED, TEXT};
use crate::ui::{bg_color, dgrad, ellipsize, panel};
use crate::{App, Msg, Page, Row, TABS};
use iced::widget::{button, column, container, row, scrollable, space, text, text_input, toggler};
use iced::{Alignment, Border, Color, Element, Length, Padding};

/// Free space kept at the end of lists so the last row scrolls above the dock.
const DOCK_CLEAR: f32 = 96.0;

fn fmt_num(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

fn tile<'a>(name: &str, size: f32, look: Look) -> Element<'a, Msg> {
    let h = name.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(usize::from(b)));
    let c = rgb(theme::PALETTE[h % theme::PALETTE.len()]);
    let ch = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    let _ = look;
    container(text(ch).size(size * 0.5).color(Color::from_rgb8(20, 22, 26)))
        .center(size)
        .style(move |_| container::Style {
            background: dgrad(c, crate::theme::mix(c, Color::BLACK, 0.28)),
            border: Border { radius: (size * 0.2).into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn card<'a>(look: Look, content: Element<'a, Msg>, selected: bool) -> Element<'a, Msg> {
    let acc = look.accent();
    container(content)
        .padding(14)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: bg_color(look.card()),
            border: Border { color: if selected { acc } else { Color::TRANSPARENT }, width: if selected { 1.5 } else { 0.0 }, radius: 14.0.into() },
            ..Default::default()
        })
        .into()
}

fn heading<'a>(t: &'a str) -> Element<'a, Msg> {
    text(t).size(28).color(TEXT).into()
}

fn scroll<'a>(content: Element<'a, Msg>) -> Element<'a, Msg> {
    scrollable(container(content).padding(Padding { top: 8.0, right: 24.0, bottom: DOCK_CLEAR, left: 24.0 }).width(Length::Fill))
        .height(Length::Fill)
        .into()
}

pub fn page(app: &App) -> Element<'_, Msg> {
    match app.page {
        Page::Home => home(app),
        Page::Discover => discover(app),
        Page::Instance => instance(app),
        Page::Prefs => prefs(app),
    }
}

fn home(app: &App) -> Element<'_, Msg> {
    let look = app.look;
    let mut col = column![heading("Welcome back"), text("Pick an instance in the dock, or open one below.").size(14).color(MUTED)].spacing(6);
    col = col.push(space().height(12));
    if app.instances.is_empty() {
        col = col.push(card(look, text("No instances yet. Create one in the egui build or the Instances page.").size(14).color(TEXT).into(), false));
    } else {
        let mut grid = column![].spacing(12);
        for chunk in app.instances.chunks(3) {
            let mut r = row![].spacing(12);
            for i in chunk {
                let sel = app.selected.as_deref() == Some(i.id.as_str());
                let body = row![
                    tile(&i.name, 44.0, look),
                    column![
                        text(ellipsize(&i.name, 22)).size(16).color(if sel { look.accent() } else { TEXT }),
                        text(format!("{} · {}", i.version, if i.loader.is_empty() { "vanilla" } else { i.loader.as_str() })).size(13).color(MUTED),
                    ]
                    .spacing(3),
                ]
                .spacing(12)
                .align_y(Alignment::Center);
                let b = button(card(look, body.into(), sel))
                    .padding(0)
                    .width(Length::FillPortion(1))
                    .on_press(Msg::Pick(crate::Choice { id: i.id.clone(), name: i.name.clone() }))
                    .style(|_, _| button::Style::default());
                r = r.push(b);
            }
            for _ in chunk.len()..3 {
                r = r.push(space().width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }
        col = col.push(grid);
    }
    scroll(col.into())
}

fn tab_btn<'a>(look: Look, label: &'static str, i: usize, active: bool) -> Element<'a, Msg> {
    let acc = look.accent();
    button(text(label).size(13).color(if active { look.on_accent() } else { TEXT }))
        .padding([6.0, 14.0])
        .on_press(Msg::Tab(i))
        .style(move |_, st| button::Style {
            background: bg_color(if active {
                acc
            } else if matches!(st, button::Status::Hovered) {
                look.card_hover()
            } else {
                look.card()
            }),
            text_color: TEXT,
            border: Border { radius: 12.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn result_row<'a>(look: Look, r: &'a Row) -> Element<'a, Msg> {
    let body = row![
        tile(&r.title, 52.0, look),
        column![
            text(ellipsize(&r.title, 48)).size(17).color(look.accent()),
            text(format!("by {} · {} downloads · Modrinth", r.author, fmt_num(r.downloads))).size(13).color(MUTED),
            text(ellipsize(&r.desc, 110)).size(13).color(TEXT),
        ]
        .spacing(4)
        .width(Length::Fill),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    card(look, body.into(), false)
}

fn discover(app: &App) -> Element<'_, Msg> {
    let look = app.look;
    let acc = look.accent();
    let tabs = row(TABS.iter().enumerate().map(|(i, (label, _))| tab_btn(look, label, i, i == app.tab))).spacing(8);
    let input = text_input("Search Modrinth", &app.query)
        .on_input(Msg::Query)
        .on_submit(Msg::Search)
        .padding(10)
        .size(14)
        .width(360)
        .style(move |_, st| text_input::Style {
            background: iced::Background::Color(look.card()),
            border: Border {
                color: if matches!(st, text_input::Status::Focused { .. }) { acc } else { look.card_hover() },
                width: 1.0,
                radius: 12.0.into(),
            },
            icon: TEXT,
            placeholder: MUTED,
            value: TEXT,
            selection: alpha(acc, 0.4),
        });
    let go = button(text("Search").size(14).color(look.on_accent()))
        .padding([9.0, 16.0])
        .on_press(Msg::Search)
        .style(move |_, _| button::Style { background: bg_color(acc), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() });
    let mut col = column![heading("Discover"), tabs, row![input, go].spacing(8)].spacing(14);
    col = col.push(space().height(4));
    if app.searching {
        col = col.push(text("Searching…").size(14).color(MUTED));
    }
    if let Some(e) = &app.error {
        col = col.push(text(format!("Search failed: {e}")).size(14).color(Color::from_rgb8(255, 73, 110)));
    }
    let mut list = column![].spacing(10);
    for r in &app.results {
        list = list.push(result_row(look, r));
    }
    scroll(col.push(list).into())
}

fn kv<'a>(label: &'static str, value: String) -> Element<'a, Msg> {
    row![text(label).size(14).color(MUTED).width(160), text(value).size(14).color(TEXT)].into()
}

fn instance(app: &App) -> Element<'_, Msg> {
    let look = app.look;
    let body: Element<'_, Msg> = match app.current() {
        Some(i) => {
            let rows = column![
                kv("Minecraft version", i.version.clone()),
                kv("Loader", if i.loader.is_empty() { "vanilla".into() } else { i.loader.clone() }),
                kv("Max RAM", format!("{} MB", i.max_ram)),
                kv("Java", i.java.clone()),
                kv("Installed mods", theme::mod_count(&i.id).to_string()),
            ]
            .spacing(10);
            card(look, column![row![tile(&i.name, 56.0, look), text(ellipsize(&i.name, 30)).size(22).color(TEXT)].spacing(14).align_y(Alignment::Center), space().height(12), rows].into(), false)
        }
        None => card(look, text("No instance selected.").size(14).color(TEXT).into(), false),
    };
    scroll(column![heading("Instances"), body].spacing(14).into())
}

fn prefs(app: &App) -> Element<'_, Msg> {
    let look = app.look;
    let glass = toggler(look.glass).label("Frosted glass (real backdrop blur)").on_toggle(Msg::Glass).size(22).text_size(14);
    let swatches = row(theme::ACCENT_PRESETS.iter().map(|(_, c)| {
        let col = rgb(*c);
        let on = look.accent == *c;
        button(container(space()).width(30).height(30))
            .padding(0)
            .on_press(Msg::Accent(*c))
            .style(move |_, _| button::Style {
                background: bg_color(col),
                border: Border { color: if on { Color::WHITE } else { Color::TRANSPARENT }, width: 2.0, radius: 10.0.into() },
                ..Default::default()
            })
            .into()
    }))
    .spacing(10);
    let inner = column![
        text("Appearance").size(18).color(TEXT),
        glass,
        space().height(6),
        text("Accent color").size(14).color(MUTED),
        swatches,
    ]
    .spacing(12);
    let framed = panel(look, container(inner).padding(20).into(), 16.0, false);
    scroll(column![heading("Preferences"), framed].spacing(14).into())
}
