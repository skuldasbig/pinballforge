#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use pinball_app::PinballApp;
    use pinball_app::native_assets::discover_native_assets;
    use pinball_app::music::{MidiMusic, find_soundfont};
    use pinball_platform_native::{FileStorage, NativeAudioSink, NativeClock};

    let audio = NativeAudioSink::open_or_null();
    let storage = FileStorage::beside_exe();
    let mut app = PinballApp::with_platform(
        Box::new(NativeClock::new()),
        audio,
        Box::new(MidiMusic::new()),
        Box::new(storage),
    );
    match find_soundfont() {
        Some(data) => {
            let mut data = Some(data);
            app.set_soundfont_source(Box::new(move || data.take()));
        }
        None => eprintln!("Musik: SoundFont nicht gefunden"),
    }
    if std::env::args().skip(1).any(|a| a == "-demo" || a == "--demo") {
        app.set_start_in_demo(true);
    }
    match discover_native_assets() {
        Ok(loaded) => {
            app.load_assets(&loaded.assets);
        }
        Err(missing) => {
            app.set_missing_assets(missing);
        }
    }

    let start_fullscreen = app.is_fullscreen();
    let options = eframe::NativeOptions {
        viewport: egui_viewport(start_fullscreen),
        ..Default::default()
    };
    eframe::run_native(
        "PinballForge",
        options,
        Box::new(move |_cc| Ok(Box::new(app))),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn egui_viewport(fullscreen: bool) -> eframe::egui::ViewportBuilder {
    eframe::egui::ViewportBuilder::default()
        .with_inner_size([800.0, 600.0])
        .with_min_inner_size([320.0, 240.0])
        .with_fullscreen(fullscreen)
        .with_title("PinballForge")
}

#[cfg(target_arch = "wasm32")]
async fn fetch_asset(window: &web_sys::Window, name: &str) -> Option<Vec<u8>> {
    fetch_bytes(window, &format!("/assets/{name}")).await
}

#[cfg(target_arch = "wasm32")]
async fn fetch_bytes(window: &web_sys::Window, url: &str) -> Option<Vec<u8>> {
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen_futures::JsFuture;

    let resp_val = JsFuture::from(window.fetch_with_str(url)).await.ok()?;
    let resp: web_sys::Response = resp_val.dyn_into().ok()?;
    if !resp.ok() {
        return None;
    }
    let buf_val = JsFuture::from(resp.array_buffer().ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&buf_val).to_vec())
}

#[cfg(target_arch = "wasm32")]
mod web_upload {
    use pinball_app::archive_loader::unpack_and_validate_archive;
    use pinball_app::{UploadOutcome, WebAssetBridge};
    use pinball_platform::AssetSource as _;
    use pinball_platform_web::idb;
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast as _, JsValue};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{Event, HtmlElement, HtmlInputElement, Window};

    #[derive(Default)]
    struct BridgeState {
        started_name: Option<String>,
        outcome: Option<UploadOutcome>,
    }

    /// Gibt dem Browser kurz Kontrolle fuer einen Paint-Zyklus, damit der Ladehinweis
    /// vor dem CPU-intensiven `.7z`/`.zip`-Entpacken sichtbar wird.
    async fn yield_for_paint(window: &Window) {
        let win = window.clone();
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let cb = Closure::once_into_js(move || {
                let _ = resolve.call0(&JsValue::NULL);
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.unchecked_ref(),
                20,
            );
        });
        let _ = JsFuture::from(promise).await;
    }

    fn spawn_unpack_and_save(window: Window, state: Rc<RefCell<BridgeState>>, name: String, bytes: Vec<u8>) {
        state.borrow_mut().started_name = Some(name);
        spawn_local(async move {
            yield_for_paint(&window).await;
            let outcome = match unpack_and_validate_archive(&bytes) {
                Ok(assets) => {
                    let count = assets.list().len();
                    match idb::save_cached_assets(&assets).await {
                        Ok(()) => UploadOutcome::Loaded {
                            assets,
                            source: "IndexedDB".to_string(),
                            file_count: count,
                        },
                        Err(e) => UploadOutcome::Error(format!(
                            "Entpackt ({count} Dateien), aber IndexedDB-Speichern fehlgeschlagen: {e}"
                        )),
                    }
                }
                Err(e) => UploadOutcome::Error(e),
            };
            state.borrow_mut().outcome = Some(outcome);
        });
    }

    pub struct BrowserAssetBridge {
        window: Window,
        input: Option<HtmlInputElement>,
        state: Rc<RefCell<BridgeState>>,
        _change_cb: Option<Closure<dyn FnMut(Event)>>,
    }

    impl BrowserAssetBridge {
        pub fn new(window: Window) -> Self {
            let state = Rc::new(RefCell::new(BridgeState::default()));
            let input = window
                .document()
                .and_then(|d| d.get_element_by_id("pinball_archive_input"))
                .and_then(|el| el.dyn_into::<HtmlInputElement>().ok());

            let change_cb = input.as_ref().map(|inp| {
                let inp_clone = inp.clone();
                let win_clone = window.clone();
                let st_clone = Rc::clone(&state);
                let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                    let Some(files) = inp_clone.files() else { return };
                    let Some(file) = files.get(0) else { return };
                    let name = file.name();
                    inp_clone.set_value("");
                    let win = win_clone.clone();
                    let st = Rc::clone(&st_clone);
                    st.borrow_mut().started_name = Some(name.clone());
                    spawn_local(async move {
                        match JsFuture::from(file.array_buffer()).await {
                            Ok(buf) => {
                                let bytes = js_sys::Uint8Array::new(&buf).to_vec();
                                spawn_unpack_and_save(win, st, name, bytes);
                            }
                            Err(e) => {
                                st.borrow_mut().outcome = Some(UploadOutcome::Error(format!(
                                    "Datei konnte nicht gelesen werden: {e:?}"
                                )));
                            }
                        }
                    });
                });
                let _ = inp.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
                cb
            });

            Self {
                window,
                input,
                state,
                _change_cb: change_cb,
            }
        }
    }

    impl WebAssetBridge for BrowserAssetBridge {
        fn trigger_file_picker(&mut self) {
            if let Some(ref inp) = self.input {
                let el: &HtmlElement = inp.unchecked_ref();
                el.click();
            }
        }

        fn submit_dropped_file(
            &mut self,
            file: std::sync::Arc<dyn eframe::egui::DroppedFile + Send + Sync>,
        ) {
            let name = file
                .path()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Archiv".to_string());
            let win = self.window.clone();
            let st = Rc::clone(&self.state);
            st.borrow_mut().started_name = Some(name.clone());
            spawn_local(async move {
                match file.bytes_async().await {
                    Ok(bytes) => spawn_unpack_and_save(win, st, name, bytes),
                    Err(e) => {
                        st.borrow_mut().outcome = Some(UploadOutcome::Error(format!(
                            "Abgelegte Datei konnte nicht gelesen werden: {e}"
                        )));
                    }
                }
            });
        }

        fn clear_cache(&mut self) {
            spawn_local(async {
                let _ = idb::clear_cached_assets().await;
            });
        }

        fn poll_started_name(&mut self) -> Option<String> {
            self.state.borrow_mut().started_name.take()
        }

        fn poll_outcome(&mut self) -> Option<UploadOutcome> {
            self.state.borrow_mut().outcome.take()
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use pinball_app::PinballApp;
    use pinball_app::game_loop::dat_sound_filenames;
    use pinball_assets::dat::DatFile;
    use pinball_assets::validate::validate_assets;
    use pinball_platform::{AssetSource as _, MemAssets};
    use pinball_app::music::{MidiMusic, SOUNDFONT_FILE};
    use std::{cell::RefCell, rc::Rc};
    use pinball_platform_web::{LocalStorage, WebAudioSink, WebClock, idb};
    use wasm_bindgen::JsCast as _;

    wasm_bindgen_futures::spawn_local(async {
        let window = web_sys::window().expect("kein window");
        let document = window.document().expect("kein document");
        let canvas = document
            .get_element_by_id("pinball_canvas")
            .expect("canvas #pinball_canvas fehlt")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("kein canvas");
        let mut app = PinballApp::with_platform(
            Box::new(WebClock::new()),
            Box::new(WebAudioSink::new()),
            Box::new(MidiMusic::new()),
            Box::new(LocalStorage::new()),
        );
        // SoundFont nebenher laden, damit der Start nicht auf den Download wartet.
        let soundfont = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&soundfont);
        app.set_soundfont_source(Box::new(move || slot.borrow_mut().take()));
        let win = window.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch_bytes(&win, SOUNDFONT_FILE).await {
                Some(data) => *soundfont.borrow_mut() = Some(data),
                None => web_sys::console::warn_1(&"Musik: SoundFont nicht ladbar".into()),
            }
        });
        if window
            .location()
            .search()
            .is_ok_and(|q| q.contains("demo=1"))
        {
            app.set_start_in_demo(true);
        }
        app.set_web_bridge(Box::new(web_upload::BrowserAssetBridge::new(window.clone())));

        // 1. Zuerst IndexedDB-Cache pruefen (sofortiger Start nach Reload)
        let mut loaded_from_idb = false;
        if let Ok(Some(cached)) = idb::load_cached_assets().await
            && validate_assets(&cached, None).is_ok()
        {
            let count = cached.list().len();
            if app.load_assets(&cached) {
                app.set_asset_source_label(format!("IndexedDB ({count})"));
                loaded_from_idb = true;
            }
        }

        // 2. Optionaler lokaler Test-Server-Fallback (/assets/... fuer wasm_screenshot.ps1)
        if !loaded_from_idb
            && let (Some(dat_bytes), Some(exe_bytes), Some(font_bytes)) = (
                fetch_asset(&window, "PINBALL.DAT").await,
                fetch_asset(&window, "Pinball.exe").await,
                fetch_asset(&window, "FONT.DAT").await,
            )
        {
            let mut mem = MemAssets::new();
            if let Ok(dat) = DatFile::parse(&dat_bytes) {
                for name in dat_sound_filenames(&dat).into_iter().flatten() {
                    if let Some(wav) = fetch_asset(&window, &name).await {
                        mem.insert(name, wav);
                    }
                }
            }
            mem.insert("PINBALL.DAT", dat_bytes);
            mem.insert("Pinball.exe", exe_bytes);
            mem.insert("FONT.DAT", font_bytes);
            if let Some(midi) = fetch_asset(&window, "PINBALL.MID").await {
                mem.insert("PINBALL.MID", midi);
            }
            app.load_assets(&mem);
        }

        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |_cc| Ok(Box::new(app))),
            )
            .await
            .expect("eframe konnte nicht starten");
    });
}
