//! `NaviMusicDesktop.exe --login <file>`: a small WebView2 window with the Google sign-in page.
//! When music.youtube.com is open signed in, its cookies are written to <file> and the window closes.
//! The password is typed into Google's own page; the app only reads the resulting cookies.

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::{StartCause, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    const START: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";

    struct Login {
        out: PathBuf,
        ctx: wry::WebContext,
        win: Option<Window>,
        wv: Option<wry::WebView>,
        code: i32,
    }

    impl Login {
        fn tick(&mut self, el: &ActiveEventLoop) {
            el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(800)));
            let Some(wv) = &self.wv else { return };
            let url = wv.url().unwrap_or_default();
            if !url.starts_with("https://music.youtube.com") {
                return;
            }
            let Ok(cs) = wv.cookies_for_url("https://music.youtube.com/") else { return };
            let header = cs.iter().map(|c| format!("{}={}", c.name(), c.value())).collect::<Vec<_>>().join("; ");
            if crate::account::sapisid(&header).is_some() && std::fs::write(&self.out, header).is_ok() {
                self.code = 0;
                el.exit();
            }
        }
    }

    impl ApplicationHandler for Login {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            if self.win.is_some() {
                return;
            }
            let attrs = Window::default_attributes().with_title("Đăng nhập Google · NaviMusic").with_inner_size(LogicalSize::new(520.0, 760.0));
            let win = match el.create_window(attrs) {
                Ok(w) => w,
                Err(_) => {
                    self.code = 2;
                    el.exit();
                    return;
                }
            };
            match wry::WebViewBuilder::new_with_web_context(&mut self.ctx).with_url(START).build(&win) {
                Ok(wv) => self.wv = Some(wv),
                Err(_) => {
                    self.code = 3; // no WebView2 runtime
                    el.exit();
                }
            }
            self.win = Some(win);
            el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(800)));
        }

        fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
            if let StartCause::ResumeTimeReached { .. } = cause {
                self.tick(el);
            }
        }

        fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
            if let WindowEvent::CloseRequested = ev {
                el.exit();
            }
        }
    }

    pub fn run(out: &str) -> i32 {
        let dir = crate::account::webview_dir();
        let _ = std::fs::create_dir_all(&dir);
        let Ok(el) = EventLoop::new() else { return 2 };
        let mut l = Login { out: PathBuf::from(out), ctx: wry::WebContext::new(Some(dir)), win: None, wv: None, code: 1 };
        let _ = el.run_app(&mut l);
        l.wv = None;
        l.code
    }
}

#[cfg(windows)]
pub use imp::run;

#[cfg(not(windows))]
pub fn run(_out: &str) -> i32 {
    3
}
