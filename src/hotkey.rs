//! One event-driven global overlay shortcut, owned by the UI thread.
use std::ffi::c_void;

const MODIFIER_MASK: u32 = 0x000f;
const MOD_NOREPEAT: u32 = 0x4000;
const FIRST_ID: i32 = 0x5140;
const SECOND_ID: i32 = 0x5141;

#[link(name = "user32")]
extern "system" {
    fn RegisterHotKey(window: *mut c_void, id: i32, modifiers: u32, key: u32) -> i32;
    fn UnregisterHotKey(window: *mut c_void, id: i32) -> i32;
    fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
    fn GetKeyNameTextW(parameters: i32, text: *mut u16, capacity: i32) -> i32;
}
#[link(name = "kernel32")]
extern "system" { fn GetLastError() -> u32; }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u32,
}

impl Shortcut {
    pub fn encode(self) -> u32 { (self.modifiers & 0xffff) | (self.key << 16) }
}

pub fn default_shortcut() -> Option<Shortcut> { Some(Shortcut { modifiers: 6, key: 0x4f }) }

pub fn decode(encoded: u32) -> Result<Option<Shortcut>, String> {
    if encoded == 0 { return Ok(None); }
    let shortcut = Shortcut { modifiers: encoded & 0xffff, key: encoded >> 16 };
    validate(shortcut)?;
    Ok(Some(shortcut))
}

fn validate(shortcut: Shortcut) -> Result<(), String> {
    if shortcut.modifiers & !MODIFIER_MASK != 0 {
        return Err("Shortcut contains unsupported modifier keys.".into());
    }
    if shortcut.key == 0x1b {
        return Err("Escape cancels editing. Choose another key.".into());
    }
    if shortcut.key == 0x7b {
        return Err("F12 is reserved by Windows. Choose another key.".into());
    }
    if !supported_key(shortcut.key) {
        return Err("Choose a letter, number, navigation key or function key.".into());
    }
    if shortcut.modifiers == 0 && !function_key(shortcut.key) {
        return Err("Use Ctrl, Alt, Shift or Win with this key.".into());
    }
    Ok(())
}

fn function_key(key: u32) -> bool { matches!(key, 0x70..=0x7a | 0x7c..=0x87) }

// Explicit keyboard ranges avoid accepting mouse/gamepad events, modifiers,
// IME state controls, or reserved/unassigned virtual-key values.
fn supported_key(key: u32) -> bool {
    matches!(key,
        0x08 | 0x09 | 0x0c | 0x0d | 0x13 | 0x14 |
        0x20..=0x39 | 0x41..=0x5a | 0x5d |
        0x60..=0x7a | 0x7c..=0x87 | 0x90 | 0x91 |
        0xa6..=0xb7 | 0xba..=0xc0 | 0xdb..=0xdf | 0xe2)
}

pub fn label(shortcut: Option<Shortcut>) -> String {
    let Some(shortcut) = shortcut else { return "None".into(); };
    let mut parts = Vec::with_capacity(5);
    for (mask, name) in [(2, "Ctrl"), (1, "Alt"), (4, "Shift"), (8, "Win")] {
        if shortcut.modifiers & mask != 0 { parts.push(name.to_owned()); }
    }
    parts.push(key_label(shortcut.key));
    parts.join(" + ")
}

fn key_label(key: u32) -> String {
    if matches!(key, 0x30..=0x39 | 0x41..=0x5a) {
        return char::from_u32(key).unwrap().to_string();
    }
    if matches!(key, 0x70..=0x87) { return format!("F{}", key - 0x6f); }
    if matches!(key, 0x60..=0x69) { return format!("Num {}", key - 0x60); }
    let name = match key {
        0x08 => "Backspace", 0x09 => "Tab", 0x0c => "Clear", 0x0d => "Enter",
        0x13 => "Pause", 0x14 => "Caps Lock", 0x1b => "Esc", 0x20 => "Space",
        0x21 => "Page Up", 0x22 => "Page Down", 0x23 => "End", 0x24 => "Home",
        0x25 => "Left", 0x26 => "Up", 0x27 => "Right", 0x28 => "Down",
        0x29 => "Select", 0x2a => "Print", 0x2b => "Execute", 0x2c => "Print Screen",
        0x2d => "Insert", 0x2e => "Delete", 0x2f => "Help", 0x5d => "Menu",
        0x6a => "Num *", 0x6b => "Num +", 0x6c => "Num Separator", 0x6d => "Num -",
        0x6e => "Num .", 0x6f => "Num /", 0x90 => "Num Lock", 0x91 => "Scroll Lock",
        0xa6 => "Browser Back", 0xa7 => "Browser Forward", 0xa8 => "Browser Refresh",
        0xa9 => "Browser Stop", 0xaa => "Browser Search", 0xab => "Browser Favorites",
        0xac => "Browser Home", 0xad => "Mute", 0xae => "Volume Down", 0xaf => "Volume Up",
        0xb0 => "Next Track", 0xb1 => "Previous Track", 0xb2 => "Media Stop",
        0xb3 => "Play/Pause", 0xb4 => "Mail", 0xb5 => "Media", 0xb6 => "App 1", 0xb7 => "App 2",
        _ => "",
    };
    if !name.is_empty() { return name.into(); }
    // Windows supplies the punctuation name for the current keyboard layout.
    if matches!(key, 0xba..=0xc0 | 0xdb..=0xdf | 0xe2) {
        unsafe {
            let scan = MapVirtualKeyW(key, 4);
            let extended = if scan & 0xff00 != 0 { 1 << 24 } else { 0 };
            let mut buffer = [0u16; 64];
            let length = GetKeyNameTextW(((scan & 0xff) << 16) as i32 | extended,
                buffer.as_mut_ptr(), buffer.len() as i32);
            if length > 0 { return String::from_utf16_lossy(&buffer[..length as usize]); }
        }
        return match key {
            0xba => ";", 0xbb => "=", 0xbc => ",", 0xbd => "-", 0xbe => ".",
            0xbf => "/", 0xc0 => "`", 0xdb => "[", 0xdc => "\\", 0xdd => "]",
            0xde => "'", 0xdf => "OEM 8", 0xe2 => "OEM 102", _ => "Unknown",
        }.into();
    }
    "Unknown".into()
}

pub struct Registration {
    window: *mut c_void,
    desired: Option<Shortcut>,
    active: Option<(i32, Shortcut)>,
    next_id: i32,
}

impl Registration {
    /// The window must belong to this thread, outlive this object, and be
    /// accessed only on its owning UI thread.
    pub unsafe fn new(window: *mut c_void) -> Self {
        Self { window, desired: None, active: None, next_id: FIRST_ID }
    }

    pub fn current(&self) -> Option<Shortcut> { self.desired }

    pub fn set(&mut self, shortcut: Option<Shortcut>) -> Result<(), String> {
        if let Some(shortcut) = shortcut { validate(shortcut)?; }
        if self.active.map(|(_, active)| active) == shortcut && self.desired == shortcut {
            return Ok(());
        }
        let Some(shortcut) = shortcut else {
            self.suspend();
            self.desired = None;
            return Ok(());
        };
        let candidate_id = self.next_id;
        // Register with a different ID first: a conflict cannot remove the
        // currently working shortcut or change the stored desired binding.
        unsafe {
            if RegisterHotKey(self.window, candidate_id, shortcut.modifiers | MOD_NOREPEAT, shortcut.key) == 0 {
                let error = GetLastError();
                return Err(if error == 1409 {
                    "Shortcut is already in use. Choose another combination.".into()
                } else {
                    format!("Could not register this shortcut (Windows error {error}). Choose another combination.")
                });
            }
            if let Some((old_id, _)) = self.active { UnregisterHotKey(self.window, old_id); }
        }
        self.next_id = if candidate_id == FIRST_ID { SECOND_ID } else { FIRST_ID };
        self.active = Some((candidate_id, shortcut));
        self.desired = Some(shortcut);
        Ok(())
    }

    pub fn suspend(&mut self) {
        if let Some((id, _)) = self.active.take() {
            unsafe { UnregisterHotKey(self.window, id); }
        }
    }

    pub fn resume(&mut self) -> Result<(), String> {
        if self.active.is_some() { return Ok(()); }
        self.set(self.desired)
    }

    pub fn is_active(&self, wparam: usize, lparam: isize) -> bool {
        matches_message(self.active, wparam, lparam)
    }
}

fn matches_message(active: Option<(i32, Shortcut)>, wparam: usize, lparam: isize) -> bool {
    active.is_some_and(|(id, shortcut)| wparam == id as usize && lparam as u32 == shortcut.encode())
}

impl Drop for Registration { fn drop(&mut self) { self.suspend(); } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_encoding_round_trip() {
        let shortcut = default_shortcut().unwrap();
        assert_eq!(shortcut, Shortcut { modifiers: 6, key: 0x4f });
        assert_eq!(shortcut.encode(), 0x004f0006);
        assert_eq!(decode(shortcut.encode()).unwrap(), Some(shortcut));
        assert_eq!(decode(0).unwrap(), None);
        assert_eq!(label(Some(shortcut)), "Ctrl + Shift + O");
        assert_eq!(label(None), "None");
    }

    #[test]
    fn function_keys_can_stand_alone_but_typing_keys_cannot() {
        for key in (0x70..=0x7a).chain(0x7c..=0x87) {
            assert_eq!(decode(key << 16).unwrap(), Some(Shortcut { modifiers: 0, key }));
        }
        for key in [0x08, 0x20, 0x25, 0x30, 0x41, 0x60, 0xba] {
            assert!(decode(key << 16).is_err());
            assert!(decode(key << 16 | 2).is_ok());
        }
    }

    #[test]
    fn reserved_and_non_keyboard_keys_are_rejected() {
        for key in [0, 1, 7, 0x0a, 0x10, 0x11, 0x12, 0x1b, 0x3a,
            0x5b, 0x5c, 0x5e, 0x7b, 0x88, 0x9f, 0xa0, 0xa5, 0xb8,
            0xc1, 0xc3, 0xda, 0xe0, 0xe7, 0xff, 0x100] {
            assert!(decode(key << 16 | 2).is_err(), "key {key:#x}");
        }
        assert!(decode(0x004f4006).is_err());
        assert!(validate(Shortcut { modifiers: 2, key: 0x1004f }).is_err());
    }

    #[test]
    fn queued_events_must_match_both_current_id_and_chord() {
        let shortcut = default_shortcut().unwrap();
        let active = Some((FIRST_ID, shortcut));
        assert!(matches_message(active, FIRST_ID as usize, shortcut.encode() as isize));
        assert!(!matches_message(active, SECOND_ID as usize, shortcut.encode() as isize));
        assert!(!matches_message(active, FIRST_ID as usize, 0x00500006));
        assert!(!matches_message(active, FIRST_ID as usize, 0x004f0002));
        assert!(!matches_message(None, FIRST_ID as usize, shortcut.encode() as isize));
    }
}
