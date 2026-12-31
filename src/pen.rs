//! Draw samples two modifier flags only while the adapter owns desktop
//! output. No keyboard hooks or key events. Preview uses the window's flags.
use anyhow::Result;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lift {
    #[default]
    None,
    Shift,
    Control,
}

impl Lift {
    pub fn from_keys(shift: bool, control: bool) -> Self {
        if control {
            Self::Control
        } else if shift {
            Self::Shift
        } else {
            Self::None
        }
    }
}

pub struct Keys {
    #[cfg(target_os = "linux")]
    x11: (x11rb::rust_connection::RustConnection, u32),
}

impl Keys {
    pub fn open() -> Result<Self> {
        #[cfg(target_os = "linux")]
        let x11 = {
            use x11rb::connection::Connection;
            let (connection, screen) = x11rb::connect(None)?;
            let root = connection.setup().roots[screen].root;
            (connection, root)
        };
        let keys = Self {
            #[cfg(target_os = "linux")]
            x11,
        };
        keys.read()?;
        Ok(keys)
    }

    #[cfg(windows)]
    pub fn read(&self) -> Result<Lift> {
        use winsafe::{GetAsyncKeyState, co::VK};
        Ok(Lift::from_keys(
            GetAsyncKeyState(VK::SHIFT),
            GetAsyncKeyState(VK::CONTROL),
        ))
    }

    #[cfg(target_os = "macos")]
    pub fn read(&self) -> Result<Lift> {
        use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID};
        let flags = CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState);
        Ok(Lift::from_keys(
            flags.contains(CGEventFlags::MaskShift),
            flags.contains(CGEventFlags::MaskControl),
        ))
    }

    #[cfg(target_os = "linux")]
    pub fn read(&self) -> Result<Lift> {
        use x11rb::protocol::xproto::{ConnectionExt, KeyButMask};
        let (connection, root) = &self.x11;
        let state = connection.query_pointer(*root)?.reply()?.mask;
        Ok(Lift::from_keys(
            state.contains(KeyButMask::SHIFT),
            state.contains(KeyButMask::CONTROL),
        ))
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    pub fn read(&self) -> Result<Lift> {
        anyhow::bail!("Draw modifier keys are unavailable on this platform.")
    }
}
