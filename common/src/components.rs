//! Which parts of Windows this system still has. A trimmed image (WinPE, Server Core) lacks the audio and network services, and
//! then the bar and Settings have nothing to show for them. Each answer is read once from the registry and the file system.
use std::sync::OnceLock;

fn service_present(name: &str) -> bool {
    crate::reg::exists(&format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}"), None)
}

/// The sound stack: the Windows Audio service and its dll.
pub fn sound_present() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| service_present("Audiosrv") && std::env::var_os("SystemRoot").is_some_and(|r| std::path::Path::new(&r).join(r"System32\audiosrv.dll").is_file()))
}

/// Bluetooth: the Bluetooth Support Service.
pub fn bluetooth_present() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| service_present("BthServ"))
}

/// The network stack: any of the DHCP client, Network Location Awareness and WLAN AutoConfig services.
pub fn network_present() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| ["Dhcp", "NlaSvc", "WlanSvc"].iter().any(|s| service_present(s)))
}