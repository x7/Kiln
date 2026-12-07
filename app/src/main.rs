#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod backend;
mod common;
mod editor;
mod feed;
mod game;
mod ingame;
mod install;
mod kit;
mod menu;
mod microsoft;
mod modals;
mod pixel;
mod raster;
mod scene;
mod scroll;
mod shell;
mod skin;
mod store;
mod switcher;
mod toast;
mod views;

use std::collections::HashMap;
use std::sync::mpsc::Receiver;

use egui::{TextureHandle, TextureOptions};

use backend::Msg;
use editor::LoaderCache;
use install::Installs;
use menu::Menu;
use modals::Overlay;
use scene::Scenes;
use store::Store;
use toast::Toast;
use views::View;
use views::console::ConsoleState;
use views::instances::Filters;
use views::settings::SettingsState;

pub struct App {
    pub store: Store,
    pub view: View,
    pub view_at: f64,
    pub scenes: Scenes,
    feed: feed::Feed,
    inbox: Receiver<Msg>,
    pub logo: TextureHandle,
    avatars: HashMap<String, TextureHandle>,
    skins: HashMap<String, (TextureHandle, bool)>,
    pub overlay: Overlay,
    pub menu: Option<Menu>,
    pub toasts: Vec<Toast>,
    pub installs: Installs,
    pub filters: Filters,
    pub console: ConsoleState,
    pub settings_ui: SettingsState,
    pub loaders: LoaderCache,
    pub detail: views::detail::Detail,
}

fn load_png(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map(|i| i.into_rgba8());
    let color = match img {
        Ok(i) => egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()),
        Err(_) => egui::ColorImage::new([1, 1], vec![egui::Color32::TRANSPARENT]),
    };

    ctx.load_texture(name, color, TextureOptions::LINEAR)
}

fn style(ctx: &egui::Context) {
    ctx.style_mut(|s| {
        s.visuals = egui::Visuals::dark();
        s.visuals.panel_fill = kit::BG;
        s.visuals.window_fill = kit::SURFACE;
        s.visuals.extreme_bg_color = kit::BG;
        s.visuals.override_text_color = Some(kit::TEXT);
        s.visuals.selection.bg_fill = kit::rgba(226, 103, 46, 0.35);
        s.visuals.selection.stroke = egui::Stroke::new(1.0, kit::TEXT);
        s.visuals.text_cursor.stroke = egui::Stroke::new(1.0, kit::TEXT);
        s.visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
        s.spacing.item_spacing = egui::vec2(0.0, 0.0);
        s.spacing.button_padding = egui::vec2(0.0, 0.0);
        s.interaction.selectable_labels = false;
        s.animation_time = 0.12;
    });
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        let ctx = &cc.egui_ctx;
        kit::install_fonts(ctx);
        style(ctx);

        let inbox = backend::start(ctx.clone());
        let mut app = App {
            store: Store::default(),
            view: View::Home,
            view_at: 0.0,
            scenes: Scenes::new(cc.gl.clone()),
            feed: feed::Feed::default(),
            inbox,
            logo: load_png(ctx, "logo", raster::LOGO),
            avatars: HashMap::new(),
            skins: HashMap::new(),
            overlay: Overlay::default(),
            menu: None,
            toasts: Vec::new(),
            installs: Installs::default(),
            filters: Filters::default(),
            console: ConsoleState::default(),
            settings_ui: SettingsState::default(),
            loaders: LoaderCache::default(),
            detail: Default::default(),
        };
        app.boot();

        app
    }

    pub fn avatar(&mut self, ctx: &egui::Context, name: &str) -> egui::TextureId {
        if let Some(t) = self.avatars.get(name) {
            return t.id();
        }

        let tex = ctx.load_texture(format!("avatar-{name}"), pixel::avatar(name), TextureOptions::NEAREST);
        let id = tex.id();
        self.avatars.insert(name.to_string(), tex);

        id
    }

    pub fn avatar_of(&mut self, ctx: &egui::Context, acc: &kiln_core::account::Account) -> egui::TextureId {
        if acc.skin.is_empty() {
            return self.avatar(ctx, &acc.name);
        }

        let key = format!("skin-{}", acc.uuid);
        if let Some(t) = self.avatars.get(&key) {
            return t.id();
        }

        let img = pixel::face_of(&backend::skin_file(&acc.uuid), acc);
        let tex = ctx.load_texture(key.clone(), img, TextureOptions::NEAREST);
        let id = tex.id();
        self.avatars.insert(key, tex);

        id
    }

    fn stream(&mut self, ctx: &egui::Context) {
        let (id, size) = match ingame::wanted_scene() {
            Some(w) => w,
            None => return self.feed.close(),
        };

        let inst = match self.store.find(&id) {
            Some(i) => i,
            None => return,
        };

        let shot = scene::shot_for(&inst.id, &inst.game_version, inst.scene.as_deref(), scene::Kind::Backdrop);
        let feed = &mut self.feed;
        self.scenes.stream_frame(ctx, &shot, size, &mut |size, px| {
            if let Err(e) = feed.write(&inst.id, size, px) {
                eprintln!("scene feed failed: {e}");
            }
        });

        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }

    fn drain(&mut self) {
        while let Ok(msg) = self.inbox.try_recv() {
            match msg {
                Msg::Job(job) => job(self),
                Msg::State(ev) => self.on_state(ev),
                Msg::Progress(p) => self.on_progress(p),
                Msg::Log(ev) => self.push_log(ev),
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.drain();
        switcher::shortcuts(self, ctx);
        self.scenes.paused = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.scenes.frame(ctx, frame);
        self.stream(ctx);

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(kit::BG)).show(ctx, |ui| {
            shell::draw(self, ui);
        });

        modals::draw(self, ctx);
        menu::draw(self, ctx);
        toast::draw(self, ctx);
        shell::resize_edges(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(kit::BG).to_array()
    }
}

fn icon() -> egui::IconData {
    let img = image::load_from_memory_with_format(include_bytes!("../assets/icon.png"), image::ImageFormat::Png).map(|i| i.into_rgba8());
    match img {
        Ok(i) => egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() },
        Err(_) => egui::IconData::default(),
    }
}

fn main() {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Kiln")
        .with_app_id("dev.kiln.launcher")
        .with_inner_size([1240.0, 780.0])
        .with_min_inner_size([1000.0, 640.0])
        .with_decorations(false)
        .with_icon(icon());
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };

    if let Err(e) = eframe::run_native("Kiln", options, Box::new(|cc| Ok(Box::new(App::new(cc))))) {
        eprintln!("kiln: {e}");
    }
}
