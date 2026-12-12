//! Windows Firewall: whether phones can reach us, and allowing that when the
//! user asks. Reading the rules needs no rights; changing them does, so
//! [`allow`] starts an elevated copy of the app that runs [`add_rule`].

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NetFwPolicy2, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK,
    NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC,
    NET_FW_RULE_DIR_IN,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// The argument the elevated copy is started with
pub const ALLOW_ARG: &str = "--allow-firewall";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A kind of network (domain, private or public) Windows is on right now
struct Profile {
    bit: i32,
    blocks_by_default: bool,
}

/// An inbound rule for this program: whether it allows, and on which profiles
type Rule = (bool, i32);

/// A block rule wins over any allow rule; with neither, the default applies.
fn is_blocked(active: &[Profile], rules: &[Rule]) -> bool {
    active.iter().any(|profile| {
        let covered = |allow| {
            rules
                .iter()
                .any(|&(a, on)| a == allow && on & profile.bit != 0)
        };
        covered(false) || (profile.blocks_by_default && !covered(true))
    })
}

/// Whether Windows Firewall would turn phones away. `false` if it can't tell.
/// Blocks, so not for a UI thread.
pub fn blocked() -> bool {
    // QS_FIREWALL_BLOCKED=1 pretends it does, for testing
    if std::env::var_os("QS_FIREWALL_BLOCKED").is_some_and(|v| v != "0") {
        return true;
    }
    std::env::current_exe()
        .map_err(anyhow::Error::from)
        .and_then(|exe| blocks_program(&exe))
        .unwrap_or_else(|e| {
            log::warn!("Couldn't read the firewall rules: {e}");
            false
        })
}

fn blocks_program(program: &Path) -> anyhow::Result<bool> {
    let initialised = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let result = read_rules(program);
    if initialised {
        unsafe { CoUninitialize() };
    }
    result
}

fn read_rules(program: &Path) -> anyhow::Result<bool> {
    let policy: INetFwPolicy2 =
        unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)? };

    let current = unsafe { policy.CurrentProfileTypes()? };
    let mut active = Vec::new();
    for kind in [
        NET_FW_PROFILE2_DOMAIN,
        NET_FW_PROFILE2_PRIVATE,
        NET_FW_PROFILE2_PUBLIC,
    ] {
        if current & kind.0 != 0 && unsafe { policy.get_FirewallEnabled(kind)? }.as_bool() {
            active.push(Profile {
                bit: kind.0,
                blocks_by_default: unsafe { policy.get_DefaultInboundAction(kind)? }
                    == NET_FW_ACTION_BLOCK,
            });
        }
    }

    let wanted = program.to_string_lossy().to_lowercase();
    let mut rules = Vec::new();
    let list: IEnumVARIANT = unsafe { policy.Rules()?._NewEnum()?.cast()? };
    loop {
        let mut next = [VARIANT::default()];
        let mut fetched = 0;
        unsafe { list.Next(&mut next, &mut fetched) }.ok()?;
        if fetched == 0 {
            break;
        }
        let item = unsafe { next[0].Anonymous.Anonymous.Anonymous.pdispVal.as_ref() };
        let Some(Ok(rule)) = item.map(|i| i.cast::<INetFwRule>()) else {
            continue;
        };
        // Some rules fail to answer for a property; they aren't ours
        let ours = unsafe { rule.ApplicationName() }
            .is_ok_and(|name| name.to_string().to_lowercase() == wanted);
        if ours
            && unsafe { rule.Enabled() }.is_ok_and(|e| e.as_bool())
            && unsafe { rule.Direction() }.is_ok_and(|d| d == NET_FW_RULE_DIR_IN)
        {
            let allows = unsafe { rule.Action()? } == NET_FW_ACTION_ALLOW;
            rules.push((allows, unsafe { rule.Profiles()? }));
        }
    }

    Ok(is_blocked(&active, &rules))
}

/// Ask Windows for permission and let phones on the local network in. `false`
/// if the user said no. Blocks until they have answered.
pub fn allow() -> anyhow::Result<bool> {
    let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
    let arguments = HSTRING::from(ALLOW_ARG);
    let mut run = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    if let Err(e) = unsafe { ShellExecuteExW(&mut run) } {
        if e.code() == ERROR_CANCELLED.to_hresult() {
            return Ok(false);
        }
        return Err(e.into());
    }

    let mut code = 1;
    unsafe {
        WaitForSingleObject(run.hProcess, INFINITE);
        let read = GetExitCodeProcess(run.hProcess, &mut code);
        let _ = CloseHandle(run.hProcess);
        read?;
    }
    if code != 0 {
        bail!("the firewall rule couldn't be added");
    }
    Ok(true)
}

/// Replace this program's inbound rules with one that allows the local
/// network. Run by the elevated copy.
pub fn add_rule() -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    // A block rule left by a dismissed Windows prompt would win over ours.
    // Fails when there is nothing to delete, which is fine.
    netsh(&format!(
        "advfirewall firewall delete rule name=all dir=in program=\"{}\"",
        exe.display()
    ))?;
    let added = netsh(&format!(
        "advfirewall firewall add rule name=\"Quick Share\" dir=in action=allow \
         program=\"{}\" enable=yes profile=any remoteip=localsubnet",
        exe.display()
    ))?;
    if !added {
        bail!("netsh couldn't add the rule");
    }
    Ok(())
}

/// Run netsh from the system folder: this runs elevated, so no other copy of
/// it may be picked up.
fn netsh(arguments: &str) -> anyhow::Result<bool> {
    let mut folder = [0u16; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut folder)) } as usize;
    if length == 0 || length >= folder.len() {
        return Err(anyhow!("no system folder"));
    }
    let netsh = PathBuf::from(String::from_utf16_lossy(&folder[..length])).join("netsh.exe");
    Ok(Command::new(netsh)
        .raw_arg(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?
        .success())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVATE: i32 = 2;
    const PUBLIC: i32 = 4;

    fn on(bit: i32) -> [Profile; 1] {
        [Profile {
            bit,
            blocks_by_default: true,
        }]
    }

    #[test]
    fn needs_an_allow_rule_on_the_current_network() {
        assert!(is_blocked(&on(PUBLIC), &[]));
        assert!(is_blocked(&on(PUBLIC), &[(true, PRIVATE)]));
        assert!(!is_blocked(&on(PUBLIC), &[(true, PUBLIC)]));
        // "All profiles", as Windows stores it
        assert!(!is_blocked(&on(PRIVATE), &[(true, i32::MAX)]));
        // Firewall off: no profile is listed
        assert!(!is_blocked(&[], &[]));
    }

    #[test]
    fn a_block_rule_wins() {
        assert!(is_blocked(&on(PUBLIC), &[(true, PUBLIC), (false, PUBLIC)]));
        assert!(!is_blocked(&on(PRIVATE), &[(true, PRIVATE), (false, PUBLIC)]));
    }

    /// Reads this PC's real rules; the answer depends on them.
    #[test]
    #[ignore = "depends on this PC's firewall"]
    fn report_firewall() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for program in [
            root.join("target\\release\\quickshare.exe"),
            root.join("target\\release\\no-such-program.exe"),
        ] {
            println!("{}: {:?}", program.display(), blocks_program(&program));
        }
    }
}
