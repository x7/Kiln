use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Id, Rect, Ui, pos2, vec2};

use super::{head, page};
use crate::App;
use crate::backend;
use crate::kit::{self, Btn, DIM, LINE, MUTED, TEXT, btn_spec, st};
use crate::menu::Item;
use crate::scroll;
use crate::store::LogItem;
use crate::toast::Kind;

pub const LOG_ID: &str = "console-log";
const RENDER_LIMIT: usize = 1500;
const LEVELS: &[(&str, &str)] = &[("all", "All"), ("warn", "Warnings"), ("error", "Errors")];

fn line_h() -> f32 {
    kit::lu(12.0 * 1.6)
}

pub struct ConsoleState {
    pub instance: String,
    pub level: String,
    pub stick: bool,
}

impl App {
    pub fn show_log(&mut self, id: &str) {
        self.console.instance = id.to_string();
        self.console.level = "all".to_string();
        let ctx = backend::ctx();
        super::go(self, &ctx, super::View::Console);
    }
}

impl Default for ConsoleState {
    fn default() -> Self {
        ConsoleState { instance: "all".to_string(), level: "all".to_string(), stick: true }
    }
}

impl ConsoleState {
    pub fn on_log(&mut self, l: &LogItem) {
        if !self.matches(l) || !self.stick {
            return;
        }

        scroll::to_bottom(&backend::ctx(), LOG_ID.into());
    }

    fn matches(&self, l: &LogItem) -> bool {
        let inst_ok = self.instance == "all" || l.instance == self.instance;

        inst_ok && level_ok(&self.level, &l.level)
    }
}

fn level_ok(filter: &str, level: &str) -> bool {
    match filter {
        "warn" => matches!(level, "WARN" | "ERROR" | "FATAL"),
        "error" => matches!(level, "ERROR" | "FATAL"),
        _ => true,
    }
}

fn colors(l: &LogItem) -> (Color32, Color32) {
    if l.thread == "Kiln" {
        let c = Color32::from_rgb(0xe9, 0x95, 0x6c);
        return (c, c);
    }

    match l.level.as_str() {
        "WARN" => (kit::WARN, kit::WARN),
        "ERROR" | "FATAL" => (kit::ERR, kit::ERR),
        _ => (Color32::from_rgb(0x6c, 0x8a, 0x76), Color32::from_rgb(0xc4, 0xbb, 0xb4)),
    }
}

fn running_targets(app: &App) -> Vec<String> {
    let inst = &app.console.instance;

    app.store.running().into_iter().filter(|id| inst == "all" || inst == id).collect()
}

fn options(app: &App) -> Vec<(String, String)> {
    let seen: Vec<&str> = app.store.logs.iter().map(|l| l.instance.as_str()).collect();

    app.store
        .instances()
        .iter()
        .filter(|i| seen.contains(&i.id.as_str()) || app.store.status(&i.id).is_some())
        .map(|i| (i.id.clone(), i.name.clone()))
        .collect()
}

pub fn draw(app: &mut App, ui: &mut Ui, main: Rect) {
    let pg = page(main, main.width());
    let top = main.top() + 28.0;
    let head_h = head(ui, &pg, top, "Console", "Live output from your games");
    let tools_top = top + head_h + 20.0;
    tools(app, ui, pg.left, pg.right, tools_top);

    let r = Rect::from_min_max(pos2(pg.left, tools_top + 32.0 + 12.0), pos2(pg.right, main.bottom() - 20.0));
    log_box(app, ui, r);
}

fn instance_select(app: &mut App, ui: &Ui, pos: egui::Pos2) -> f32 {
    let opts = options(app);
    if !opts.iter().any(|(id, _)| *id == app.console.instance) {
        app.console.instance = "all".to_string();
    }

    let s = st(12.5, 400, TEXT);
    let label = opts.iter().find(|(id, _)| *id == app.console.instance).map(|(_, n)| n.clone()).unwrap_or_else(|| "All instances".to_string());
    let widest = opts.iter().map(|(_, n)| kit::width(ui.ctx(), n, &s)).fold(kit::width(ui.ctx(), "All instances", &s), f32::max);
    let r = Rect::from_min_size(pos, vec2(widest + 38.0 + 2.0, 30.0));
    let resp = kit::select_box(ui, Id::new("logInstance"), r, &label, &s);
    if !resp.clicked() {
        return r.width();
    }

    let mut items = vec![Item::entry("terminal", "All instances", "", |app: &mut App| pick_instance(app, "all"))];
    for (id, name) in opts {
        items.push(Item::entry("cube", &name, "", move |app: &mut App| pick_instance(app, &id)));
    }

    app.open_menu(r, items, false);

    r.width()
}

fn pick_instance(app: &mut App, id: &str) {
    app.console.instance = id.to_string();
    app.console.stick = true;
    scroll::to_bottom(&backend::ctx(), LOG_ID.into());
}

fn tools(app: &mut App, ui: &Ui, left: f32, right: f32, top: f32) {
    let mid = top + 16.0;
    let sw = instance_select(app, ui, pos2(left, top + 1.0));
    let chips = kit::Chips { items: LEVELS, on: &app.console.level, size: 12.5, height: 26.0, pad: 10.0 };
    let (picked, _) = kit::chips(ui, Id::new("logLevels"), pos2(left + sw + 8.0, top), &chips);
    if let Some(level) = picked {
        app.console.level = level;
        app.console.stick = true;
        scroll::to_bottom(ui.ctx(), LOG_ID.into());
    }

    let mut x = right;
    if !running_targets(app).is_empty() {
        let spec = btn_spec(Btn::Danger, "Stop game").small().icon("stop");
        let (kill, r) = kit::btn_right(ui, Id::new("logKill"), x, mid, &spec);
        x = r.left() - 8.0;
        if kill.clicked() {
            running_targets(app).iter().for_each(|id| {
                backend::kill(id);
            });
        }
    }

    let clear = btn_spec(Btn::Ghost, "Clear").small().icon("trash");
    let (cleared, r) = kit::btn_right(ui, Id::new("logClear"), x, mid, &clear);
    let copy = btn_spec(Btn::Ghost, "Copy").small().icon("copy");
    let (copied, r) = kit::btn_right(ui, Id::new("logCopy"), r.left() - 8.0, mid, &copy);
    let share = btn_spec(Btn::Ghost, "Share").small().icon("external");
    let (shared, _) = kit::btn_right(ui, Id::new("logShare"), r.left() - 8.0, mid, &share);

    if shared.clicked() {
        share_logs(app);
    }

    if cleared.clicked() {
        app.clear_logs();
    }

    if copied.clicked() {
        copy_logs(app, ui.ctx());
    }
}

fn log_text(app: &App) -> String {
    let text: Vec<String> = app
        .store
        .logs
        .iter()
        .filter(|l| app.console.matches(l))
        .map(|l| {
            let name = app.store.find(&l.instance).map(|i| i.name).unwrap_or_else(|| l.instance.clone());

            format!("[{}] [{name}/{}] {}", l.time.format("%-I:%M:%S %p"), l.level, l.text)
        })
        .collect();

    text.join("\n")
}

fn copy_logs(app: &mut App, ctx: &egui::Context) {
    ctx.copy_text(log_text(app));
    app.toast("Log copied to clipboard", Kind::Ok, 3800);
}

fn share_logs(app: &mut App) {
    let text = log_text(app);
    if text.trim().is_empty() {
        app.toast("Nothing to share yet", Kind::Info, 3000);
        return;
    }

    app.toast("Uploading log to mclo.gs…", Kind::Info, 2500);
    backend::call(backend::share_log(text), |app, res| {
        let url = match res {
            Ok(u) => u,
            Err(e) => return app.toast(&e, Kind::Err, 5000),
        };

        backend::ctx().copy_text(url.clone());
        app.toast_with("Log link copied to clipboard", Kind::Ok, 8000, "Open", move |_| backend::open_url(url));
    });
}

fn line_job(l: &LogItem, width: f32) -> LayoutJob {
    let font = st(12.0, 400, TEXT).mono().font();
    let fmt = |color: Color32| TextFormat { font_id: font.clone(), color, line_height: Some(line_h()), ..Default::default() };
    let (_, text) = colors(l);
    let mut job = LayoutJob::default();
    if !l.thread.is_empty() && l.thread != "Kiln" {
        job.append(&format!("[{}] ", l.thread), 0.0, fmt(Color32::from_rgb(0x75, 0x6b, 0x64)));
    }

    job.append(&l.text, 0.0, fmt(text));
    job.wrap.max_width = width;
    job.wrap.break_anywhere = false;

    job
}

fn log_box(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.painter().clone();
    kit::round_rect(&p, r, kit::R_LG, Color32::from_rgb(0x0c, 0x0b, 0x0a), Some(LINE));

    let list: Vec<&LogItem> = app.store.logs.iter().filter(|l| app.console.matches(l)).collect();
    let skip = list.len().saturating_sub(RENDER_LIMIT);
    let list: Vec<LogItem> = list.into_iter().skip(skip).cloned().collect();
    if list.is_empty() {
        empty(ui, r);
        return;
    }

    let view = r.shrink(1.0);
    let id = Id::new(LOG_ID);
    let mut stick = app.console.stick;
    scroll::area(ui, id, view, |ui, area| {
        let text_w = area.width - 28.0 - 66.0 - 50.0 - 20.0;
        let mono = st(12.0, 400, TEXT).mono();
        let hover = ui.ctx().pointer_hover_pos();
        let mut y = view.top() + 10.0 - area.offset;

        for l in &list {
            let g = ui.ctx().fonts(|f| f.layout_job(line_job(l, text_w)));
            let h = (g.rows.len() as f32 * line_h()).max(line_h());
            let row = Rect::from_min_size(pos2(view.left(), y), vec2(area.width, h));
            if row.bottom() >= view.top() && row.top() <= view.bottom() {
                paint_line(ui, row, l, g, &mono, hover);
            }

            y += h;
        }

        y + 10.0 + area.offset - view.top()
    });

    let scrolled = ui.ctx().input(|i| i.smooth_scroll_delta.y != 0.0) || ui.ctx().dragged_id() == Some(id.with("bar"));
    if scrolled {
        stick = scroll::at_bottom(ui.ctx(), id, view.height(), 40.0);
    }

    if stick {
        scroll::to_bottom(ui.ctx(), id);
    }

    app.console.stick = stick;
}

fn paint_line(ui: &Ui, row: Rect, l: &LogItem, g: std::sync::Arc<egui::Galley>, mono: &kit::Style, hover: Option<egui::Pos2>) {
    let p = ui.painter();
    if hover.is_some_and(|h| row.contains(h) && ui.clip_rect().contains(h)) {
        p.rect_filled(row, 0, kit::rgba(255, 255, 255, 0.02));
    }

    let (level_c, _) = colors(l);
    let level = match l.level.is_empty() {
        true => "INFO",
        false => l.level.as_str(),
    };
    let s = mono.lh(1.6);
    let x = row.left() + 14.0;
    kit::text(p, pos2(x, row.top()), &l.time.format("%H:%M:%S").to_string(), &s.color(Color32::from_rgb(0x4f, 0x49, 0x45)));
    kit::text(p, pos2(x + 76.0, row.top()), level, &s.color(level_c));
    kit::draw_galley(p, pos2(x + 136.0, row.top()), g, &s);
}

fn empty(ui: &Ui, r: Rect) {
    let p = ui.painter();
    let h3 = st(15.0, 600, TEXT).lh(1.6);
    let span = st(12.0, 400, MUTED).lh(1.6);
    let total = 26.0 + 8.0 + h3.line() + 8.0 + span.line();
    let mut y = r.center().y - total / 2.0;
    kit::icon(p, "terminal", pos2(r.center().x, y + 13.0), 26.0, DIM);
    y += 34.0;
    kit::text_center(p, pos2(r.center().x, y + h3.line() / 2.0), "Nothing here yet", &h3);
    y += h3.line() + 8.0;
    kit::text_center(p, pos2(r.center().x, y + span.line() / 2.0), "Launch an instance and its log shows up here live.", &span);
}
