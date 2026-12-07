use egui::{Id, Rect, Ui, pos2, vec2};
use kiln_core::content::{self, World};
use kiln_core::instance::Instance;
use kiln_core::launch::QuickPlay;

use super::{Pic, row};
use super::worlds::{quick_play_ok, world_pic};
use crate::App;
use crate::backend;
use crate::common::time_ago;
use crate::kit::{self, BASE, DIM, MUTED, st};

const SHOW: usize = 4;

#[derive(Clone)]
pub enum Target {
    World(World),
    Server(String),
}

#[derive(Clone)]
pub struct Item {
    pub inst: Instance,
    pub target: Target,
    pub at: u64,
}

impl Item {
    fn title(&self) -> String {
        match &self.target {
            Target::World(w) => w.name.clone(),
            Target::Server(ip) => ip.clone(),
        }
    }

    fn quick(&self) -> QuickPlay {
        match &self.target {
            Target::World(w) => QuickPlay::World(w.folder.clone()),
            Target::Server(ip) => QuickPlay::Server(ip.clone()),
        }
    }
}

async fn gather(list: Vec<Instance>, worlds_ok: Vec<bool>) -> Vec<Item> {
    let paths = backend::launcher().paths.clone();
    let mut ret = Vec::new();
    for (inst, ok) in list.into_iter().zip(worlds_ok) {
        let servers = inst.joined.iter().map(|j| Item { inst: inst.clone(), target: Target::Server(j.ip.clone()), at: j.at });
        ret.extend(servers.collect::<Vec<_>>());
        if !ok {
            continue;
        }

        let worlds = content::worlds(&paths, &inst.id).await;
        ret.extend(worlds.into_iter().take(SHOW).map(|w| Item { inst: inst.clone(), at: w.last_played, target: Target::World(w) }));
    }

    ret.sort_by(|a, b| b.at.cmp(&a.at));
    ret.truncate(SHOW);

    ret
}

fn ensure(app: &mut App) {
    if app.detail.jump.is_some() || app.detail.loading.contains("jump") || app.store.manifest.is_none() {
        return;
    }

    let list: Vec<Instance> = app.store.instances().to_vec();
    let ok = list.iter().map(|i| quick_play_ok(app, &i.game_version)).collect();
    app.detail.loading.insert("jump");
    backend::call(gather(list, ok), |app, items| {
        app.detail.loading.remove("jump");
        app.detail.jump = Some(items);
    });
}

pub fn min_width(ctx: &egui::Context) -> f32 {
    kit::width(ctx, "Play a world or join a server", &st(12.0, 400, DIM)) + 20.0
}

pub fn draw(app: &mut App, ui: &Ui, inner: Rect) -> f32 {
    ensure(app);
    let head = st(12.0, 600, MUTED).ls(0.04);
    kit::text(ui.painter(), inner.min, "JUMP BACK IN", &head);
    let mut y = inner.top() + head.line() + 10.0;

    let items = app.detail.jump.clone().unwrap_or_default();
    if items.is_empty() {
        let s = st(12.0, 400, DIM);
        let note = "Play a world or join a server and it shows up here for one click.";
        let g = kit::galley_wrap(ui.ctx(), note, &s, inner.width());
        let h = g.rows.len() as f32 * s.line();
        kit::draw_galley(ui.painter(), pos2(inner.left(), y + 4.0), g, &s);

        return y + 4.0 + h - inner.top();
    }

    let row_h = kit::line_of(BASE) * 2.0 + 16.0;
    for (i, item) in items.iter().enumerate() {
        let r = Rect::from_min_max(pos2(inner.left() - 8.0, y), pos2(inner.right() + 8.0, y + row_h));
        jump_row(app, ui, r, item, i);
        y += row_h;
    }

    y - inner.top()
}

fn jump_row(app: &mut App, ui: &Ui, r: Rect, item: &Item, idx: usize) {
    let pic_of = match &item.target {
        Target::World(w) => world_pic(app, &item.inst.id, w),
        Target::Server(_) => Pic::Glyph("server"),
    };
    let kind = match item.target {
        Target::World(_) => "World",
        Target::Server(_) => "Server",
    };
    let sub = format!("{kind} · {} · {}", item.inst.name, time_ago(Some(item.at)));
    let id = Id::new("jump").with(idx);
    let resp = row(ui, id, r, pic_of, &item.title(), &sub, 38.0);

    let quick = Rect::from_min_size(pos2(r.right() - 8.0 - 30.0, r.center().y - 15.0), vec2(30.0, 30.0));
    let mut go = resp.clicked();
    if resp.hovered() || ui.rect_contains_pointer(quick) {
        go |= kit::icon_btn(ui, id.with("go"), quick, "play", 15.0).clicked();
    }

    if go {
        app.play_with(item.inst.clone(), Some(item.quick()));
    }
}
