//! Tiny platform bridge: console logging, persistent storage, URL query
//! parameters, theme/motion queries and share/clipboard. On the web these call
//! functions registered by the `robots` miniquad JS plugin in web/index.html;
//! natively they use stdout, files under ~/.local/share/robots-rush/ and env vars.

#[cfg(target_arch = "wasm32")]
mod imp {
    use std::sync::Mutex;

    static PENDING_ACTIONS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

    /// Receive an accessibility button activation from JS (exported from wasm).
    #[no_mangle]
    pub extern "C" fn robots_action(code: i32, arg: i32) {
        if let Ok(mut q) = PENDING_ACTIONS.lock() {
            q.push((code, arg));
        }
    }

    /// Hidden accessibility button focus (code, arg); code 0 = nothing focused.
    static FOCUS: Mutex<(i32, i32)> = Mutex::new((0, 0));

    /// JS reports focus/blur on the hidden accessibility buttons (exported from wasm).
    #[no_mangle]
    pub extern "C" fn robots_focus(code: i32, arg: i32) {
        if let Ok(mut f) = FOCUS.lock() {
            *f = (code, arg);
        }
    }

    pub fn focused() -> Option<(i32, i32)> {
        FOCUS.lock().ok().map(|f| *f).filter(|f| f.0 != 0)
    }

    pub fn coarse_pointer() -> bool {
        unsafe { robots_coarse_pointer() != 0 }
    }

    pub fn light_theme() -> bool {
        unsafe { robots_theme() != 0 }
    }

    pub fn reduced_motion() -> bool {
        unsafe { robots_reduced_motion() != 0 }
    }

    pub fn take_actions() -> Vec<(i32, i32)> {
        PENDING_ACTIONS
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    #[link(wasm_import_module = "env")]
    extern "C" {
        fn robots_log(ptr: *const u8, len: u32);
        fn robots_store_set(kptr: *const u8, klen: u32, vptr: *const u8, vlen: u32);
        fn robots_store_get(kptr: *const u8, klen: u32, buf: *mut u8, buf_len: u32) -> i32;
        fn robots_query_int(kptr: *const u8, klen: u32) -> i32;
        fn robots_query_str(kptr: *const u8, klen: u32, buf: *mut u8, buf_len: u32) -> i32;
        fn robots_share(ptr: *const u8, len: u32);
        fn robots_ready();
        fn robots_sync(ptr: *const u8, len: u32);
        fn robots_coarse_pointer() -> i32;
        fn robots_theme() -> i32;
        fn robots_reduced_motion() -> i32;
    }

    /// Lets the JS plugin loader verify the plugin is used by this crate.
    #[no_mangle]
    pub extern "C" fn robots_crate_version() -> u32 {
        1
    }

    pub fn log(s: &str) {
        unsafe { robots_log(s.as_ptr(), s.len() as u32) }
    }

    pub fn store_set(key: &str, val: &str) {
        unsafe { robots_store_set(key.as_ptr(), key.len() as u32, val.as_ptr(), val.len() as u32) }
    }

    pub fn store_get(key: &str) -> Option<String> {
        let mut buf = vec![0u8; 256];
        let n = unsafe { robots_store_get(key.as_ptr(), key.len() as u32, buf.as_mut_ptr(), buf.len() as u32) };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }

    pub fn query_int(key: &str) -> Option<i32> {
        let v = unsafe { robots_query_int(key.as_ptr(), key.len() as u32) };
        (v >= 0).then_some(v)
    }

    pub fn query_str(key: &str) -> Option<String> {
        let mut buf = vec![0u8; 128];
        let n = unsafe { robots_query_str(key.as_ptr(), key.len() as u32, buf.as_mut_ptr(), buf.len() as u32) };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }

    pub fn share(text: &str) {
        unsafe { robots_share(text.as_ptr(), text.len() as u32) }
    }

    pub fn ready() {
        unsafe { robots_ready() }
    }

    pub fn sync(json: &str) {
        unsafe { robots_sync(json.as_ptr(), json.len() as u32) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::path::PathBuf;

    fn store_path(key: &str) -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("robots-rush").join(format!("{key}.txt"))
    }

    pub fn log(s: &str) {
        println!("{s}");
    }

    pub fn store_set(key: &str, val: &str) {
        let p = store_path(key);
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, val);
    }

    pub fn store_get(key: &str) -> Option<String> {
        std::fs::read_to_string(store_path(key)).ok()
    }

    /// `ROBOTS_DEBUG=1`, `ROBOTS_SEED=42`, etc.
    pub fn query_int(key: &str) -> Option<i32> {
        std::env::var(format!("ROBOTS_{}", key.to_uppercase()))
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &i32| *v >= 0)
    }

    pub fn query_str(key: &str) -> Option<String> {
        std::env::var(format!("ROBOTS_{}", key.to_uppercase())).ok()
    }

    pub fn share(text: &str) {
        println!("{text}");
    }

    pub fn ready() {}

    pub fn sync(_json: &str) {}

    pub fn take_actions() -> Vec<(i32, i32)> {
        Vec::new()
    }

    pub fn focused() -> Option<(i32, i32)> {
        None
    }

    pub fn coarse_pointer() -> bool {
        false
    }

    pub fn light_theme() -> bool {
        std::env::var("ROBOTS_THEME").is_ok_and(|v| v.eq_ignore_ascii_case("light"))
    }

    pub fn reduced_motion() -> bool {
        std::env::var("ROBOTS_REDUCED_MOTION").is_ok_and(|v| v == "1")
    }
}

pub use imp::{
    coarse_pointer, focused, light_theme, log, query_int, query_str, ready, reduced_motion, share,
    store_get, store_set, sync, take_actions,
};
