use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;

use crate::audio::{Audio, Listener, ObjectSource};
use crate::external::CallbackList;
use crate::list::{List, Value, ValueType};
use crate::manager::Manager;
use crate::network::NetworkClient;
use crate::static_cell::StaticCell;

const CEF_SERVER_PORT_OFFSET: u16 = 2;
pub const CEF_PLUGIN_VERSION: i32 = 0x00_01_00;
const CONNECT_BACKOFF_BASE: Duration = Duration::from_secs(1);
const CONNECT_BACKOFF_MAX: Duration = Duration::from_secs(10);
const AUDIO_SPATIAL_UPDATE_INTERVAL: Duration = Duration::from_millis(33);
const REFERENCE_FRAMES: u64 = 10;

static APP: StaticCell<App> = StaticCell::new();
static EVENTS: parking_lot::RwLock<Option<Sender<Event>>> = parking_lot::RwLock::new(None);
static MANAGER: parking_lot::RwLock<Option<Arc<Mutex<Manager>>>> = parking_lot::RwLock::new(None);
static SHARED: Mutex<SharedState> = Mutex::new(SharedState {
    server: None,
    disconnect_requested: false,
    game_state: GameState {
        menu_active: false,
        sfx_volume: 1.0,
        input_active: false,
    },
    listener: None,
});

struct SharedState {
    server: Option<(String, u16)>,
    disconnect_requested: bool,
    game_state: GameState,
    listener: Option<Listener>,
}

pub fn manager() -> Option<Arc<Mutex<Manager>>> {
    MANAGER.read().clone()
}

pub fn set_server(server: Option<(String, u16)>) {
    SHARED.lock().server = server;
}

pub fn request_disconnect() {
    SHARED.lock().disconnect_requested = true;
}

pub fn set_game_state(state: GameState) {
    SHARED.lock().game_state = state;
}

pub fn set_listener(listener: Listener) {
    SHARED.lock().listener = Some(listener);
}

pub enum Event {
    Connect(String, u16),
    Timeout,
    NetworkError,
    NetworkJoined,
    BadVersion,

    CreateBrowser {
        id: u32,
        url: String,
        hidden: bool,
        focused: bool,
    },

    CreateExternBrowser(ExternalBrowser),

    DestroyBrowser(u32),
    HideBrowser(u32, bool),
    FocusBrowser(u32, bool),
    EmitEvent(String, List),
    EmitEventOnServer(String, String),
    BrowserCreated(u32, i32),
    AppendToObject(u32, i32),
    RemoveFromObject(u32, i32),
    ToggleDevTools(u32, bool),
    SetAudioSettings(u32, crate::audio::BrowserAudioSettings),
    LoadUrl(u32, String),

    PageStarted(u32),
    PageFinished(u32, i32),
    JsEmit(u32, List),
    WindowActive(bool),
    RuntimeAttached,
    RuntimeDetached,

    AlwaysListenKeys(u32, bool),
    Terminate,
}

#[derive(Debug, Clone)]
pub struct ExternalBrowser {
    pub id: u32,
    pub texture: String,
    pub url: String,
    pub scale: i32,
}

struct FrameCounter {
    start_at: Instant,
    frames: u64,
}

impl FrameCounter {
    fn tick(&mut self) -> Option<u64> {
        self.frames += 1;

        if self.frames == REFERENCE_FRAMES {
            let elapsed = (self.start_at.elapsed().as_millis() as u64).max(1);
            let fps = (REFERENCE_FRAMES * 1000) / elapsed;

            self.frames = 0;
            self.start_at = Instant::now();

            return Some(fps);
        }

        None
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GameState {
    pub menu_active: bool,
    pub sfx_volume: f32,
    pub input_active: bool,
}

pub struct App {
    connected: bool,
    window_focused: bool,
    cef_ready: bool,
    samp_ready: bool,
    bad_version_notified: bool,
    connect_backoff: Duration,
    next_connect_attempt: Instant,
    last_audio_spatial_update: Instant,
    server: Option<(String, u16)>,
    game_state: GameState,
    sent_input_active: Option<bool>,
    sent_input_blocked: Option<bool>,

    manager: Arc<Mutex<Manager>>,
    audio: Audio,
    network: Option<NetworkClient>,
    callbacks: CallbackList,
    event_tx: Sender<Event>,
    event_rx: Receiver<Event>,
    counter: FrameCounter,

    initialization: Instant,
}

impl Drop for App {
    fn drop(&mut self) {
        tracing::debug!("shutting down client");

        {
            let mut manager = self.manager.lock();
            manager.close_all_browsers();
            manager.shutdown_runtime();
        }

        self.notify_destroyed();
        self.network.take();

        crate::external::quit();
        crate::frames::clear();
        EVENTS.write().take();
        MANAGER.write().take();
    }
}

impl App {
    fn new() -> App {
        let (event_tx, event_rx) = crossbeam_channel::unbounded();

        *EVENTS.write() = Some(event_tx.clone());

        let manager = Arc::new(Mutex::new(Manager::new()));
        *MANAGER.write() = Some(manager.clone());
        let callbacks = crate::external::initialize(event_tx.clone(), manager.clone());

        App {
            connected: false,
            cef_ready: false,
            samp_ready: false,
            window_focused: true,
            bad_version_notified: false,
            connect_backoff: CONNECT_BACKOFF_BASE,
            next_connect_attempt: Instant::now(),
            last_audio_spatial_update: Instant::now() - AUDIO_SPATIAL_UPDATE_INTERVAL,
            server: None,
            game_state: GameState {
                menu_active: false,
                sfx_volume: 1.0,
                input_active: false,
            },
            sent_input_active: None,
            sent_input_blocked: None,
            network: None,
            initialization: Instant::now(),
            manager,
            event_tx,
            event_rx,
            callbacks,
            audio: Audio::new(),
            counter: FrameCounter {
                start_at: Instant::now(),
                frames: 0,
            },
        }
    }

    pub fn get<'a>() -> Option<&'a mut App> {
        unsafe { APP.get_mut() }
    }

    pub fn manager(&self) -> Arc<Mutex<Manager>> {
        self.manager.clone()
    }

    fn pull_shared_state(&mut self) {
        let (server, disconnect, game_state, listener) = {
            let mut shared = SHARED.lock();
            let disconnect = std::mem::take(&mut shared.disconnect_requested);
            (shared.server.clone(), disconnect, shared.game_state, shared.listener)
        };

        if disconnect && (self.network.is_some() || self.connected) {
            self.disconnect();
        }

        if self.server != server {
            if self.network.is_some() || self.connected {
                self.disconnect();
            }

            self.server = server;
            self.reset_connect_backoff();
        }

        self.game_state = game_state;

        if let Some(listener) = listener {
            self.audio.set_listener(listener);
        }
    }

    fn try_initialize_runtime(&mut self) {
        if self.samp_ready {
            return;
        }

        if !self.manager.lock().initialize_runtime() {
            return;
        }

        tracing::info!(
            elapsed_ms = self.initialization.elapsed().as_millis(),
            "browser runtime initialized"
        );

        self.samp_ready = true;
        self.audio.reset();
        let _ = self.event_tx.send(Event::RuntimeAttached);
    }

    pub fn connect(&mut self) {
        if self.network.is_some() {
            return;
        }

        let now = Instant::now();
        if now < self.next_connect_attempt {
            return;
        }

        if let Some((host, port)) = self.server.clone() {
            tracing::debug!(game_server = %host, port, "SA:MP server detected");

            let Some(port) = port.checked_add(CEF_SERVER_PORT_OFFSET) else {
                return;
            };

            tracing::trace!(
                server = %host,
                port,
                elapsed_ms = self.initialization.elapsed().as_millis(),
                "queuing CEF server connection"
            );

            let network = NetworkClient::new(self.event_tx.clone());
            network.send(Event::Connect(host, port));

            self.network = Some(network);
            self.next_connect_attempt = now + self.connect_backoff;
        }
    }

    pub fn disconnect(&mut self) {
        tracing::info!("disconnected from CEF server");

        self.reset_connection(true);
    }

    fn reset_connection(&mut self, notify_disconnect: bool) {
        if notify_disconnect {
            crate::external::call_disconnect();
        }

        self.manager.lock().close_all_browsers();
        self.notify_destroyed();
        self.network.take();
        self.connected = false;
    }

    fn reset_connect_backoff(&mut self) {
        self.connect_backoff = CONNECT_BACKOFF_BASE;
        self.next_connect_attempt = Instant::now();
    }

    fn bump_connect_backoff(&mut self) {
        self.next_connect_attempt = Instant::now() + self.connect_backoff;
        let doubled = self.connect_backoff + self.connect_backoff;
        self.connect_backoff = std::cmp::min(doubled, CONNECT_BACKOFF_MAX);
    }

    fn notify_destroyed(&mut self) {
        let destroyed = self.manager.lock().take_destroyed();

        for browser in destroyed {
            self.audio.remove_browser(browser);
            crate::host::browser_destroyed(browser);
        }
    }

    fn sync_input_state(&mut self) {
        let menu_active = self.game_state.menu_active;
        let blocked = self.manager.lock().is_input_blocked() && !menu_active;

        if self.sent_input_blocked != Some(blocked) {
            self.sent_input_blocked = Some(blocked);
            crate::host::input_blocked(blocked);
        }

        let input_active = self.game_state.input_active || menu_active;

        if self.sent_input_active != Some(input_active)
            && crate::java::set_game_input_active(input_active)
        {
            self.sent_input_active = Some(input_active);
        }
    }

    fn handle_js_emit(&mut self, id: u32, args: List) {
        if args.get_type(0) != ValueType::String {
            return;
        }

        let Some(Value::String(event_name)) = args.get(0).cloned() else {
            return;
        };

        tracing::trace!(browser = id, event = %event_name, "browser event emitted");

        if crate::external::dispatch_event(&self.callbacks, &event_name, &args) {
            return;
        }

        let arguments = server_arguments(&args, 1);

        if let Some(network) = self.network.as_mut() {
            network.send(Event::EmitEventOnServer(event_name, arguments));
        }
    }

    fn process_event(&mut self, event: Event) {
        match event {
            Event::AlwaysListenKeys(browser_id, listen) => {
                self.manager.lock().always_listen_keys(browser_id, listen);
            }

            Event::CreateBrowser {
                id,
                url,
                hidden,
                focused,
            } => {
                tracing::trace!(
                    browser = id,
                    url = %url,
                    hidden,
                    focused,
                    "browser creation requested"
                );

                let mut manager = self.manager.lock();
                manager.create_browser(id, &url, hidden);
                manager.hide_browser(id, hidden);
                manager.browser_focus(id, focused);
            }

            Event::CreateExternBrowser(ext) => {
                tracing::trace!(
                    browser = ext.id,
                    texture = %ext.texture,
                    scale = ext.scale,
                    "object browser creation requested"
                );

                self.manager.lock().create_browser_on_texture(&ext);
            }

            Event::DestroyBrowser(id) => {
                self.manager.lock().close_browser(id);
            }

            Event::HideBrowser(id, hide) => {
                self.manager.lock().hide_browser(id, hide);
            }

            Event::FocusBrowser(id, focus) => {
                self.manager.lock().browser_focus(id, focus);
            }

            Event::EmitEvent(event, list) => {
                self.manager.lock().trigger_event(&event, &list);
            }

            Event::EmitEventOnServer(event, arguments) => {
                if let Some(network) = self.network.as_mut() {
                    network.send(Event::EmitEventOnServer(event, arguments));
                }
            }

            Event::BrowserCreated(id, code) => {
                tracing::info!(browser = id, status = code, "browser created");

                if let Some(network) = self.network.as_mut() {
                    network.send(Event::BrowserCreated(id, code));
                }

                crate::external::browser_created(id, code);
                crate::host::browser_created(id, code);
            }

            Event::PageStarted(id) => {
                self.manager.lock().on_page_started(id);
            }

            Event::PageFinished(id, code) => {
                let (finished, callbacks) = {
                    let mut manager = self.manager.lock();
                    let finished = manager.on_page_finished(id);
                    (finished, manager.take_ready_callbacks(id))
                };

                if finished {
                    self.process_event(Event::BrowserCreated(id, code));
                }

                for callback in callbacks {
                    callback(id);
                }
            }

            Event::JsEmit(id, args) => self.handle_js_emit(id, args),

            Event::RuntimeAttached => {
                tracing::info!(
                    elapsed_ms = self.initialization.elapsed().as_millis(),
                    "CEF initialized"
                );

                self.cef_ready = true;
                self.sent_input_active = None;
                crate::external::call_initialize();
            }

            Event::RuntimeDetached => {
                tracing::debug!("browser runtime detached");

                let notify_disconnect = self.connected;
                self.reset_connection(notify_disconnect);
                self.manager.lock().shutdown_runtime();
                self.samp_ready = false;
                self.cef_ready = false;
                self.reset_connect_backoff();
            }

            Event::WindowActive(active) => {
                crate::external::window_active(active);
                self.window_focused = active;

                let mut manager = self.manager.lock();
                manager.set_corrupted(!active);
                manager.do_not_draw(!active);
            }

            Event::AppendToObject(browser, object) => {
                self.manager.lock().browser_append_to_object(browser, object);
            }

            Event::RemoveFromObject(browser, object) => {
                self.manager.lock().browser_remove_from_object(browser, object);
            }

            Event::ToggleDevTools(browser, enabled) => {
                self.manager.lock().toggle_dev_tools(browser, enabled);
            }

            Event::NetworkJoined => {
                self.connected = true;
                self.bad_version_notified = false;
                self.reset_connect_backoff();
                tracing::info!("connected to CEF server");
                crate::external::call_connect();
            }

            Event::BadVersion => {
                tracing::warn!("CEF client and server versions are incompatible");
                if !self.bad_version_notified {
                    self.bad_version_notified = true;
                    crate::java::show_error(
                        "CEF version mismatch",
                        "Client version is incompatible with the server.\nPlease update your client or server plugin.",
                    );
                }

                self.reset_connection(false);
                self.bump_connect_backoff();
            }

            Event::NetworkError => {
                tracing::warn!("CEF network is unavailable; connection will be retried");
                let notify_disconnect = self.connected;
                self.reset_connection(notify_disconnect);
                self.bump_connect_backoff();
            }

            Event::Timeout => {
                tracing::debug!("CEF server connection timed out; connection will be retried");
                let notify_disconnect = self.connected;
                self.reset_connection(notify_disconnect);
                self.bump_connect_backoff();
            }

            Event::SetAudioSettings(browser, audio_settings) => {
                self.manager.lock().set_audio_settings(browser, audio_settings);
            }

            Event::LoadUrl(browser, url) => {
                self.manager.lock().load_url(browser, &url);
            }

            Event::Connect(..) | Event::Terminate => (),
        }
    }

    fn update_spatial_audio(&mut self) {
        if self.last_audio_spatial_update.elapsed() < AUDIO_SPATIAL_UPDATE_INTERVAL {
            return;
        }

        if self.audio.listener().is_none() {
            return;
        }

        self.last_audio_spatial_update = Instant::now();

        let browsers: Vec<_> = self
            .manager
            .lock()
            .external_browsers()
            .iter()
            .filter(|browser| !browser.object_ids.is_empty())
            .map(|browser| (browser.id, browser.audio_settings, browser.object_ids.clone()))
            .collect();

        for (id, settings, object_ids) in browsers {
            let sources: Vec<_> = object_ids
                .iter()
                .map(|&object_id| ObjectSource {
                    object_id,
                    position: crate::host::object_position(object_id),
                })
                .collect();

            self.audio.update_browser(id, settings, &sources);
        }
    }

    fn mainloop(&mut self) {
        self.pull_shared_state();

        if !self.connected {
            self.connect();
        }

        self.try_initialize_runtime();

        if !self.samp_ready {
            return;
        }

        let paused = self.game_state.menu_active || !self.window_focused;

        self.audio.set_paused(paused);
        self.audio.set_gain(self.game_state.sfx_volume);

        {
            let mut manager = self.manager.lock();
            manager.set_corrupted(paused);

            if let Some(fps) = self.counter.tick() {
                manager.update_fps(fps);
            }

            manager.do_not_draw(paused);
        }

        while let Ok(event) = self.event_rx.try_recv() {
            self.process_event(event);
        }

        self.notify_destroyed();
        self.sync_input_state();

        if self.cef_ready && self.connected {
            crate::external::call_mainloop();
            self.update_spatial_audio();
        }
    }
}

pub fn server_arguments(args: &List, offset: usize) -> String {
    let mut arguments = String::new();

    for idx in offset..args.len() {
        let arg = match args.get(idx) {
            Some(Value::String(value)) => value.clone(),
            Some(Value::Bool(value)) => (if *value { 1 } else { 0 }).to_string(),
            Some(Value::Double(value)) => value.to_string(),
            Some(Value::Integer(value)) => value.to_string(),
            _ => "CEF_NULL".to_string(),
        };

        arguments.push_str(&arg);

        if idx != args.len() - 1 {
            arguments.push(' ');
        }
    }

    arguments
}

pub fn send_event(event: Event) -> bool {
    EVENTS
        .read()
        .as_ref()
        .map(|tx| tx.send(event).is_ok())
        .unwrap_or(false)
}

pub fn initialize() -> bool {
    if App::get().is_some() {
        return true;
    }

    let app = App::new();

    unsafe {
        APP.set(app);
    }

    tracing::info!("client initialized");
    true
}

pub fn uninitialize() {
    static DESTROY: Once = Once::new();

    DESTROY.call_once(|| unsafe {
        APP.take();
    });
}

pub fn mainloop() {
    if let Some(app) = App::get() {
        app.mainloop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_arguments_match_the_windows_client() {
        let mut list = List::new();
        list.push(Value::String("event".to_owned()));
        list.push(Value::String("text".to_owned()));
        list.push(Value::Bool(true));
        list.push(Value::Integer(-3));
        list.push(Value::Double(1.5));
        list.push(Value::Double(2.0));
        list.push(Value::Null);

        assert_eq!(server_arguments(&list, 1), "text 1 -3 1.5 2 CEF_NULL");
    }
}
