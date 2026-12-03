//! Dev tool: a virtual keyboard that stays connected and plays the keys read
//! from stdin, one per line (e.g. `h`, `space`, `enter`), so a test can type
//! into a live surface without a new device taking focus away from it.

use std::io::BufRead as _;
use std::os::fd::AsFd as _;

use wayland_client::Connection;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_seat;
use wayland_client::{Dispatch, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::{self, ZwpVirtualKeyboardManagerV1},
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};

struct State;
impl Dispatch<wayland_client::protocol::wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wayland_client::protocol::wl_registry::WlRegistry, _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(_: &mut Self, _: &wl_seat::WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for State {
    fn event(_: &mut Self, _: &ZwpVirtualKeyboardManagerV1, _: zwp_virtual_keyboard_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<ZwpVirtualKeyboardV1, ()> for State {
    fn event(_: &mut Self, _: &ZwpVirtualKeyboardV1, _: wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

fn main() -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=8, ()).map_err(|e| format!("wl_seat: {e}"))?;
    let manager: ZwpVirtualKeyboardManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|e| format!("virtual keyboard: {e}"))?;
    let kb = manager.create_virtual_keyboard(&seat, &qh, ());
    let keymap = "xkb_keymap {\n  xkb_keycodes { include \"evdev+aliases(qwerty)\" };\n  xkb_types { include \"complete\" };\n  xkb_compat { include \"complete\" };\n  xkb_symbols { include \"pc+us+inet(evdev)\" };\n};\0";
    let fd = rustix::fs::memfd_create("mandara-vkey-feed", rustix::fs::MemfdFlags::CLOEXEC).map_err(|e| e.to_string())?;
    let mut file = std::fs::File::from(fd);
    std::io::Write::write_all(&mut file, keymap.as_bytes()).map_err(|e| e.to_string())?;
    kb.keymap(1, file.as_fd(), keymap.len() as u32);
    let mut state = State;
    queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
    println!("ready");
    let mut t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(0);
    for line in std::io::stdin().lock().lines() {
        let name = line.map_err(|e| e.to_string())?;
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let code = mandara_services::clipboard::keyboard::key_code(name).ok_or(format!("unknown key {name:?}"))?;
        kb.key(t, code, 1);
        kb.key(t + 1, code, 0);
        t += 2;
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        let _ = conn.flush();
    }
    kb.destroy();
    Ok(())
}
