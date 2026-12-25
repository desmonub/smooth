//! Batteries of controllers, mice, keyboards and headphones. Four places know about them: Bluetooth,
//! the Xbox driver, the reports of PlayStation pads, and Logitech devices, which answer when asked.
//! Nothing is ever changed on a device.
use crate::{util, Post};
use smooth_core::devices::{self, Charge, Device, Kind};
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;
use windows::Win32::UI::Input::XboxController::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// Somebody wants to see them, or no longer does. In between nothing is read.
    Watch(bool),
    /// Read them now.
    Look,
    /// Never ask a device anything, or ask those that only tell when asked.
    ListenOnly(bool),
    /// Something was plugged in or switched on; it needs a moment to come up.
    Came,
}

/// Batteries do not change quickly, and every reading wakes a few devices.
const EVERY: Duration = Duration::from_secs(5 * 60);

pub fn start(post: Post<Vec<Device>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    util::thread("batteries", move || {
        let mut told = false;
        let mut watch = false;
        let mut listen = false;
        let mut last = None;
        let mut logitech = Logitech::default();
        loop {
            let cmd = if watch { rx.recv_timeout(EVERY) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match cmd {
                Err(RecvTimeoutError::Disconnected) => break,
                Ok(Cmd::Watch(on)) => {
                    let begins = on && !watch;
                    watch = on;
                    if !begins {
                        continue;
                    }
                    if !told {
                        told = true;
                        announce(own.clone());
                    }
                }
                Ok(Cmd::ListenOnly(on)) => {
                    listen = on;
                    logitech = Logitech::default();
                    if !watch {
                        continue;
                    }
                }
                Ok(Cmd::Came) if !watch => continue,
                Ok(Cmd::Came) => {
                    // One device is several to Windows, so the word comes several times.
                    std::thread::sleep(Duration::from_millis(1500));
                    while let Ok(c) = rx.try_recv() {
                        match c {
                            Cmd::Watch(on) => watch = on,
                            Cmd::ListenOnly(on) => listen = on,
                            _ => {}
                        }
                    }
                }
                Ok(Cmd::Look) | Err(RecvTimeoutError::Timeout) => {}
            }
            let all = read((!listen).then_some(&mut logitech));
            if last.as_ref() != Some(&all) {
                last = Some(all.clone());
                post(all);
            }
        }
    });
    tx
}

/// Let Windows say when a device comes or goes.
fn announce(tx: Sender<Cmd>) {
    unsafe extern "system" fn came(_: HCMNOTIFICATION, context: *const core::ffi::c_void, what: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
        if what == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL || what == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL {
            let _ = unsafe { &*(context as *const Sender<Cmd>) }.send(Cmd::Came);
        }
        ERROR_SUCCESS.0
    }
    let mut filter = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, ..Default::default() };
    filter.u.DeviceInterface.ClassGuid = GUID_DEVINTERFACE_HID;
    let mut handle = HCMNOTIFICATION::default();
    // Both live as long as the program.
    let context = Box::into_raw(Box::new(tx));
    unsafe {
        let _ = CM_Register_Notification(&filter, Some(context as *const _), Some(came), &mut handle);
    }
}

/// Without `logitech` nothing is sent to any device.
fn read(logitech: Option<&mut Logitech>) -> Vec<Device> {
    let mut all: Vec<Device> = crate::net::paired()
        .into_iter()
        .filter(|d| d.connected)
        .filter_map(|d| Some(Device { ids: vec![d.id], kind: d.kind.or_by_name(&d.name), name: d.name, charge: Charge { level: d.battery?, rough: false, charging: false } }))
        .collect();
    let paths = hid_paths();
    all.extend(xbox(&all));
    all.extend(playstation(&paths));
    all.extend(logitech.into_iter().flat_map(|l| l.read(&paths)));
    devices::merge(all)
}

/// Windows does not say which pad is which, so one that is already there by its name is left out.
fn xbox(known: &[Device]) -> Vec<Device> {
    let named = known.iter().filter(|d| d.kind == Kind::Pad && d.name.to_lowercase().contains("xbox")).count();
    let pads = (0..XUSER_MAX_COUNT).filter_map(|n| {
        let mut b = XINPUT_BATTERY_INFORMATION::default();
        let ok = unsafe { XInputGetBatteryInformation(n, BATTERY_DEVTYPE_GAMEPAD, &mut b) } == ERROR_SUCCESS.0;
        let on_battery = b.BatteryType == BATTERY_TYPE_ALKALINE || b.BatteryType == BATTERY_TYPE_NIMH;
        // The number of its player is all that tells these apart.
        (ok && on_battery).then(|| Device { ids: vec![format!("xinput:{n}")], name: "Xbox Controller".into(), kind: Kind::Pad, charge: devices::xbox(b.BatteryLevel.0) })
    });
    pads.skip(named).collect()
}

/// The paths of everything that speaks HID, in small letters.
fn hid_paths() -> Vec<String> {
    unsafe {
        let mut len = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVINTERFACE_HID, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_HID, None, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        b.split(|c| *c == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf16_lossy(p).to_lowercase()).collect()
    }
}
/// Maker and product; over Bluetooth they are written differently.
fn ids(path: &str) -> Option<(u16, u16)> {
    let after = |keys: [&str; 2], len: usize| {
        let (k, at) = keys.iter().find_map(|k| Some((k, path.find(k)?)))?;
        let from = at + k.len();
        // Before the number over Bluetooth stands where it comes from: `vid&0002054c`.
        let from = if k.ends_with('&') && len == 8 { from + 4 } else { from };
        u16::from_str_radix(path.get(from..from + 4)?, 16).ok()
    };
    Some((after(["vid_", "vid&"], 8)?, after(["pid_", "pid&"], 4)?))
}

struct Hid {
    file: HANDLE,
    event: HANDLE,
    page: u16,
    input: usize,
    output: usize,
}
impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.file);
            let _ = CloseHandle(self.event);
        }
    }
}
impl Hid {
    fn open(path: &str, write: bool) -> Option<Hid> {
        unsafe {
            let access = if write { GENERIC_READ | GENERIC_WRITE } else { GENERIC_READ };
            let file = CreateFileW(&HSTRING::from(path), access.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None).ok()?;
            let mut h = Hid { file, event: HANDLE::default(), page: 0, input: 0, output: 0 };
            h.event = CreateEventW(None, true, false, None).ok()?;
            let mut data = PHIDP_PREPARSED_DATA::default();
            if !HidD_GetPreparsedData(file, &mut data) {
                return None;
            }
            let mut caps = HIDP_CAPS::default();
            let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
            let _ = HidD_FreePreparsedData(data);
            (h.page, h.input, h.output) = (caps.UsagePage, caps.InputReportByteLength as usize, caps.OutputReportByteLength as usize);
            ok.then_some(h)
        }
    }
    /// Wait for what was started, but not forever. The buffer has to outlive this call, whatever happens.
    fn finish(&self, over: &OVERLAPPED, begun: Result<()>, wait: Duration) -> Option<usize> {
        unsafe {
            if begun.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
                return None;
            }
            if WaitForSingleObject(self.event, wait.as_millis() as u32) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.file, Some(over));
            }
            let mut n = 0;
            // After a cancel this returns once the system has let go of the buffer.
            GetOverlappedResult(self.file, over, &mut n, true).ok()?;
            Some(n as usize)
        }
    }
    fn read(&self, wait: Duration) -> Option<Vec<u8>> {
        let mut b = vec![0u8; self.input];
        let mut over = OVERLAPPED { hEvent: self.event, ..Default::default() };
        let begun = unsafe { ReadFile(self.file, Some(&mut b), None, Some(&mut over)) };
        let n = self.finish(&over, begun, wait)?;
        b.truncate(n);
        Some(b)
    }
    fn write(&self, b: &[u8]) -> bool {
        let mut over = OVERLAPPED { hEvent: self.event, ..Default::default() };
        let begun = unsafe { WriteFile(self.file, Some(b), None, Some(&mut over)) };
        self.finish(&over, begun, Duration::from_millis(300)).is_some()
    }
}

/// How a report of a pad is read.
type Parse = fn(&[u8]) -> Option<Charge>;
/// These send their state all the time, so one report is enough.
fn playstation(paths: &[String]) -> Vec<Device> {
    let mut out = vec![];
    for p in paths {
        let (name, parse): (_, Parse) = match ids(p) {
            Some((0x054c, 0x0ce6)) => ("DualSense", devices::dualsense),
            Some((0x054c, 0x0df2)) => ("DualSense Edge", devices::dualsense),
            Some((0x054c, 0x05c4 | 0x09cc)) => ("DualShock 4", devices::dualshock),
            _ => continue,
        };
        // Generic desktop: the pad itself, and not its touchpad or its sound.
        let charge = Hid::open(p, false).filter(|h| h.page == 1).and_then(|h| parse(&h.read(Duration::from_millis(200))?));
        out.extend(charge.map(|charge| Device { ids: vec![p.clone()], name: name.into(), kind: Kind::Pad, charge }));
    }
    out
}

/// What was learned about a device does not have to be asked again.
struct Known {
    name: String,
    kind: Kind,
    /// How it tells about its battery, and where that is in its table.
    feature: u16,
    index: u8,
    charge: Charge,
    at: Instant,
}
#[derive(Default)]
struct Logitech {
    known: HashMap<(String, u8), Known>,
}

/// Our mark on a question, so that answers meant for other programs are left alone.
const MARK: u8 = 0x0b;
/// A mouse that sleeps does not answer. For this long the last answer counts.
const ASLEEP: Duration = Duration::from_secs(3 * 60 * 60);

impl Logitech {
    fn read(&mut self, paths: &[String]) -> Vec<Device> {
        self.known.retain(|k, d| paths.contains(&k.0) && d.at.elapsed() < ASLEEP);
        for p in paths {
            let Some((0x046d, product)) = ids(p) else { continue };
            // Their own page, and the long kind of report.
            let Some(h) = Hid::open(p, true).filter(|h| h.page >= 0xff00 && h.output == 20 && h.input == 20) else { continue };
            // A receiver has up to six devices behind it, anything else is the device itself.
            let slots = if product >> 8 == 0xc5 { 1..=6 } else { 0xff..=0xff };
            for slot in slots {
                let key = (p.clone(), slot);
                match self.known.get_mut(&key) {
                    Some(d) => {
                        if let Some(c) = charge(&h, slot, d.feature, d.index) {
                            (d.charge, d.at) = (c, Instant::now());
                        }
                    }
                    None => {
                        if let Some(d) = meet(&h, slot) {
                            self.known.insert(key, d);
                        }
                    }
                }
            }
        }
        self.known.iter().map(|((path, slot), d)| Device { ids: vec![format!("{path}#{slot}")], name: d.name.clone(), kind: d.kind, charge: d.charge }).collect()
    }
}
fn charge(h: &Hid, slot: u8, feature: u16, index: u8) -> Option<Charge> {
    devices::logitech(feature, &ask(h, slot, index, devices::logitech_call(feature), &[])?)
}
/// Where a feature is in the table of a device; 0 is the table itself, so it means there is none.
fn feature(h: &Hid, slot: u8, id: u16) -> Option<u8> {
    ask(h, slot, 0, 0, &id.to_be_bytes()).map(|a| a[0]).filter(|i| *i != 0)
}
fn meet(h: &Hid, slot: u8) -> Option<Known> {
    // The first question also finds out whether anybody is there.
    let names = feature(h, slot, 0x0005)?;
    let (feature, index) = devices::LOGITECH.iter().find_map(|f| Some((*f, feature(h, slot, *f)?)))?;
    let charge = charge(h, slot, feature, index)?;
    let len = ask(h, slot, names, 0, &[])?[0].min(64);
    let mut name = vec![];
    while name.len() < len as usize {
        name.extend(ask(h, slot, names, 1, &[name.len() as u8])?);
    }
    name.truncate(len as usize);
    let kind = ask(h, slot, names, 2, &[]).map_or(Kind::Other, |a| devices::logitech_kind(a[0]));
    let name = String::from_utf8_lossy(&name).trim_matches(['\0', ' ']).to_string();
    Some(Known { name, kind, feature, index, charge, at: Instant::now() })
}
/// One question and its answer.
fn ask(h: &Hid, slot: u8, index: u8, call: u8, with: &[u8]) -> Option<[u8; 16]> {
    let mut q = [0u8; 20];
    q[..4].copy_from_slice(&[0x11, slot, index, call << 4 | MARK]);
    q[4..4 + with.len()].copy_from_slice(with);
    if !h.write(&q) {
        return None;
    }
    let end = Instant::now() + Duration::from_millis(250);
    loop {
        let r = h.read(end.checked_duration_since(Instant::now())?)?;
        match r[..] {
            [0x11, s, 0xff, i, c, ..] if (s, i, c) == (slot, index, q[3]) => return None,
            [0x11, s, i, c, ..] if (s, i, c) == (slot, index, q[3]) && r.len() == 20 => return r[4..].try_into().ok(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_who_made_it() {
        assert_eq!(ids(r"\\?\hid#vid_046d&pid_c547&mi_02&col02#7&118bb5c2&0&0001#{4d1e55b2}"), Some((0x046d, 0xc547)));
        assert_eq!(ids(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#8&1&0&0000#{4d1e55b2}"), Some((0x054c, 0x0ce6)));
        assert_eq!(ids(r"\\?\hid#converteddevice&col01#5&1"), None);
        assert_eq!(ids("vid_04"), None);
    }
    /// Shows what is found on this computer: `cargo test -p smooth-platform batteries -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs devices"]
    fn batteries_of_this_computer() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let mut l = Logitech::default();
        for _ in 0..2 {
            let t = Instant::now();
            let all = read(Some(&mut l));
            println!("{:?}", t.elapsed());
            for d in &all {
                println!("  {d:?}");
            }
            assert!(!all.is_empty());
        }
    }
}
