//! Device tree through Configuration Manager, and the USB stack's WMI
//! notification through `wmiclnt.dll`, the way the Windows tray receives it.
//! Neither needs administrator rights. The WMI client functions have no public
//! header, so they are looked up at run time and the scan works without them.

use std::ffi::c_void;
use std::mem::{size_of_val, transmute};
use std::ptr::null_mut;
use std::sync::mpsc::Sender;
use std::thread;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_Locate_DevNodeW,
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName,
    DEVPKEY_Device_LocationPaths, DEVPKEY_Device_ProblemStatus, DEVPKEY_Device_Service, DEVPROP_TYPE_NTSTATUS,
    DEVPROP_TYPE_STRING, DEVPROP_TYPE_STRING_LIST,
};
use windows_sys::Win32::Foundation::{DEVPROPKEY, HANDLE, STATUS_INSUFFICIENT_RESOURCES};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use super::{Node, Refusal};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn property(node: u32, key: &DEVPROPKEY, buffer: &mut [u16]) -> Option<u32> {
    let (mut kind, mut bytes) = (0, size_of_val(buffer) as u32);
    // The size is in bytes, and every property read here is a string or a DWORD.
    let result = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, buffer.as_mut_ptr().cast(), &mut bytes, 0) };
    (result == CR_SUCCESS).then_some(kind)
}

/// A string property, or the first entry of a string list.
fn text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let kind = property(node, key, &mut buffer)?;
    if kind != DEVPROP_TYPE_STRING && kind != DEVPROP_TYPE_STRING_LIST {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0)?;
    String::from_utf16(&buffer[..end]).ok().filter(|s| !s.trim().is_empty())
}

fn failed(node: u32) -> bool {
    let mut status = [0u16; 2];
    property(node, &DEVPKEY_Device_ProblemStatus, &mut status) == Some(DEVPROP_TYPE_NTSTATUS)
        && (u32::from(status[1]) << 16 | u32::from(status[0])) == STATUS_INSUFFICIENT_RESOURCES as u32
}

fn locate(instance: &str) -> Option<u32> {
    let mut node = 0;
    (unsafe { CM_Locate_DevNodeW(&mut node, wide(instance).as_ptr(), 0) } == CR_SUCCESS).then_some(node)
}

/// Every present USB device, or `None` when Windows did not answer.
pub fn scan() -> Option<Vec<Node>> {
    let flags = CM_GETIDLIST_FILTER_PRESENT | CM_GETIDLIST_FILTER_ENUMERATOR;
    let usb = wide("USB");
    let mut len = 0;
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut len, usb.as_ptr(), flags) } != CR_SUCCESS || len == 0 {
        return None;
    }
    let mut ids = vec![0u16; len as usize];
    // Also fails when a device arrived in between; the next scan retries.
    if unsafe { CM_Get_Device_ID_ListW(usb.as_ptr(), ids.as_mut_ptr(), len, flags) } != CR_SUCCESS {
        return None;
    }
    let nodes = ids.split(|&c| c == 0).filter(|id| !id.is_empty()).filter_map(|id| {
        let instance = String::from_utf16(id).ok()?;
        let node = locate(&instance)?;
        Some(Node {
            location: text(node, &DEVPKEY_Device_LocationPaths)?.to_ascii_uppercase(),
            // The device's own name; the others are often "USB Composite Device".
            name: [DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_FriendlyName, DEVPKEY_Device_DeviceDesc]
                .iter()
                .find_map(|key| text(node, key))
                .unwrap_or_else(|| "USB".into()),
            hub: text(node, &DEVPKEY_Device_Service).is_some_and(|s| s.to_ascii_uppercase().starts_with("USBHUB")),
            failed: failed(node),
            instance,
        })
    });
    Some(nodes.collect())
}

/// `GUID_USB_WMI_STD_NOTIFICATION` (usbiodef.h).
const USB_NOTIFICATION: GUID = GUID::from_u128(0x4E623B20_CB14_11D1_B331_00A0C959BBD2);
/// `WMIGUID_NOTIFICATION` (wmistr.h).
const ACCESS_NOTIFICATION: u32 = 4;
/// `USB_NOTIFICATION_TYPE::InsufficentBandwidth` (usbioctl.h).
const INSUFFICIENT_BANDWIDTH: u32 = 1;

type Callback = unsafe extern "system" fn(event: *const u8, context: usize);
type OpenBlock = unsafe extern "system" fn(guid: *const GUID, access: u32, block: *mut HANDLE) -> u32;
type ReceiveNotifications =
    unsafe extern "system" fn(count: u32, blocks: *const HANDLE, callback: Callback, context: usize) -> u32;

/// Reads `WNODE_SINGLE_INSTANCE` (wmistr.h): the kind of USB notification and
/// the instance name of the hub that sent it.
fn parse(event: &[u8]) -> Option<(u32, Option<String>)> {
    const FLAG_SINGLE_INSTANCE: u32 = 2;
    let word = |at: usize| Some(u32::from_le_bytes(event.get(at..at.checked_add(4)?)?.try_into().ok()?));
    if word(44)? & FLAG_SINGLE_INSTANCE == 0 || word(60)? < 4 {
        return None;
    }
    let kind = word(word(56)? as usize)?;
    // A counted UTF-16 string: its length in bytes, then the characters.
    let name = (|| {
        let at = word(48)? as usize;
        let len = usize::from(u16::from_le_bytes(event.get(at..at.checked_add(2)?)?.try_into().ok()?));
        let units: Vec<u16> =
            event.get(at + 2..at + 2 + len)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16(&units).ok().map(|s| s.trim_end_matches('\0').to_owned()).filter(|s| !s.is_empty())
    })();
    Some((kind, name))
}

/// WMI names an instance by its device instance ID plus `_<index>`.
fn instance_id(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((id, index)) if !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()) => id,
        _ => name,
    }
}

unsafe extern "system" fn received(event: *const u8, context: usize) {
    if event.is_null() {
        return;
    }
    // The buffer starts with its own size. The context is the sender that
    // `listen` keeps alive for the duration of the call.
    let (event, refusals) = unsafe {
        let size = event.cast::<u32>().read_unaligned() as usize;
        (std::slice::from_raw_parts(event, size), &*(context as *const Sender<Refusal>))
    };
    let Some((kind, hub)) = parse(event) else { return };
    log::info!("USB notification {kind} from {hub:?}");
    if kind == INSUFFICIENT_BANDWIDTH {
        let location = hub
            .and_then(|hub| locate(instance_id(&hub)))
            .and_then(|node| text(node, &DEVPKEY_Device_LocationPaths))
            .map(|location| location.to_ascii_uppercase());
        let _ = refusals.send(Refusal { location });
    }
}

fn listen(refusals: &Sender<Refusal>) -> Result<(), String> {
    unsafe {
        let library = LoadLibraryExW(wide("wmiclnt.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return Err("wmiclnt.dll is missing".into());
        }
        let open = GetProcAddress(library, c"WmiOpenBlock".as_ptr().cast()).ok_or("WmiOpenBlock is missing")?;
        let receive = GetProcAddress(library, c"WmiReceiveNotificationsW".as_ptr().cast())
            .ok_or("WmiReceiveNotificationsW is missing")?;
        let open = transmute::<unsafe extern "system" fn() -> isize, OpenBlock>(open);
        let receive = transmute::<unsafe extern "system" fn() -> isize, ReceiveNotifications>(receive);

        let mut block: HANDLE = null_mut::<c_void>();
        let error = open(&USB_NOTIFICATION, ACCESS_NOTIFICATION, &mut block);
        if error != 0 {
            return Err(format!("WmiOpenBlock failed: {error}"));
        }
        loop {
            // Blocks until something arrives.
            let error = receive(1, &block, received, refusals as *const Sender<Refusal> as usize);
            if error != 0 {
                return Err(format!("WmiReceiveNotifications failed: {error}"));
            }
        }
    }
}

pub fn subscribe(refusals: Sender<Refusal>) {
    let spawned = thread::Builder::new().name("usb-events".into()).spawn(move || {
        if let Err(error) = listen(&refusals) {
            log::warn!("USB notifications unavailable: {error}");
        }
    });
    if let Err(error) = spawned {
        log::warn!("USB notifications unavailable: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(flags: u32, kind: u32, name: &str) -> Vec<u8> {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let data = (64 + 2 + name.len()).next_multiple_of(8);
        let mut event = vec![0u8; data + 24];
        let size = event.len() as u32;
        for (at, value) in [(0, size), (44, flags), (48, 64), (56, data as u32), (60, 24), (data, kind)] {
            event[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        event[64..66].copy_from_slice(&(name.len() as u16).to_le_bytes());
        event[66..66 + name.len()].copy_from_slice(&name);
        event
    }

    #[test]
    fn notifications_carry_their_kind_and_hub() {
        let hub = r"USB\ROOT_HUB30\5&2e6429fc&0&0_0";
        let mut bytes = event(0x8A, INSUFFICIENT_BANDWIDTH, hub);
        assert_eq!(parse(&bytes), Some((INSUFFICIENT_BANDWIDTH, Some(hub.into()))));
        assert_eq!(instance_id(hub), r"USB\ROOT_HUB30\5&2e6429fc&0&0");
        assert_eq!(instance_id(r"USB\VID_054C&PID_0DF2\ab_cd"), r"USB\VID_054C&PID_0DF2\ab_cd");

        assert_eq!(parse(&event(0x89, 1, hub)), None, "another layout");
        assert_eq!(parse(&bytes[..63]), None);
        // An unreadable name still leaves the kind.
        bytes[48..52].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&bytes), Some((INSUFFICIENT_BANDWIDTH, None)));
        bytes[56..60].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&bytes), None);
    }

    /// Reads this PC's device tree: `cargo test --lib live_usb -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_usb_devices_by_host() {
        let started = std::time::Instant::now();
        let nodes = scan().unwrap();
        println!("{} nodes in {:?}", nodes.len(), started.elapsed());
        for host in super::super::group(&nodes) {
            println!("{}", host.key);
            for device in host.devices {
                println!("  {} (gamepad {}, failed {})", device.name, device.gamepad, device.failed);
            }
        }
        let (sender, _events) = std::sync::mpsc::channel();
        let listener = thread::spawn(move || listen(&sender));
        thread::sleep(std::time::Duration::from_secs(1));
        assert!(!listener.is_finished(), "{:?}", listener.join());
    }
}
