#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebViewBuilder};

const TITLE: &str = "Sign in with Microsoft";

enum Note {
    Page(String),
    Done,
}

fn host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);

    rest.split(['/', '?', '#']).next().unwrap_or(rest).to_string()
}

fn center(window: &tao::window::Window) {
    let monitor = match window.current_monitor() {
        Some(m) => m,
        None => return,
    };

    let size = LogicalSize::new(480.0, 640.0).to_physical::<u32>(window.scale_factor());
    let (area, at) = (monitor.size(), monitor.position());
    let x = at.x + (area.width as i32 - size.width as i32) / 2;
    let y = at.y + (area.height as i32 - size.height as i32) / 2;
    window.set_outer_position(PhysicalPosition::new(x, y));
}

fn main() {
    let url = match std::env::args().nth(1) {
        Some(u) => u,
        None => {
            eprintln!("usage: kiln-signin <url>");
            std::process::exit(2);
        }
    };

    let event_loop = EventLoopBuilder::<Note>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(format!("{TITLE} · {}", host(&url)))
        .with_inner_size(LogicalSize::new(480.0, 640.0))
        .with_min_inner_size(LogicalSize::new(380.0, 480.0))
        .build(&event_loop)
        .expect("couldn't open the sign-in window");
    center(&window);

    let builder = WebViewBuilder::new().with_url(&url).with_on_page_load_handler(move |ev, page| {
        if !matches!(ev, PageLoadEvent::Finished) {
            return;
        }

        let note = match page.starts_with("http://localhost") {
            true => Note::Done,
            false => Note::Page(host(&page)),
        };
        let _ = proxy.send_event(note);
    });

    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("no gtk container"))
    };
    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window);

    let webview = webview.expect("couldn't start the web view");
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _ = &webview;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(Note::Done) => *flow = ControlFlow::Exit,
            Event::UserEvent(Note::Page(h)) => window.set_title(&format!("{TITLE} · {h}")),
            _ => {}
        }
    });
}
