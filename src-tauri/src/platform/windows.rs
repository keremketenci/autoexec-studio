use std::path::PathBuf;

use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

pub const GAME_PROCESS_NAME: &str = "cs2.exe";

/// Reads `HKCU\Software\Valve\Steam\SteamPath`. Steam stores it with forward slashes
/// and in lower case, which Windows accepts as is.
pub fn steam_root() -> Option<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Valve\\Steam")
        .ok()?;
    let path: String = key.get_value("SteamPath").ok()?;
    let path = PathBuf::from(path.replace('/', "\\"));
    path.is_dir().then_some(path)
}

/// Monitors attached to the desktop and the modes their driver offers (what the game's
/// resolution list is built from). Only asks Windows; nothing is changed.
pub fn displays() -> Vec<super::Display> {
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_PRIMARY_DEVICE,
        DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW,
    };
    let monitor_names = monitor_names();
    let mut out = Vec::new();
    for i in 0.. {
        // SAFETY: plain Win32 calls with zeroed structs whose size field is set
        let mut device: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut device, 0) } == 0 {
            break;
        }
        if device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
            continue;
        }
        let name = device.DeviceName;
        let mode = |n: u32| {
            let mut m: DEVMODEW = unsafe { std::mem::zeroed() };
            m.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            (unsafe { EnumDisplaySettingsW(name.as_ptr(), n, &mut m) } != 0).then_some(m)
        };
        let current = mode(ENUM_CURRENT_SETTINGS);
        let mut modes = Vec::new();
        for n in 0.. {
            let Some(m) = mode(n) else { break };
            if m.dmBitsPerPel >= 24 {
                modes.push(super::DisplayMode {
                    width: m.dmPelsWidth,
                    height: m.dmPelsHeight,
                    hz: m.dmDisplayFrequency,
                });
            }
        }
        modes.sort_by_key(|m| std::cmp::Reverse((m.width, m.height, m.hz)));
        modes.dedup();
        let gdi = wide_str(&name);
        out.push(super::Display {
            name: monitor_names
                .iter()
                .find(|(g, _)| g.eq_ignore_ascii_case(&gdi))
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| wide_str(&device.DeviceString)),
            primary: device.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
            current: current.map(|m| super::DisplayMode {
                width: m.dmPelsWidth,
                height: m.dmPelsHeight,
                hz: m.dmDisplayFrequency,
            }),
            modes,
        });
    }
    // The game counts the primary monitor first (`monitor_index` 0), like SDL
    out.sort_by_key(|d| !d.primary);
    out
}

fn wide_str(chars: &[u16]) -> String {
    let len = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
    String::from_utf16_lossy(&chars[..len])
}

/// GDI device name (`\\.\DISPLAY1`) -> monitor name from its EDID (`DELL S2721DGF`).
fn monitor_names() -> Vec<(String, String)> {
    use windows_sys::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
        QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
    };
    let mut out = Vec::new();
    let (mut n_paths, mut n_modes) = (0u32, 0u32);
    // SAFETY: buffers are sized by GetDisplayConfigBufferSizes; structs are zeroed with their
    // header size and type set before each call
    unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes) != 0 {
            return out;
        }
        let mut paths = vec![std::mem::zeroed::<DISPLAYCONFIG_PATH_INFO>(); n_paths as usize];
        let mut modes = vec![std::mem::zeroed::<DISPLAYCONFIG_MODE_INFO>(); n_modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut n_paths,
            paths.as_mut_ptr(),
            &mut n_modes,
            modes.as_mut_ptr(),
            std::ptr::null_mut(),
        ) != 0
        {
            return out;
        }
        for path in &paths[..n_paths as usize] {
            let mut source: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            let mut target: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) == 0
                && DisplayConfigGetDeviceInfo(&mut target.header) == 0
            {
                let name = wide_str(&target.monitorFriendlyDeviceName);
                if !name.is_empty() {
                    out.push((wide_str(&source.viewGdiDeviceName), name));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// Reads the local displays only.
    #[test]
    #[ignore]
    fn displays_local() {
        for d in super::displays() {
            println!("{} primary={} current={:?}", d.name, d.primary, d.current);
            let mut sizes: Vec<String> = d
                .modes
                .iter()
                .map(|m| format!("{}x{}", m.width, m.height))
                .collect();
            sizes.dedup();
            println!("  {}", sizes.join(" "));
            let hz: Vec<u32> = d
                .modes
                .iter()
                .filter(|m| m.width == 1440 && m.height == 1080)
                .map(|m| m.hz)
                .collect();
            println!("  1440x1080 Hz: {hz:?}");
        }
    }
}
