//! The signed-in user's identity, shared by the desktop and overlays.

use std::path::PathBuf;
use std::time::Instant;

/// How long [`me`] reuses what it read from the system.
const ME_TTL: std::time::Duration = std::time::Duration::from_secs(30);

/// Your name, login, host, picture.
#[derive(Clone)]
pub(crate) struct Me {
    pub(crate) name: String,
    pub(crate) login: String,
    pub(crate) host: String,
    pub(crate) picture: Option<PathBuf>,
}

/// Who you are, read from the system at most every [`ME_TTL`].
pub(crate) fn me() -> Me {
    static CACHE: std::sync::Mutex<Option<(Instant, Me)>> = std::sync::Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, me)) = cache.as_ref().filter(|(at, _)| at.elapsed() < ME_TTL) {
        return me.clone();
    }
    let me = read_me();
    *cache = Some((Instant::now(), me.clone()));
    me
}

fn read_me() -> Me {
    let uid = rustix::process::getuid().as_raw();
    let user = mandara_services::accounts::passwd_entry(uid);
    let login = user.as_ref().map(|u| u.name.clone()).or_else(|| std::env::var("USER").ok()).unwrap_or_default();
    let name = user.as_ref().map(|u| u.display.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| login.clone());
    let host = crate::widgets::system::hostname();
    let home = user.map(|u| u.home).or_else(dirs::home_dir).unwrap_or_default();
    let picture = [home.join(".face"), PathBuf::from(format!("/var/lib/AccountsService/icons/{login}"))].into_iter().find(|p| p.is_file());
    Me { name, login, host, picture }
}

/// Seconds since boot.
pub(crate) fn uptime_secs() -> Option<u64> {
    crate::widgets::system::uptime_secs()
}
