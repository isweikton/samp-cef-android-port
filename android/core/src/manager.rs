use std::collections::{HashMap, HashSet, VecDeque};

use crate::app::ExternalBrowser;
use crate::audio::BrowserAudioSettings;
use crate::external::BrowserReadyCallback;
use crate::list::List;

pub fn windowless_frame_rate(fps: u64) -> i32 {
    fps.max(15).min(i32::MAX as u64) as i32
}

pub struct WebClient {
    id: u32,
    is_extern: bool,
    hidden: bool,
    prev_hidden_flag: bool,
    closing: bool,
    listen_keys: bool,
    loading: bool,
    loaded_once: bool,
    view_active: bool,
    width: usize,
    height: usize,
    object_list: HashSet<i32>,
}

impl WebClient {
    fn new(id: u32, is_extern: bool) -> WebClient {
        WebClient {
            id,
            is_extern,
            hidden: false,
            prev_hidden_flag: false,
            closing: false,
            listen_keys: false,
            loading: true,
            loaded_once: false,
            view_active: !is_extern,
            width: 0,
            height: 0,
            object_list: HashSet::new(),
        }
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn is_extern(&self) -> bool {
        self.is_extern
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn always_listen_keys(&self) -> bool {
        self.listen_keys
    }

    pub fn view_size(&self) -> Option<(usize, usize)> {
        if self.view_active && self.width > 0 && self.height > 0 {
            Some((self.width, self.height))
        } else {
            None
        }
    }

    fn hide(&mut self, hide: bool) {
        self.internal_hide(hide, false);
    }

    fn hide_suppressed(&mut self, hide: bool, suppressed: bool) {
        if suppressed {
            self.prev_hidden_flag = hide;

            if !self.hidden {
                self.internal_hide(true, false);
            }
        } else {
            self.hide(hide);
        }
    }

    fn internal_hide(&mut self, hide: bool, update_prev: bool) {
        if update_prev {
            self.prev_hidden_flag = self.hidden;
        }

        self.hidden = hide;

        crate::java::set_hidden(self.id, hide);

        if !self.is_extern {
            crate::java::set_muted(self.id, hide);
        }
    }

    fn restore_hide_status(&mut self) {
        self.internal_hide(self.prev_hidden_flag, false);
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        crate::java::resize_browser(self.id, width, height);
    }

    fn close(&mut self) {
        self.closing = true;
        crate::java::destroy_browser(self.id);
        crate::frames::remove(self.id);
    }
}

#[derive(Clone)]
pub struct ExternalClient {
    pub id: u32,
    pub object_ids: Vec<i32>,
    pub texture: String,
    pub scale: i32,
    pub audio_settings: BrowserAudioSettings,
}

pub struct Manager {
    clients: HashMap<u32, WebClient>,
    ready_callbacks: HashMap<u32, Vec<BrowserReadyCallback>>,
    clients_on_txd: Vec<ExternalClient>,
    pending_object_ids: HashMap<u32, Vec<i32>>,
    destroyed: Vec<u32>,
    focused: Option<u32>,
    focused_queue: VecDeque<u32>,
    input_corrupted: bool,
    do_not_draw: bool,
    runtime_running: bool,
    windowless_frame_rate: i32,
    sent_focus: Option<(Option<u32>, bool)>,
    dev_tools: HashSet<u32>,
}

impl Default for Manager {
    fn default() -> Self {
        Self::new()
    }
}

impl Manager {
    pub fn new() -> Manager {
        Manager {
            clients: HashMap::new(),
            ready_callbacks: HashMap::new(),
            clients_on_txd: Vec::new(),
            pending_object_ids: HashMap::new(),
            destroyed: Vec::new(),
            input_corrupted: false,
            do_not_draw: false,
            runtime_running: false,
            focused: None,
            focused_queue: VecDeque::new(),
            windowless_frame_rate: 0,
            sent_focus: None,
            dev_tools: HashSet::new(),
        }
    }

    pub fn create_browser(&mut self, id: u32, url: &str, hidden: bool) {
        let url = crate::assets::resolve_webview_url(url);
        tracing::trace!(browser = id, url = %url, "creating overlay browser");

        self.close_existing(id);
        crate::frames::open(id);

        let mut client = WebClient::new(id, false);
        crate::java::create_browser(id, &url, hidden || self.do_not_draw, false);

        if self.do_not_draw {
            client.prev_hidden_flag = hidden;
            client.internal_hide(true, false);
        }

        self.clients.insert(id, client);
    }

    pub fn create_browser_on_texture(&mut self, ext: &ExternalBrowser) {
        tracing::trace!(
            browser = ext.id,
            texture = %ext.texture,
            scale = ext.scale,
            "creating object browser"
        );

        let url = crate::assets::resolve_webview_url(&ext.url);

        self.close_existing(ext.id);
        crate::frames::open(ext.id);

        let mut client = WebClient::new(ext.id, true);
        crate::java::create_browser(ext.id, &url, self.do_not_draw, true);

        if self.do_not_draw {
            client.internal_hide(true, false);
        }

        self.clients.insert(ext.id, client);

        let ext_client = ExternalClient {
            id: ext.id,
            texture: ext.texture.clone(),
            object_ids: Vec::new(),
            scale: ext.scale,
            audio_settings: BrowserAudioSettings::default(),
        };

        self.clients_on_txd.push(ext_client);

        if let Some(object_ids) = self.pending_object_ids.remove(&ext.id) {
            tracing::trace!(
                browser = ext.id,
                objects = object_ids.len(),
                "applying pending object attachments"
            );

            for object_id in object_ids {
                self.browser_append_to_object(ext.id, object_id);
            }
        }
    }

    pub fn browser_append_to_object(&mut self, id: u32, object_id: i32) {
        tracing::debug!(
            browser = id,
            object = object_id,
            "attaching browser to object"
        );

        if !self.clients_on_txd.iter().any(|client| client.id == id) {
            tracing::trace!(
                browser = id,
                object = object_id,
                "queuing object attachment until browser is ready"
            );
            self.pending_object_ids
                .entry(id)
                .or_default()
                .push(object_id);
            return;
        }

        let clients = &mut self.clients;
        let suppressed = self.do_not_draw;

        self.clients_on_txd
            .iter_mut()
            .filter(|cl| cl.id == id)
            .for_each(|cl| {
                cl.object_ids.push(object_id);

                if let Some(client) = clients.get_mut(&id) {
                    client.object_list.insert(object_id);

                    if cl.object_ids.len() == 1 {
                        client.hide_suppressed(false, suppressed);
                    }
                }
            });
    }

    pub fn browser_remove_from_object(&mut self, id: u32, object_id: i32) {
        let clients = &mut self.clients;
        let suppressed = self.do_not_draw;

        self.clients_on_txd
            .iter_mut()
            .filter(|cl| cl.id == id)
            .for_each(|cl| {
                let mut idx = 0;

                while idx < cl.object_ids.len() {
                    if cl.object_ids[idx] == object_id {
                        cl.object_ids.remove(idx);

                        if let Some(client) = clients.get_mut(&id) {
                            client.object_list.remove(&object_id);
                        }
                    } else {
                        idx += 1;
                    }
                }

                if cl.object_ids.is_empty()
                    && let Some(client) = clients.get_mut(&id)
                {
                    client.hide_suppressed(true, suppressed);
                }
            });
    }

    pub fn attach_texture(
        &mut self, id: u32, raster_width: i32, raster_height: i32,
    ) -> Option<(usize, usize)> {
        let scale = self.clients_on_txd.iter().find(|cl| cl.id == id)?.scale;
        let client = self.clients.get_mut(&id)?;

        if client.closing {
            return None;
        }

        if !client.view_active {
            let width = raster_width.saturating_mul(scale).max(1) as usize;
            let height = raster_height.saturating_mul(scale).max(1) as usize;

            tracing::trace!(
                browser = id,
                width = raster_width,
                height = raster_height,
                scale,
                "object browser texture matched"
            );

            client.view_active = true;
            client.resize(width, height);

            if !self.do_not_draw {
                client.restore_hide_status();
            }
        }

        client.view_size()
    }

    pub fn object_browsers(&self, object_id: i32) -> Vec<u32> {
        self.clients_on_txd
            .iter()
            .filter(|cl| cl.object_ids.contains(&object_id))
            .map(|cl| cl.id)
            .collect()
    }

    pub fn attached_objects(&self) -> Vec<i32> {
        let mut objects: Vec<i32> = self
            .clients_on_txd
            .iter()
            .flat_map(|cl| cl.object_ids.iter().copied())
            .collect();

        objects.sort_unstable();
        objects.dedup();
        objects
    }

    pub fn external_client(&self, id: u32) -> Option<&ExternalClient> {
        self.clients_on_txd.iter().find(|cl| cl.id == id)
    }

    pub fn client(&self, id: u32) -> Option<&WebClient> {
        self.clients.get(&id)
    }

    fn close_existing(&mut self, id: u32) {
        if let Some(client) = self.clients.remove(&id) {
            self.internal_close(client);
        }
    }

    pub fn trigger_event(&self, event_name: &str, list: &List) {
        if self.clients.is_empty() {
            return;
        }

        crate::java::emit_event_all(event_name, &list.to_js_json());
    }

    pub fn close_browser(&mut self, id: u32) {
        self.pending_object_ids.remove(&id);

        if let Some(client) = self.clients.remove(&id) {
            self.internal_close(client);
        }

        self.cleanup_focus_after_close(id);
        self.sync_focus();
    }

    pub fn hide_browser(&mut self, id: u32, hide: bool) {
        let suppressed = self.do_not_draw;

        if let Some(browser) = self.clients.get_mut(&id) {
            browser.hide_suppressed(hide, suppressed);
        }
    }

    pub fn browser_focus(&mut self, id: u32, focus: bool) {
        if self.clients.contains_key(&id) {
            if focus {
                if let Some(&cur_id) = self.focused.as_ref() {
                    if cur_id != id {
                        self.focused_queue.push_back(id);
                    }
                } else {
                    self.focused = Some(id);
                }
            } else if self
                .focused
                .as_ref()
                .filter(|focused| **focused == id)
                .is_some()
            {
                self.focused = self.focused_queue.pop_front();
            } else {
                self.focused_queue
                    .iter()
                    .position(|&queue| queue == id)
                    .map(|idx| self.focused_queue.remove(idx));
            }
        }

        self.sync_focus();
    }

    pub fn sync_focus(&mut self) {
        let state = (self.focused, self.input_corrupted);

        if self.sent_focus != Some(state)
            && crate::java::set_focus_state(self.focused, self.input_corrupted)
        {
            self.sent_focus = Some(state);
        }
    }

    pub fn is_input_blocked(&self) -> bool {
        self.focused.is_some()
    }

    pub fn focused(&self) -> Option<u32> {
        self.focused
    }

    pub fn is_input_available(&self, browser: u32) -> bool {
        if self.input_corrupted {
            return false;
        }

        if self.is_input_blocked() {
            self.focused.as_ref().filter(|&&id| id == browser).is_some()
        } else {
            true
        }
    }

    pub fn set_corrupted(&mut self, corrupted: bool) {
        if self.input_corrupted != corrupted {
            self.input_corrupted = corrupted;
            self.sync_focus();
        }
    }

    pub fn is_input_corrupted(&self) -> bool {
        self.input_corrupted
    }

    pub fn do_not_draw(&mut self, donot: bool) {
        if self.do_not_draw != donot {
            self.do_not_draw = donot;
            self.temporary_hide(donot);
        }
    }

    pub fn browser_exists(&self, browser_id: u32) -> bool {
        self.clients.contains_key(&browser_id)
    }

    pub fn browser_ready(&self, browser_id: u32) -> bool {
        self.clients
            .get(&browser_id)
            .map(|client| client.loaded_once && !client.loading && !client.closing)
            .unwrap_or(false)
    }

    pub fn toggle_dev_tools(&mut self, browser_id: u32, enabled: bool) {
        if self.clients.contains_key(&browser_id) {
            if enabled {
                self.dev_tools.insert(browser_id);
            } else {
                self.dev_tools.remove(&browser_id);
            }

            crate::java::set_dev_tools(browser_id, enabled);
        }
    }

    pub fn always_listen_keys(&mut self, browser_id: u32, listen: bool) {
        if let Some(client) = self.clients.get_mut(&browser_id) {
            client.listen_keys = listen;
            crate::java::set_listen_keys(browser_id, listen);
        }
    }

    pub fn set_audio_settings(&mut self, browser_id: u32, audio_settings: BrowserAudioSettings) {
        self.clients_on_txd
            .iter_mut()
            .filter(|cl| cl.id == browser_id)
            .for_each(|cl| {
                cl.audio_settings = audio_settings;
            });
    }

    pub fn load_url(&mut self, browser_id: u32, url: &str) {
        if let Some(client) = self.clients.get_mut(&browser_id) {
            let url = crate::assets::resolve_webview_url(url);
            client.loading = true;
            crate::java::load_url(browser_id, &url);
        }
    }

    pub fn on_page_started(&mut self, browser_id: u32) {
        if let Some(client) = self.clients.get_mut(&browser_id) {
            client.loading = true;
        }
    }

    pub fn on_page_finished(&mut self, browser_id: u32) -> bool {
        match self.clients.get_mut(&browser_id) {
            Some(client) if !client.closing => {
                client.loading = false;
                client.loaded_once = true;
                true
            }
            _ => false,
        }
    }

    pub fn take_ready_callbacks(&mut self, browser_id: u32) -> Vec<BrowserReadyCallback> {
        if !self.browser_ready(browser_id) {
            return Vec::new();
        }

        self.ready_callbacks.remove(&browser_id).unwrap_or_default()
    }

    pub fn add_browser_ready(&mut self, browser_id: u32, callback: BrowserReadyCallback) -> bool {
        if self.browser_ready(browser_id) {
            return true;
        }

        self.ready_callbacks
            .entry(browser_id)
            .or_default()
            .push(callback);

        false
    }

    pub fn external_browsers(&self) -> &[ExternalClient] {
        &self.clients_on_txd
    }

    pub fn update_fps(&mut self, fps: u64) {
        let fps_small = windowless_frame_rate(fps);

        if self.windowless_frame_rate != fps_small && crate::java::set_frame_rate(fps_small) {
            self.windowless_frame_rate = fps_small;
        }
    }

    pub fn take_destroyed(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.destroyed)
    }

    pub fn close_all_browsers(&mut self) {
        self.clients_on_txd.clear();
        self.pending_object_ids.clear();
        self.ready_callbacks.clear();

        let clients: Vec<_> = self.clients.drain().map(|(_, client)| client).collect();

        for client in clients {
            self.internal_close_client(client);
        }

        self.focused = None;
        self.focused_queue.clear();
        self.sync_focus();
    }

    pub fn initialize_runtime(&mut self) -> bool {
        if self.runtime_running {
            tracing::debug!("browser runtime is already initialized");
            return true;
        }

        self.runtime_running = crate::java::is_attached();

        if !self.runtime_running {
            tracing::debug!("browser runtime is not attached yet");
        } else {
            self.sent_focus = None;
            self.windowless_frame_rate = 0;
            self.sync_focus();
        }

        self.runtime_running
    }

    pub fn shutdown_runtime(&mut self) {
        if !self.runtime_running {
            return;
        }

        tracing::debug!("shutting down browser runtime");
        self.runtime_running = false;
    }

    pub fn is_runtime_running(&self) -> bool {
        self.runtime_running
    }

    fn temporary_hide(&mut self, hide: bool) {
        for client in self.clients.values_mut() {
            if hide {
                client.internal_hide(true, true);
            } else {
                client.restore_hide_status();
            }
        }
    }

    fn internal_close(&mut self, client: WebClient) {
        if client.is_extern()
            && let Some(idx) = self
                .clients_on_txd
                .iter()
                .position(|cl| cl.id == client.id())
        {
            self.clients_on_txd.remove(idx);
        }

        self.internal_close_client(client);
    }

    fn internal_close_client(&mut self, mut client: WebClient) {
        let browser = client.id();
        tracing::debug!(browser, "closing browser");

        client.close();
        self.dev_tools.remove(&browser);
        self.ready_callbacks.remove(&browser);

        if client.is_extern() {
            self.destroyed.push(browser);
        }
    }

    fn cleanup_focus_after_close(&mut self, closed_id: u32) {
        self.focused_queue
            .retain(|&id| id != closed_id && self.clients.contains_key(&id));

        let focused_stale = self
            .focused
            .as_ref()
            .filter(|id| !self.clients.contains_key(id))
            .is_some();

        if self.focused == Some(closed_id) || focused_stale {
            self.focused = None;

            while let Some(next_id) = self.focused_queue.pop_front() {
                if self.clients.contains_key(&next_id) {
                    self.focused = Some(next_id);
                    break;
                }
            }
        }

        if self.clients.is_empty() {
            self.focused = None;
            self.focused_queue.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> Manager {
        Manager::new()
    }

    #[test]
    fn windowless_frame_rate_has_no_practical_upper_fps_cap() {
        assert_eq!(windowless_frame_rate(0), 15);
        assert_eq!(windowless_frame_rate(240), 240);
        assert_eq!(windowless_frame_rate(u64::MAX), i32::MAX);
    }

    #[test]
    fn focus_queue_hands_focus_to_the_next_browser() {
        let mut manager = manager();
        manager.create_browser(1, "about:blank", false);
        manager.create_browser(2, "about:blank", false);

        manager.browser_focus(1, true);
        manager.browser_focus(2, true);
        assert_eq!(manager.focused(), Some(1));

        manager.browser_focus(1, false);
        assert_eq!(manager.focused(), Some(2));

        manager.close_browser(2);
        assert_eq!(manager.focused(), None);
        assert!(!manager.is_input_blocked());
    }

    #[test]
    fn browsers_created_while_suppressed_stay_hidden_until_restore() {
        let mut manager = manager();
        manager.do_not_draw(true);
        manager.create_browser(3, "about:blank", false);
        manager.hide_browser(3, false);
        assert!(manager.client(3).unwrap().is_hidden());

        manager.do_not_draw(false);
        assert!(!manager.client(3).unwrap().is_hidden());
    }

    #[test]
    fn pending_objects_are_applied_when_the_browser_appears() {
        let mut manager = manager();
        manager.browser_append_to_object(5, 10);

        manager.create_browser_on_texture(&ExternalBrowser {
            id: 5,
            texture: "screen".to_owned(),
            url: "about:blank".to_owned(),
            scale: 2,
        });

        assert_eq!(manager.object_browsers(10), vec![5]);
        assert_eq!(manager.attach_texture(5, 128, 64), Some((256, 128)));

        manager.browser_remove_from_object(5, 10);
        assert!(manager.object_browsers(10).is_empty());
        assert!(manager.client(5).unwrap().is_hidden());
    }
}
