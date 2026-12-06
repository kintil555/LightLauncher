//! LightLauncher iced front-end: real backdrop-blur glass (iced_glass) for the dock, title bar and panels.
mod pages;
mod theme;
mod ui;

#[path = "../../src/modrinth.rs"]
mod modrinth;

use iced::{window, Element, Font, Length, Size, Task, Theme};
use theme::{Instance, Look};

pub const TABS: [(&str, &str); 4] = [("Mods", "mod"), ("Resource Packs", "resourcepack"), ("Shaders", "shader"), ("Modpacks", "modpack")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Discover,
    Instance,
    Prefs,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Discover => "Discover",
            Page::Instance => "Instances",
            Page::Prefs => "Preferences",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum WinOp {
    Drag,
    Minimize,
    Maximize,
    Close,
}

/// One search result row (owned copy of `modrinth::Hit` so messages stay `Debug`).
#[derive(Clone, Debug)]
pub struct Row {
    pub title: String,
    pub author: String,
    pub downloads: u64,
    pub desc: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", ui::ellipsize(&self.name, 16))
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nav(Page),
    Pick(Choice),
    Tab(usize),
    Query(String),
    Search,
    Results(Result<Vec<Row>, String>),
    Accent([u8; 3]),
    Glass(bool),
    Win(WinOp),
    Play,
    ShotTick,
    Shot(window::Screenshot),
}

pub struct App {
    pub look: Look,
    pub page: Page,
    pub instances: Vec<Instance>,
    pub selected: Option<String>,
    pub tab: usize,
    pub query: String,
    pub results: Vec<Row>,
    pub searching: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
}

impl App {
    fn boot() -> (Self, Task<Msg>) {
        let instances = theme::load_instances();
        let selected = instances.first().map(|i| i.id.clone());
        let app = App {
            look: theme::load_look(),
            page: Page::Home,
            instances,
            selected,
            tab: 0,
            query: String::new(),
            results: Vec::new(),
            searching: false,
            error: None,
            notice: None,
        };
        let mut app = app;
        // Test hooks: LL_PAGE=home|discover|instance|prefs, LL_SHOT=<png path> saves a screenshot and exits.
        match std::env::var("LL_PAGE").as_deref() {
            Ok("discover") => app.page = Page::Discover,
            Ok("instance") => app.page = Page::Instance,
            Ok("prefs") => app.page = Page::Prefs,
            _ => {}
        }
        let mut tasks = Vec::new();
        if app.page == Page::Discover {
            tasks.push(app.search_task());
        }
        if std::env::var_os("LL_SHOT").is_some() {
            tasks.push(Task::perform(tokio::time::sleep(std::time::Duration::from_secs(8)), |()| Msg::ShotTick));
        }
        (app, Task::batch(tasks))
    }

    pub fn current(&self) -> Option<&Instance> {
        self.selected.as_ref().and_then(|id| self.instances.iter().find(|i| &i.id == id))
    }

    fn search_task(&mut self) -> Task<Msg> {
        self.searching = true;
        self.error = None;
        let (q, ptype) = (self.query.clone(), TABS[self.tab].1);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    modrinth::search(&q, ptype, None, &[]).map(|hits| {
                        hits.into_iter().map(|h| Row { title: h.title, author: h.author, downloads: h.downloads, desc: h.desc }).collect()
                    })
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            Msg::Results,
        )
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Nav(p) => {
                self.page = p;
                self.notice = None;
                if p == Page::Discover && self.results.is_empty() && !self.searching {
                    return self.search_task();
                }
            }
            Msg::Pick(c) => self.selected = Some(c.id),
            Msg::Tab(i) => {
                self.tab = i;
                self.results.clear();
                return self.search_task();
            }
            Msg::Query(q) => self.query = q,
            Msg::Search => return self.search_task(),
            Msg::Results(r) => {
                self.searching = false;
                match r {
                    Ok(rows) => self.results = rows,
                    Err(e) => self.error = Some(e),
                }
            }
            Msg::Accent(a) => {
                self.look.accent = a;
                theme::save_look(self.look);
            }
            Msg::Glass(g) => {
                self.look.glass = g;
                theme::save_look(self.look);
            }
            Msg::Play => {
                self.notice = Some("Launching is not wired into the iced front-end yet; use the egui build to start the game.".into());
            }
            Msg::ShotTick => return window::latest().and_then(window::screenshot).map(Msg::Shot),
            Msg::Shot(s) => {
                if let Some(path) = std::env::var_os("LL_SHOT") {
                    let _ = image::save_buffer(path, &s.rgba, s.size.width, s.size.height, image::ColorType::Rgba8);
                }
                return iced::exit();
            }
            Msg::Win(op) => {
                return window::latest().and_then(move |id| match op {
                    WinOp::Drag => window::drag(id),
                    WinOp::Minimize => window::minimize(id, true),
                    WinOp::Maximize => window::toggle_maximize(id),
                    WinOp::Close => window::close(id),
                });
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        let body = iced::widget::column![ui::titlebar(self), pages::page(self)].width(Length::Fill).height(Length::Fill);
        let dock = iced::widget::container(ui::dock(self)).align_bottom(Length::Fill).width(Length::Fill);
        iced::widget::stack![ui::backdrop(self.look), body, dock].width(Length::Fill).height(Length::Fill).into()
    }
}

fn main() -> iced::Result {
    iced::application(App::boot, App::update, App::view)
        .title("LightLauncher")
        .theme(|_: &App| Theme::Dark)
        .font(include_bytes!("../assets/MinecraftFive.otf").as_slice())
        .default_font(Font::with_name("Minecraft Five"))
        .window(window::Settings {
            decorations: false,
            size: Size::new(1180.0, 720.0),
            min_size: Some(Size::new(860.0, 520.0)),
            ..Default::default()
        })
        .antialiasing(true)
        .run()
}
