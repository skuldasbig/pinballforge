//! IndexedDB-Asset-Cache fuer den Browser (`wasm32`, Schritt J3).
//!
//! Speichert alle entpackten Originaldateien (67 Dateien, ~2,6 MB) lokal im Browser,
//! damit der Archiv-Upload (`.7z`/`.zip`) nur einmal noetig ist. Es werden niemals Daten
//! an einen Server gesendet.

/// Standard-Datenbankname in IndexedDB.
pub const DEFAULT_IDB_NAME: &str = "pinball_rs_assets";
/// Object-Store-Name fuer die einzelnen Asset-Dateien (Key = Dateiname, Value = `Uint8Array`).
pub const IDB_STORE_NAME: &str = "files";
/// Datenbank-Schema-Version.
pub const IDB_VERSION: u32 = 1;

#[cfg(target_arch = "wasm32")]
mod web_idb {
    use super::{DEFAULT_IDB_NAME, IDB_STORE_NAME, IDB_VERSION};
    use pinball_platform::{AssetSource as _, MemAssets};
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast as _, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Event, IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransaction, IdbTransactionMode,
    };

    type CbPair = (Closure<dyn FnMut(Event)>, Closure<dyn FnMut(Event)>);

    fn js_err(ctx: &str, err: JsValue) -> String {
        format!("{ctx}: {err:?}")
    }

    async fn open_db(db_name: &str) -> Result<IdbDatabase, String> {
        let window = web_sys::window().ok_or_else(|| "kein Browser-Window".to_string())?;
        let factory = window
            .indexed_db()
            .map_err(|e| js_err("indexedDB nicht zugreifbar", e))?
            .ok_or_else(|| "IndexedDB im Browser deaktiviert".to_string())?;

        let open_req: IdbOpenDbRequest = factory
            .open_with_u32(db_name, IDB_VERSION)
            .map_err(|e| js_err("IndexedDB open fehlgeschlagen", e))?;

        let upgrade_cb: Rc<RefCell<Option<Closure<dyn FnMut(Event)>>>> =
            Rc::new(RefCell::new(None));
        {
            let req_clone = open_req.clone();
            let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                if let Ok(val) = req_clone.result()
                    && let Ok(db) = val.dyn_into::<IdbDatabase>()
                    && !db.object_store_names().contains(IDB_STORE_NAME)
                {
                    let _ = db.create_object_store(IDB_STORE_NAME);
                }
            });
            open_req.set_onupgradeneeded(Some(cb.as_ref().unchecked_ref()));
            *upgrade_cb.borrow_mut() = Some(cb);
        }

        let res = await_request(open_req.unchecked_ref()).await;
        open_req.set_onupgradeneeded(None);
        *upgrade_cb.borrow_mut() = None;

        let val = res?;
        val.dyn_into::<IdbDatabase>()
            .map_err(|e| js_err("IndexedDB lieferte kein IdbDatabase", e))
    }

    async fn await_request(req: &IdbRequest) -> Result<JsValue, String> {
        let holder: Rc<RefCell<Option<CbPair>>> = Rc::new(RefCell::new(None));
        let promise = js_sys::Promise::new(&mut |resolve, reject| {
            let req_ok = req.clone();
            let holder_ok = Rc::clone(&holder);
            let reject_ok = reject.clone();
            let on_ok = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                req_ok.set_onsuccess(None);
                req_ok.set_onerror(None);
                match req_ok.result() {
                    Ok(v) => {
                        let _ = resolve.call1(&JsValue::NULL, &v);
                    }
                    Err(e) => {
                        let _ = reject_ok.call1(&JsValue::NULL, &e);
                    }
                }
                *holder_ok.borrow_mut() = None;
            });

            let req_err = req.clone();
            let holder_err = Rc::clone(&holder);
            let on_err = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                req_err.set_onsuccess(None);
                req_err.set_onerror(None);
                let err_val = req_err
                    .error()
                    .ok()
                    .flatten()
                    .map(JsValue::from)
                    .unwrap_or_else(|| JsValue::from_str("IndexedDB-Request fehlgeschlagen"));
                let _ = reject.call1(&JsValue::NULL, &err_val);
                *holder_err.borrow_mut() = None;
            });

            req.set_onsuccess(Some(on_ok.as_ref().unchecked_ref()));
            req.set_onerror(Some(on_err.as_ref().unchecked_ref()));
            *holder.borrow_mut() = Some((on_ok, on_err));
        });

        JsFuture::from(promise)
            .await
            .map_err(|e| js_err("IndexedDB-Anfrage fehlgeschlagen", e))
    }

    async fn await_transaction(tx: &IdbTransaction) -> Result<(), String> {
        type TxTriplet = (
            Closure<dyn FnMut(Event)>,
            Closure<dyn FnMut(Event)>,
            Closure<dyn FnMut(Event)>,
        );
        let holder: Rc<RefCell<Option<TxTriplet>>> = Rc::new(RefCell::new(None));
        let promise = js_sys::Promise::new(&mut |resolve, reject| {
            let tx_ok = tx.clone();
            let holder_ok = Rc::clone(&holder);
            let on_complete = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                tx_ok.set_oncomplete(None);
                tx_ok.set_onerror(None);
                tx_ok.set_onabort(None);
                let _ = resolve.call0(&JsValue::NULL);
                *holder_ok.borrow_mut() = None;
            });

            let tx_err = tx.clone();
            let holder_err = Rc::clone(&holder);
            let reject_err = reject.clone();
            let on_error = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                tx_err.set_oncomplete(None);
                tx_err.set_onerror(None);
                tx_err.set_onabort(None);
                let err_val = tx_err
                    .error()
                    .map(JsValue::from)
                    .unwrap_or_else(|| JsValue::from_str("IndexedDB-Transaktion fehlgeschlagen"));
                let _ = reject_err.call1(&JsValue::NULL, &err_val);
                *holder_err.borrow_mut() = None;
            });

            let tx_ab = tx.clone();
            let holder_ab = Rc::clone(&holder);
            let on_abort = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                tx_ab.set_oncomplete(None);
                tx_ab.set_onerror(None);
                tx_ab.set_onabort(None);
                let _ = reject.call1(
                    &JsValue::NULL,
                    &JsValue::from_str("IndexedDB-Transaktion abgebrochen"),
                );
                *holder_ab.borrow_mut() = None;
            });

            tx.set_oncomplete(Some(on_complete.as_ref().unchecked_ref()));
            tx.set_onerror(Some(on_error.as_ref().unchecked_ref()));
            tx.set_onabort(Some(on_abort.as_ref().unchecked_ref()));
            *holder.borrow_mut() = Some((on_complete, on_error, on_abort));
        });

        JsFuture::from(promise)
            .await
            .map(|_| ())
            .map_err(|e| js_err("IndexedDB-Transaktion fehlgeschlagen", e))
    }

    /// Laedt alle zwischengespeicherten Asset-Dateien aus IndexedDB (`None`, falls Cache leer).
    pub async fn load_cached_assets() -> Result<Option<MemAssets>, String> {
        load_cached_assets_from(DEFAULT_IDB_NAME).await
    }

    /// Wie [`load_cached_assets`], aber mit frei waehlbarem Datenbanknamen (fuer Tests).
    pub async fn load_cached_assets_from(db_name: &str) -> Result<Option<MemAssets>, String> {
        let db = open_db(db_name).await?;
        let tx = db
            .transaction_with_str_and_mode(IDB_STORE_NAME, IdbTransactionMode::Readonly)
            .map_err(|e| js_err("IndexedDB readonly-Transaktion", e))?;
        let store = tx
            .object_store(IDB_STORE_NAME)
            .map_err(|e| js_err("IndexedDB object_store", e))?;

        let keys_req = store
            .get_all_keys()
            .map_err(|e| js_err("IndexedDB get_all_keys", e))?;
        let vals_req = store
            .get_all()
            .map_err(|e| js_err("IndexedDB get_all", e))?;

        let keys_val = await_request(&keys_req).await?;
        let vals_val = await_request(&vals_req).await?;
        db.close();

        let keys = js_sys::Array::from(&keys_val);
        let vals = js_sys::Array::from(&vals_val);
        if keys.length() == 0 {
            return Ok(None);
        }
        if keys.length() != vals.length() {
            return Err("IndexedDB inkonsistent: Schluessel- und Wertanzahl verschieden".to_string());
        }

        let mut assets = MemAssets::new();
        for i in 0..keys.length() {
            let Some(name) = keys.get(i).as_string() else {
                continue;
            };
            let bytes = js_sys::Uint8Array::new(&vals.get(i)).to_vec();
            assets.insert(name, bytes);
        }
        if assets.list().is_empty() {
            Ok(None)
        } else {
            Ok(Some(assets))
        }
    }

    /// Speichert alle Dateien aus `assets` atomar in einer Transaktion in IndexedDB.
    pub async fn save_cached_assets(assets: &MemAssets) -> Result<(), String> {
        save_cached_assets_to(DEFAULT_IDB_NAME, assets).await
    }

    /// Wie [`save_cached_assets`], aber mit frei waehlbarem Datenbanknamen (fuer Tests).
    pub async fn save_cached_assets_to(db_name: &str, assets: &MemAssets) -> Result<(), String> {
        let db = open_db(db_name).await?;
        let tx = db
            .transaction_with_str_and_mode(IDB_STORE_NAME, IdbTransactionMode::Readwrite)
            .map_err(|e| js_err("IndexedDB readwrite-Transaktion", e))?;
        let store = tx
            .object_store(IDB_STORE_NAME)
            .map_err(|e| js_err("IndexedDB object_store", e))?;

        store
            .clear()
            .map_err(|e| js_err("IndexedDB clear vor Speichern", e))?;

        for name in assets.list() {
            let bytes = assets
                .read(&name)
                .map_err(|e| format!("Asset {name} lesen: {e}"))?;
            let arr = js_sys::Uint8Array::from(bytes.as_slice());
            store
                .put_with_key(&arr.into(), &JsValue::from_str(&name))
                .map_err(|e| js_err(&format!("IndexedDB put {name}"), e))?;
        }

        let res = await_transaction(&tx).await;
        db.close();
        res
    }

    /// Loescht alle zwischengespeicherten Asset-Dateien aus IndexedDB („Assets zuruecksetzen“).
    pub async fn clear_cached_assets() -> Result<(), String> {
        clear_cached_assets_in(DEFAULT_IDB_NAME).await
    }

    /// Wie [`clear_cached_assets`], aber mit frei waehlbarem Datenbanknamen (fuer Tests).
    pub async fn clear_cached_assets_in(db_name: &str) -> Result<(), String> {
        let db = open_db(db_name).await?;
        let tx = db
            .transaction_with_str_and_mode(IDB_STORE_NAME, IdbTransactionMode::Readwrite)
            .map_err(|e| js_err("IndexedDB readwrite-Transaktion", e))?;
        let store = tx
            .object_store(IDB_STORE_NAME)
            .map_err(|e| js_err("IndexedDB object_store", e))?;
        store
            .clear()
            .map_err(|e| js_err("IndexedDB clear", e))?;
        let res = await_transaction(&tx).await;
        db.close();
        res
    }
}

#[cfg(target_arch = "wasm32")]
pub use web_idb::{
    clear_cached_assets, clear_cached_assets_in, load_cached_assets, load_cached_assets_from,
    save_cached_assets, save_cached_assets_to,
};
