use serde::Deserialize;
use tauri::{State, Window};
use crate::plugins::{PluginManager, require_main, portal_url};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalBounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[tauri::command]
pub async fn open_plugin_portal(window: Window, state: State<'_, PluginManager>, plugin_id: String,
    url: String, session: u32, bounds: PortalBounds) -> Result<bool, String> {
    require_main(&window)?;
    let (url, domains, script) = portal_url(&state, &plugin_id, &url)?;
    #[cfg(windows)]
    { native::open(window, session, url.to_string(), domains, script, bounds, plugin_id == "hentai-hub").await?; Ok(true) }
    #[cfg(not(windows))]
    { let _ = (url, domains, script, session, bounds); Ok(false) }
}

#[tauri::command]
pub async fn resize_plugin_portal(window: Window, session: u32, bounds: PortalBounds) -> Result<(), String> {
    require_main(&window)?;
    #[cfg(windows)]
    { native::resize(window, session, bounds).await }
    #[cfg(not(windows))]
    { let _ = (session, bounds); Ok(()) }
}

#[tauri::command]
pub async fn close_plugin_portal(window: Window, session: u32) -> Result<(), String> {
    require_main(&window)?;
    #[cfg(windows)]
    { native::close(window, session).await }
    #[cfg(not(windows))]
    { let _ = session; Ok(()) }
}

#[tauri::command]
pub async fn navigate_plugin_portal(window: Window, session: u32, action: String) -> Result<(), String> {
    require_main(&window)?;
    #[cfg(windows)]
    { native::navigate(window, session, action).await }
    #[cfg(not(windows))]
    { let _ = (session, action); Ok(()) }
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::plugins::permitted_url;
    use std::{cell::{Cell, RefCell}, collections::VecDeque, rc::Rc,
        sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::Duration};
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::*,
        CreateCoreWebView2ControllerCompletedHandler, NavigationStartingEventHandler,
        NewWindowRequestedEventHandler, PermissionRequestedEventHandler, DownloadStartingEventHandler,
        AddScriptToExecuteOnDocumentCreatedCompletedHandler, AcceleratorKeyPressedEventHandler,
        NavigationCompletedEventHandler, DOMContentLoadedEventHandler, take_pwstr,
    };
    use windows::{
        core::{Interface, PCWSTR, PWSTR},
        Win32::{
            Foundation::{HWND, RECT, BOOL, HINSTANCE, WPARAM, LPARAM, LRESULT},
            System::WinRT::EventRegistrationToken,
            UI::{
                WindowsAndMessaging::*,
                HiDpi::GetDpiForWindow,
                Shell::{SetWindowSubclass, RemoveWindowSubclass, DefSubclassProc},
            },
        }
    };
    use tokio::sync::oneshot;

    fn error(error: impl std::fmt::Display) -> String { error.to_string() }
    fn win_error(step: &str) -> String { format!("{step}: {}", windows::core::Error::from_win32()) }

    // One request can outlive its JS component or the UI-thread dispatch.
    // Mark cancellation before posting cleanup so a late COM callback cannot reopen it.
    struct Attempt {
        session: u32,
        cancelled: AtomicBool,
        stage: Mutex<&'static str>,
        result: Mutex<Option<oneshot::Sender<Result<(), String>>>>,
    }
    impl Attempt {
        fn stage(&self, value: &'static str) { if let Ok(mut stage) = self.stage.lock() { *stage = value; } }
        fn diagnostic(&self, reason: &str) -> String {
            let stage = self.stage.lock().map(|stage| *stage).unwrap_or("неизвестный этап");
            format!("WebView2 — {stage}: {reason}")
        }
        fn is_cancelled(&self) -> bool { self.cancelled.load(Ordering::Acquire) }
        fn finish(&self, result: Result<(), String>) {
            if let Ok(mut sender) = self.result.lock() { if let Some(sender) = sender.take() { let _ = sender.send(result); } }
        }
        fn cancel(&self) {
            self.cancelled.store(true, Ordering::Release);
            self.finish(Err("Встроенный просмотр закрыт.".into()));
        }
    }

    struct Requests { active: Option<Arc<Attempt>>, cancelled: VecDeque<u32> }
    impl Requests {
        fn remember(&mut self, session: u32) {
            if !self.cancelled.contains(&session) {
                if self.cancelled.len() >= 128 { self.cancelled.pop_front(); }
                self.cancelled.push_back(session);
            }
        }
        fn cancel(&mut self, session: u32) -> bool {
            self.remember(session);
            if self.active.as_ref().is_some_and(|attempt| attempt.session == session) {
                if let Some(attempt) = self.active.take() { attempt.cancel(); }
                true
            } else { false }
        }
        fn begin(&mut self, attempt: Arc<Attempt>) -> Result<Option<u32>, String> {
            if self.cancelled.contains(&attempt.session) { return Err("Встроенный просмотр уже закрыт.".into()); }
            let previous = self.active.replace(attempt);
            if let Some(previous) = previous {
                self.remember(previous.session);
                previous.cancel();
                Ok(Some(previous.session))
            } else { Ok(None) }
        }
    }
    static REQUESTS: Mutex<Requests> = Mutex::new(Requests { active: None, cancelled: VecDeque::new() });

    // WebView2 COM objects are apartment-bound. All COM access stays on Tauri's UI thread.
    struct Portal {
        session: u32,
        host: HWND,
        parent: HWND,
        main: ICoreWebView2Controller,
        controller: Option<ICoreWebView2Controller>,
        full_window: bool,
        back_button: Option<HWND>,
        requested: PortalBounds,
        ready: bool,
    }

    impl Drop for Portal {
        fn drop(&mut self) {
            unsafe {
                if self.host.0 != 0 { let _ = ShowWindow(self.host, SW_HIDE); }
                if let Some(button) = self.back_button.take() { let _ = ShowWindow(button, SW_HIDE); let _ = DestroyWindow(button); }
                if let Some(controller) = self.controller.take() { let _ = controller.SetIsVisible(false); let _ = controller.Close(); }
                if self.host.0 != 0 { let _ = DestroyWindow(self.host); }
            }
        }
    }

    thread_local! { static ACTIVE: RefCell<Option<Portal>> = const { RefCell::new(None) }; }

    fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

    fn clip(bounds: PortalBounds, main: RECT) -> RECT {
        let w = (main.right - main.left).max(0);
        let h = (main.bottom - main.top).max(0);
        let left = bounds.x.clamp(0, w);
        let top = bounds.y.clamp(0, h);
        let right = bounds.x.saturating_add(bounds.width.max(0)).clamp(left, w);
        let bottom = bounds.y.saturating_add(bounds.height.max(0)).clamp(top, h);
        RECT { left: main.left + left, top: main.top + top, right: main.left + right, bottom: main.top + bottom }
    }

    fn portal_bounds(bounds: PortalBounds, main: RECT, full_window: bool) -> RECT {
        if full_window && bounds.width > 0 && bounds.height > 0 { main }
        else { clip(bounds, main) }
    }

    fn positive(rect: RECT) -> bool { rect.right > rect.left && rect.bottom > rect.top }

    unsafe fn client_rect(hwnd: HWND) -> Result<RECT, String> {
        let mut rect = RECT::default();
        if !GetClientRect(hwnd, &mut rect).as_bool() { return Err(win_error("GetClientRect")); }
        if !positive(rect) { return Err(format!("Нулевая клиентская область HWND: {}×{}.", rect.right - rect.left, rect.bottom - rect.top)); }
        Ok(rect)
    }

    unsafe fn main_rect(parent: HWND, main: &ICoreWebView2Controller, full_window: bool) -> Result<RECT, String> {
        let client = client_rect(parent)?;
        if full_window { return Ok(client); }
        let mut reported = RECT::default();
        if main.Bounds(&mut reported).is_ok() && positive(reported) {
            let clipped = RECT {
                left: reported.left.max(client.left), top: reported.top.max(client.top),
                right: reported.right.min(client.right), bottom: reported.bottom.min(client.bottom),
            };
            if positive(clipped) { return Ok(clipped); }
        }
        Ok(client)
    }

    struct ReturnContext { window: Window, session: u32 }

    fn request_return(window: &Window, session: u32) {
        let target = window.clone();
        let matched = REQUESTS.lock().map(|mut requests| requests.cancel(session)).unwrap_or(false);
        if !matched { return; }
        // Never close a controller synchronously in its own accelerator callback.
        tauri::async_runtime::spawn(async move {
            let _ = dispatch(target.clone(), move |_| { remove(session); Ok(()) }).await;
            let newer = REQUESTS.lock().map(|requests| requests.active.is_some()).unwrap_or(true);
            if !newer { let _ = target.eval("window.location.hash = '#/'"); }
        });
    }

    // The return control is a trusted Win32 child button. The remote document
    // receives neither a host object nor a web-message/IPC bridge.
    unsafe extern "system" fn back_button_proc(
        hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, subclass: usize, context: usize,
    ) -> LRESULT {
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(back_button_proc), subclass);
            drop(Box::from_raw(context as *mut ReturnContext));
            return DefSubclassProc(hwnd, message, wparam, lparam);
        }
        let activate = message == WM_LBUTTONUP ||
            (message == WM_KEYUP && matches!(wparam.0, 0x0d | 0x1b | 0x20));
        if activate {
            let context = &*(context as *const ReturnContext);
            let window = context.window.clone();
            let session = context.session;
            let result = DefSubclassProc(hwnd, message, wparam, lparam);
            request_return(&window, session);
            return result;
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }

    unsafe fn create_back_button(parent: HWND, window: Window, session: u32) -> Result<HWND, String> {
        let button = CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(wide("BUTTON").as_ptr()),
            PCWSTR(wide("← В Lumio").as_ptr()), WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS,
            0, 0, 1, 1, parent, HMENU(0), HINSTANCE(0), std::ptr::null());
        if button.0 == 0 { return Err("Не удалось создать кнопку возврата.".into()); }
        let context = Box::into_raw(Box::new(ReturnContext { window, session }));
        if !SetWindowSubclass(button, Some(back_button_proc), 1, context as usize).as_bool() {
            drop(Box::from_raw(context));
            let _ = DestroyWindow(button);
            return Err("Не удалось подключить кнопку возврата.".into());
        }
        Ok(button)
    }

    #[derive(Clone)]
    struct Placement {
        host: HWND,
        button: Option<HWND>,
        controller: ICoreWebView2Controller,
        main: ICoreWebView2Controller,
        parent: HWND,
        full_window: bool,
        requested: PortalBounds,
    }

    fn placement(session: u32) -> Result<Placement, String> {
        ACTIVE.with(|active| {
            let active = active.borrow();
            let portal = active.as_ref().filter(|portal| portal.session == session).ok_or("Просмотр закрыт.")?;
            Ok(Placement {
                host: portal.host, button: portal.back_button, parent: portal.parent,
                controller: portal.controller.clone().ok_or("Контроллер ещё не создан.")?,
                main: portal.main.clone(), full_window: portal.full_window, requested: portal.requested,
            })
        })
    }

    unsafe fn host_position(host: HWND, bounds: RECT, top: bool) -> Result<(), String> {
        if !positive(bounds) { return Err("Нулевые размеры дочернего окна.".into()); }
        let order = if top { HWND_TOP } else { HWND_BOTTOM };
        if !SetWindowPos(host, order, bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW).as_bool() {
            return Err(win_error("SetWindowPos дочернего HWND"));
        }
        Ok(())
    }

    unsafe fn place(portal: &Placement, top: bool) -> Result<(), String> {
        let main = main_rect(portal.parent, &portal.main, portal.full_window)?;
        let bounds = portal_bounds(portal.requested, main, portal.full_window);
        if !positive(bounds) {
            portal.controller.SetIsVisible(false).map_err(error)?;
            let _ = ShowWindow(portal.host, SW_HIDE);
            if let Some(button) = portal.button { let _ = ShowWindow(button, SW_HIDE); }
            return if top { Ok(()) } else { Err("Недоступная или нулевая область просмотра.".into()) };
        }
        host_position(portal.host, bounds, top)?;
        let client = client_rect(portal.host)?;
        portal.controller.SetBounds(client).map_err(|reason| format!("SetBounds {}×{}: {reason}", client.right, client.bottom))?;
        portal.controller.SetIsVisible(true).map_err(|reason| format!("SetIsVisible: {reason}"))?;
        portal.controller.NotifyParentWindowPositionChanged().map_err(error)?;
        if top {
            // Reassert sibling z-order after WebView2 updates its own native surface.
            host_position(portal.host, bounds, true)?;
            if let Some(button) = portal.button {
                let width = bounds.right - bounds.left;
                let height = bounds.bottom - bounds.top;
                let dpi = GetDpiForWindow(portal.host).max(96) as i32;
                let margin = (12 * dpi / 96).min(width / 4).min(height / 4);
                let button_width = (132 * dpi / 96).min((width - 2 * margin).max(1));
                let button_height = (36 * dpi / 96).min((height - 2 * margin).max(1));
                if !SetWindowPos(button, HWND_TOP, bounds.left + margin, bounds.top + margin,
                    button_width, button_height, SWP_NOACTIVATE | SWP_SHOWWINDOW).as_bool() {
                    return Err(win_error("SetWindowPos кнопки возврата"));
                }
            }
        }
        Ok(())
    }

    fn allowed(uri: PWSTR, domains: &[String]) -> bool {
        reqwest::Url::parse(&take_pwstr(uri)).is_ok_and(|url| permitted_url(&url, domains))
    }

    unsafe fn configure(controller: &ICoreWebView2Controller, domains: Vec<String>,
        return_context: Option<ReturnContext>, initial_navigation: Rc<Cell<Option<u64>>>) -> Result<ICoreWebView2, String> {
        let webview = controller.CoreWebView2().map_err(error)?;
        let settings = webview.Settings().map_err(error)?;
        settings.SetIsWebMessageEnabled(false).map_err(error)?;
        settings.SetAreHostObjectsAllowed(false).map_err(error)?;
        settings.SetAreDevToolsEnabled(false).map_err(error)?;
        settings.SetAreDefaultContextMenusEnabled(false).map_err(error)?;
        settings.SetIsStatusBarEnabled(false).map_err(error)?;
        let mut token = EventRegistrationToken::default();
        if let Some(context) = return_context {
            controller.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut key = 0;
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                    let mut physical = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    args.VirtualKey(&mut key)?;
                    args.KeyEventKind(&mut kind)?;
                    args.PhysicalKeyStatus(&mut physical)?;
                    if key == 0x1b || (key == 0x25 && physical.IsMenuKeyDown.as_bool()) {
                        args.SetHandled(true)?;
                        if (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)
                            && !physical.WasKeyDown.as_bool() {
                            request_return(&context.window, context.session);
                        }
                    }
                }
                Ok(())
            })), &mut token).map_err(error)?;
        }
        let navigation_domains = domains.clone();
        webview.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let permitted = allowed(uri, &navigation_domains);
                args.SetCancel(!permitted)?;
                if permitted {
                    let mut id = 0;
                    args.NavigationId(&mut id)?;
                    initial_navigation.set(Some(id));
                }
            }
            Ok(())
        })), &mut token).map_err(error)?;
        webview.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
            if let Some(args) = args {
                args.SetHandled(true)?;
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let address = take_pwstr(uri);
                if reqwest::Url::parse(&address).is_ok_and(|url| permitted_url(&url, &domains)) {
                    if let Some(sender) = sender { sender.Navigate(PCWSTR(wide(&address).as_ptr()))?; }
                }
            }
            Ok(())
        })), &mut token).map_err(error)?;
        webview.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args { args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?; }
            Ok(())
        })), &mut token).map_err(error)?;
        let webview4: ICoreWebView2_4 = webview.cast().map_err(error)?;
        webview4.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args { args.SetCancel(true)?; args.SetHandled(true)?; }
            Ok(())
        })), &mut token).map_err(error)?;
        Ok(webview)
    }

    fn queue_remove(window: Window, session: u32) {
        tauri::async_runtime::spawn(async move {
            let _ = dispatch(window, move |_| { remove(session); Ok(()) }).await;
        });
    }

    fn fail_attempt(window: &Window, attempt: &Arc<Attempt>, reason: String) {
        let reason = attempt.diagnostic(&reason);
        eprintln!("{reason}");
        attempt.cancelled.store(true, Ordering::Release);
        attempt.finish(Err(reason));
        if let Ok(mut requests) = REQUESTS.lock() { requests.cancel(attempt.session); }
        queue_remove(window.clone(), attempt.session);
    }

    unsafe fn show_ready(attempt: &Arc<Attempt>) -> Result<(), String> {
        if attempt.is_cancelled() { return Err("Просмотр закрыт.".into()); }
        attempt.stage("показ дочернего WebView2");
        place(&placement(attempt.session)?, true)?;
        ACTIVE.with(|active| {
            let mut active = active.borrow_mut();
            let portal = active.as_mut().filter(|portal| portal.session == attempt.session)
                .ok_or("Просмотр закрыт.")?;
            portal.ready = true;
            Ok::<(), String>(())
        })?;
        attempt.finish(Ok(()));
        Ok(())
    }

    unsafe fn start_navigation(webview: &ICoreWebView2, url: &str, attempt: Arc<Attempt>, window: Window,
        navigation: Rc<Cell<Option<u64>>>) -> Result<(), String> {
        if attempt.is_cancelled() { return Err("Просмотр закрыт.".into()); }
        attempt.stage("размещение и загрузка страницы");
        // Correctly sized native child below the main view until the DOM is ready.
        place(&placement(attempt.session)?, false)?;
        let mut token = EventRegistrationToken::default();
        let finished = Rc::new(Cell::new(false));
        let dom_attempt = attempt.clone();
        let dom_window = window.clone();
        let dom_finished = finished.clone();
        let dom_navigation = navigation.clone();
        let webview2: ICoreWebView2_2 = webview.cast().map_err(error)?;
        webview2.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |_, args| {
            if dom_finished.get() || dom_attempt.is_cancelled() { return Ok(()); }
            let Some(args) = args else { return Ok(()); };
            let mut id = 0;
            if let Err(reason) = args.NavigationId(&mut id) {
                dom_finished.set(true);
                fail_attempt(&dom_window, &dom_attempt, error(reason));
                return Ok(());
            }
            if dom_navigation.get() != Some(id) { return Ok(()); }
            dom_finished.set(true);
            if let Err(reason) = show_ready(&dom_attempt) { fail_attempt(&dom_window, &dom_attempt, reason); }
            Ok(())
        })), &mut token).map_err(error)?;

        let callback_attempt = attempt.clone();
        let callback_window = window.clone();
        // Catch failures before DOMContentLoaded; likewise handle successful
        // navigation on runtimes that only report NavigationCompleted.
        webview.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            if finished.get() || callback_attempt.is_cancelled() { return Ok(()); }
            let Some(args) = args else { return Ok(()); };
            let mut id = 0;
            if let Err(reason) = args.NavigationId(&mut id) {
                finished.set(true);
                fail_attempt(&callback_window, &callback_attempt, error(reason));
                return Ok(());
            }
            if navigation.get() != Some(id) { return Ok(()); }
            finished.set(true);
            let result = (|| {
                let mut success = BOOL(0);
                args.IsSuccess(&mut success).map_err(error)?;
                if !success.as_bool() {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS(0);
                    args.WebErrorStatus(&mut status).map_err(error)?;
                    return Err(format!("Навигация не удалась (WebErrorStatus {}).", status.0));
                }
                show_ready(&callback_attempt)
            })();
            if let Err(reason) = result { fail_attempt(&callback_window, &callback_attempt, reason); }
            Ok(())
        })), &mut token).map_err(error)?;
        attempt.stage("навигация до сайта");
        webview.Navigate(PCWSTR(wide(url).as_ptr())).map_err(error)
    }

    unsafe fn prepare_navigation(controller: &ICoreWebView2Controller, url: String, domains: Vec<String>,
        script: Option<String>, context: Option<ReturnContext>, attempt: Arc<Attempt>, window: Window) -> Result<(), String> {
        if attempt.is_cancelled() { return Err("Просмотр закрыт.".into()); }
        attempt.stage("настройка изоляции контроллера");
        let navigation = Rc::new(Cell::new(None));
        let webview = configure(controller, domains, context, navigation.clone())?;
        if let Some(script) = script {
            attempt.stage("установка проверенного скрипта");
            let callback_view = webview.clone();
            webview.AddScriptToExecuteOnDocumentCreated(PCWSTR(wide(&script).as_ptr()),
                &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |status, _| {
                    if attempt.is_cancelled() { return Ok(()); }
                    let result = status.map_err(error).and_then(|_| {
                        start_navigation(&callback_view, &url, attempt.clone(), window.clone(), navigation)
                    });
                    if let Err(reason) = result { fail_attempt(&window, &attempt, reason); }
                    Ok(())
                }))).map_err(error)?;
            // No wait_for_async_operation and no nested message pump inside a COM callback.
            Ok(())
        } else {
            start_navigation(&webview, &url, attempt, window, navigation)
        }
    }

    pub async fn open(window: Window, session: u32, url: String, domains: Vec<String>, script: Option<String>, bounds: PortalBounds, full_window: bool) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        let attempt = Arc::new(Attempt { session, cancelled: AtomicBool::new(false),
            stage: Mutex::new("очередь UI-потока"), result: Mutex::new(Some(tx)) });
        let previous = REQUESTS.lock().map_err(error)?.begin(attempt.clone())?;
        if let Some(previous) = previous { queue_remove(window.clone(), previous); }
        let ui_attempt = attempt.clone();
        let ui_window = window.clone();
        let dispatch_result = window.with_webview(move |platform| {
            if ui_attempt.is_cancelled() { return; }
            let result = (|| unsafe {
                ui_attempt.stage("получение HWND и физических размеров");
                let main = platform.controller();
                let mut parent = HWND::default();
                main.ParentWindow(&mut parent).map_err(error)?;
                let initial = portal_bounds(bounds, main_rect(parent, &main, full_window)?, full_window);
                if !positive(initial) {
                    return Err(format!("Нулевые размеры: x={}, y={}, width={}, height={}.", bounds.x, bounds.y, bounds.width, bounds.height));
                }
                ui_attempt.stage("создание дочернего HWND");
                let host = CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(wide("STATIC").as_ptr()), PCWSTR::null(),
                    WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, initial.left, initial.top,
                    initial.right - initial.left, initial.bottom - initial.top, parent, HMENU(0), HINSTANCE(0), std::ptr::null());
                if host.0 == 0 { return Err(win_error("CreateWindowExW")); }
                let previous = ACTIVE.with(|active| active.borrow_mut().replace(Portal {
                    session, host, parent, main: main.clone(), controller: None, full_window, back_button: None,
                    requested: bounds, ready: false,
                }));
                drop(previous);
                // Create the controller on a visible, nonzero-sized HWND below the main view.
                host_position(host, initial, false)?;
                if full_window {
                    ui_attempt.stage("создание кнопки возврата");
                    let button = create_back_button(parent, ui_window.clone(), session)?;
                    ACTIVE.with(|active| {
                        if let Some(portal) = active.borrow_mut().as_mut() { portal.back_button = Some(button); }
                    });
                }
                ui_attempt.stage("получение среды WebView2");
                let core: ICoreWebView2_2 = main.CoreWebView2().map_err(error)?.cast().map_err(error)?;
                let environment = core.Environment().map_err(error)?;
                ui_attempt.stage("асинхронное создание контроллера");
                let callback_attempt = ui_attempt.clone();
                let callback_window = ui_window.clone();
                let context = full_window.then(|| ReturnContext { window: ui_window.clone(), session });
                environment.CreateCoreWebView2Controller(host, &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |status, controller| {
                    if callback_attempt.is_cancelled() {
                        if let Some(controller) = controller { let _ = controller.Close(); }
                        return Ok(());
                    }
                    let result = (|| {
                        status.map_err(error)?;
                        let controller = controller.ok_or("WebView2 не вернул контроллер.")?;
                        let accepted = ACTIVE.with(|active| {
                            let mut active = active.borrow_mut();
                            if let Some(portal) = active.as_mut().filter(|portal| portal.session == session && portal.host == host) {
                                portal.controller = Some(controller.clone());
                                true
                            } else { false }
                        });
                        if !accepted {
                            let _ = controller.Close();
                            return Err("Просмотр закрыт.".into());
                        }
                        prepare_navigation(&controller, url, domains, script, context, callback_attempt.clone(), callback_window.clone())
                    })();
                    if let Err(reason) = result { fail_attempt(&callback_window, &callback_attempt, reason); }
                    Ok(())
                }))).map_err(error)
            })();
            if let Err(reason) = result { fail_attempt(&ui_window, &ui_attempt, reason); }
        });
        if let Err(reason) = dispatch_result {
            fail_attempt(&window, &attempt, error(reason));
        }
        match tokio::time::timeout(Duration::from_secs(30), rx).await {
            Ok(result) => result.map_err(|reason| attempt.diagnostic(&error(reason)))?,
            Err(_) => {
                let reason = attempt.diagnostic("истекло время ожидания (30 с).");
                fail_attempt(&window, &attempt, "истекло время ожидания (30 с).".into());
                // Cleanup is queued; do not await an unresponsive UI thread here.
                Err(reason)
            }
        }
    }

    fn remove(session: u32) {
        let removed = ACTIVE.with(|active| {
            let mut active = active.borrow_mut();
            if active.as_ref().is_some_and(|portal| portal.session == session) { active.take() } else { None }
        });
        drop(removed);
    }

    async fn dispatch(window: Window, callback: impl FnOnce(tauri::window::PlatformWebview) -> Result<(), String> + Send + 'static) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        window.with_webview(move |platform| { let _ = tx.send(callback(platform)); }).map_err(error)?;
        tokio::time::timeout(Duration::from_secs(5), rx).await
            .map_err(|_| "WebView2: UI-поток не ответил за 5 с.".to_string())?
            .map_err(error)?
    }

    pub async fn resize(window: Window, session: u32, bounds: PortalBounds) -> Result<(), String> {
        dispatch(window, move |_| unsafe {
            let ready = ACTIVE.with(|active| {
                let mut active = active.borrow_mut();
                if let Some(portal) = active.as_mut().filter(|portal| portal.session == session) {
                    portal.requested = bounds;
                    portal.ready
                } else { false }
            });
            if ready { place(&placement(session)?, true)?; }
            Ok(())
        }).await
    }

    pub async fn close(window: Window, session: u32) -> Result<(), String> {
        REQUESTS.lock().map_err(error)?.cancel(session);
        dispatch(window, move |_| { remove(session); Ok(()) }).await
    }

    pub async fn navigate(window: Window, session: u32, action: String) -> Result<(), String> {
        dispatch(window, move |_| unsafe {
            let portal = placement(session)?;
            let webview = portal.controller.CoreWebView2().map_err(error)?;
            match action.as_str() {
                "back" => { let mut can = BOOL(0); webview.CanGoBack(&mut can).map_err(error)?; if can.as_bool() { webview.GoBack().map_err(error)?; } }
                "forward" => { let mut can = BOOL(0); webview.CanGoForward(&mut can).map_err(error)?; if can.as_bool() { webview.GoForward().map_err(error)?; } }
                "reload" => webview.Reload().map_err(error)?,
                _ => return Err("Неизвестное действие просмотра.".into()),
            }
            Ok(())
        }).await
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn cancellation_prevents_late_open_and_replaces_previous_request() {
            fn attempt(session: u32) -> Arc<Attempt> {
                let (tx, _) = oneshot::channel();
                Arc::new(Attempt { session, cancelled: AtomicBool::new(false), stage: Mutex::new("test"), result: Mutex::new(Some(tx)) })
            }
            let mut requests = Requests { active: None, cancelled: VecDeque::new() };
            assert!(!requests.cancel(7));
            assert!(requests.begin(attempt(7)).is_err());
            let a = attempt(8);
            requests.begin(a.clone()).unwrap();
            let b = attempt(9);
            assert_eq!(requests.begin(b.clone()).unwrap(), Some(8));
            assert!(a.is_cancelled());
            assert!(!b.is_cancelled());
            assert!(!requests.cancel(8));
            assert!(requests.cancel(9));
            assert!(b.is_cancelled());
            assert!(requests.active.is_none());
        }

        #[test]
        fn cancelling_open_resolves_pending_response_with_error() {
            let (tx, mut rx) = oneshot::channel();
            let attempt = Arc::new(Attempt { session: 55, cancelled: AtomicBool::new(false),
                stage: Mutex::new("установка скрипта"), result: Mutex::new(Some(tx)) });
            let mut requests = Requests { active: None, cancelled: VecDeque::new() };
            requests.begin(attempt.clone()).unwrap();
            assert!(requests.cancel(55));
            assert!(rx.try_recv().unwrap().is_err());
            assert!(attempt.diagnostic("тайм-аут").contains("установка скрипта"));
            assert!(requests.begin(attempt).is_err());
        }

        #[test]
        fn full_window_covers_entire_main_webview() {
            let main = RECT { left: 10, top: 20, right: 810, bottom: 620 };
            let full = portal_bounds(PortalBounds { x: 120, y: 120, width: 400, height: 300 }, main, true);
            assert_eq!((full.left, full.top, full.right, full.bottom), (10, 20, 810, 620));
            let hidden = portal_bounds(PortalBounds { x: 0, y: 0, width: 0, height: 0 }, main, true);
            assert_eq!((hidden.left, hidden.top, hidden.right, hidden.bottom), (10, 20, 10, 20));
        }

        #[test]
        fn clips_to_main_webview_bounds() {
            let main = RECT { left: 10, top: 20, right: 810, bottom: 620 };
            let rect = clip(PortalBounds { x: -30, y: 120, width: 900, height: 900 }, main);
            assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (10, 140, 810, 620));
            let rect = clip(PortalBounds { x: 900, y: 900, width: i32::MAX, height: i32::MAX }, main);
            assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (810, 620, 810, 620));
        }
    }
}
