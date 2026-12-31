//! Follow the HID and disk interfaces to the physical USB parent. The ROM
//! uses a different VID/PID and serial number but the USB port stays put.

use std::ffi::CStr;
use std::fs::File;
use std::io::Read;
use std::mem::size_of_val;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW,
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GETIDLIST_FILTER_ENUMERATOR,
    CM_GETIDLIST_FILTER_PRESENT,
    CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
    CR_BUFFER_SMALL, CR_SUCCESS, MAX_DEVICE_ID_LEN,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_InstanceId, DEVPKEY_Device_LocationPaths, DEVPROP_TYPE_STRING, DEVPROP_TYPE_STRING_LIST,
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeNameForVolumeMountPointW};
use windows_sys::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER,
};
use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOVABLE;
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::{Chip, Drive};
use crate::device::protocol::{SONY_VENDOR_ID, SUPPORTED_PRODUCT_IDS};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn first_string(buffer: &[u16]) -> Option<String> {
    let end = buffer.iter().position(|&c| c == 0)?;
    String::from_utf16(&buffer[..end]).ok().filter(|s| !s.is_empty())
}

fn usb_parent(interface: &str) -> Option<(String, String)> {
    let mut id = [0u16; MAX_DEVICE_ID_LEN as usize];
    let mut bytes = size_of_val(&id) as u32;
    let (mut kind, mut node) = (0, 0);
    // All IDs passed to Configuration Manager are NUL terminated. Property
    // buffer sizes are bytes; CM_Get_Device_IDW instead counts wide chars.
    unsafe {
        if CM_Get_Device_Interface_PropertyW(
            wide(interface).as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            id.as_mut_ptr().cast(),
            &mut bytes,
            0,
        ) != CR_SUCCESS
            || kind != DEVPROP_TYPE_STRING
            || !id.contains(&0)
            || CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) != CR_SUCCESS
        {
            return None;
        }
        loop {
            if CM_Get_Device_IDW(node, id.as_mut_ptr(), MAX_DEVICE_ID_LEN, 0) != CR_SUCCESS {
                return None;
            }
            let instance = first_string(&id)?.to_ascii_uppercase();
            // Composite interfaces (&MI_nn) include a function path that
            // differs between HID and storage. Use the whole device instead.
            if instance.starts_with(r"USB\VID_") && !instance.contains("&MI_") {
                let mut paths = [0u16; 2048];
                bytes = size_of_val(&paths) as u32;
                if CM_Get_DevNode_PropertyW(
                    node,
                    &DEVPKEY_Device_LocationPaths,
                    &mut kind,
                    paths.as_mut_ptr().cast(),
                    &mut bytes,
                    0,
                ) != CR_SUCCESS
                    || kind != DEVPROP_TYPE_STRING_LIST
                {
                    return None;
                }
                return Some((instance, first_string(&paths)?.to_ascii_uppercase()));
            }
            let mut parent = 0;
            if CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS {
                return None;
            }
            node = parent;
        }
    }
}

pub(in crate::updates) fn hid_port(path: &CStr) -> Result<String, String> {
    path.to_str().ok().and_then(usb_parent).map(|(_, port)| port).ok_or_else(|| "unavailable".into())
}

// Check the USB nodes immediately before an unattended restart. A DS5 may
// still be opening its HID interface, or a BOOTSEL disk may not be mounted.
pub(in crate::updates) fn usb_idle() -> bool {
    let flags = CM_GETIDLIST_FILTER_PRESENT | CM_GETIDLIST_FILTER_ENUMERATOR;
    let usb = wide("USB");
    let mut len = 0;
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut len, usb.as_ptr(), flags) } != CR_SUCCESS || len == 0 {
        return false;
    }
    let mut ids = vec![0u16; len as usize];
    if unsafe { CM_Get_Device_ID_ListW(usb.as_ptr(), ids.as_mut_ptr(), len, flags) } != CR_SUCCESS {
        return false;
    }
    let controllers = SUPPORTED_PRODUCT_IDS.map(|pid| format!(r"USB\VID_{SONY_VENDOR_ID:04X}&PID_{pid:04X}"));
    ids.split(|&c| c == 0).filter(|s| !s.is_empty()).all(|raw| {
        let Ok(id) = String::from_utf16(raw) else { return false };
        let id = id.to_ascii_uppercase();
        Chip::from_usb(&id).is_none() && !controllers.iter().any(|prefix| id.starts_with(prefix))
    })
}

fn disks() -> Result<Vec<String>, String> {
    let class = &GUID_DEVINTERFACE_DISK;
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    let mut len = 0;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, class, null(), flags) } != CR_SUCCESS {
        return Err("unavailable".into());
    }
    let mut paths = vec![0u16; len as usize];
    match unsafe { CM_Get_Device_Interface_ListW(class, null(), paths.as_mut_ptr(), len, flags) } {
        CR_SUCCESS => {
            Ok(paths.split(|&c| c == 0).filter(|s| !s.is_empty()).filter_map(|s| String::from_utf16(s).ok()).collect())
        }
        // A device arrived between the calls. The next poll will retry.
        CR_BUFFER_SMALL => Ok(Vec::new()),
        _ => Err("unavailable".into()),
    }
}

// Match a removable volume to its PnP disk without requesting read or write
// access to the raw device. Partition numbers differ between the two.
fn disk_number(path: &str) -> Option<(u32, u32)> {
    let handle = File::options().access_mode(0).open(path).ok()?;
    let mut number = STORAGE_DEVICE_NUMBER::default();
    let size = size_of_val(&number) as u32;
    let mut received = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle.as_raw_handle(),
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            null(),
            0,
            (&mut number as *mut STORAGE_DEVICE_NUMBER).cast(),
            size,
            &mut received,
            null_mut(),
        )
    };
    (ok != 0 && received == size).then_some((number.DeviceType, number.DeviceNumber))
}

fn removable_volume(letter: char) -> Option<String> {
    let root = wide(&format!(r"{letter}:\"));
    let mut volume = [0u16; 64];
    unsafe {
        if GetDriveTypeW(root.as_ptr()) != DRIVE_REMOVABLE
            || GetVolumeNameForVolumeMountPointW(root.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) == 0
        {
            return None;
        }
    }
    first_string(&volume)
}

fn rom_info(volume: &str) -> Option<String> {
    let mut info = String::new();
    let file = File::open(format!("{volume}INFO_UF2.TXT")).ok()?;
    file.take(1024).read_to_string(&mut info).ok()?;
    (info.len() < 1024).then_some(info)
}

pub(in crate::updates) fn detect(port: Option<&str>) -> Result<Option<Drive>, String> {
    let mut candidates = disks()?.into_iter().filter_map(|path| {
        let (instance, location) = usb_parent(&path)?;
        if port.is_some_and(|p| p != location) {
            return None;
        }
        let chip = Chip::from_usb(&instance)?;
        Some((path, instance, location, chip))
    });
    let Some((path, instance, port, chip)) = candidates.next() else { return Ok(None) };
    if candidates.next().is_some() {
        return Err("ambiguous".into());
    }
    let Some(number) = disk_number(&path) else { return Ok(None) };
    let letters = unsafe { GetLogicalDrives() };
    let mut result = None;
    for i in 0..26 {
        if letters & (1 << i) == 0 {
            continue;
        }
        let letter = char::from(b'A' + i);
        let Some(volume) = removable_volume(letter) else { continue };
        if disk_number(volume.trim_end_matches('\\')) != Some(number)
            || !rom_info(&volume).is_some_and(|text| chip.matches_info(&text))
        {
            continue;
        }
        if result.is_some() {
            return Err("ambiguous".into());
        }
        result = Some(Drive { chip, port: port.clone(), instance: instance.clone(), letter, volume });
    }
    Ok(result)
}
