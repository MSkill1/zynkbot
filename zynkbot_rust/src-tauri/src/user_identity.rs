/// User Identity Management
///
/// Manages persistent user and device identities across devices:
/// - user_id: Identifies a USER across all their devices (for memory sync)
/// - device_id: Identifies a specific DEVICE (for file sharing)
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;
use serde::{Serialize, Deserialize};
use hostname;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserIdentity {
    pub user_id: String,
    pub device_id: String,
    pub user_id_file: String,
    pub device_id_file: String,
}

pub struct IdentityManager {
    base_path: PathBuf,
    user_id_file: PathBuf,
    device_id_file: PathBuf,
    device_name_file: PathBuf,
    current_session_file: PathBuf,
}

impl IdentityManager {
    /// Create a new identity manager with the specified base path
    pub fn new(base_path: Option<PathBuf>) -> Self {
        let base = base_path.unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        });

        Self {
            user_id_file: base.join(".zynk_user_id"),
            device_id_file: base.join(".zynk_device_id"),
            device_name_file: base.join(".zynk_device_name"),
            current_session_file: base.join(".zynk_current_session"),
            base_path: base,
        }
    }

    /// The name the user chose for this device, if any — set once via the pairing-time
    /// prompt, changeable any time after from the sync panel. None means "no custom name
    /// yet, use the hostname/Android-XXXX default from get_device_name()".
    pub fn get_custom_device_name(&self) -> Option<String> {
        let raw = fs::read_to_string(&self.device_name_file).ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
    }

    pub fn has_custom_device_name(&self) -> bool {
        self.get_custom_device_name().is_some()
    }

    /// The conversation thread hands-free ("Hey Zynk") turns continue. The app records
    /// the thread it has on screen here whenever that changes (new chat, resumed chat,
    /// fresh launch), so a voice follow-up has the earlier turns behind it instead of
    /// starting a new thread per question. None until the app has run once.
    pub fn get_current_session_id(&self) -> Option<String> {
        let raw = fs::read_to_string(&self.current_session_file).ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
    }

    pub fn set_current_session_id(&self, session_id: &str) -> Result<(), String> {
        let trimmed = session_id.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 80 {
            return Err("Session id must be 1-80 characters".to_string());
        }
        fs::write(&self.current_session_file, trimmed)
            .map_err(|e| format!("Failed to write current session: {}", e))
    }

    /// Persist a user-chosen device name. Trimmed; rejects empty/oversized input so a
    /// stray client bug can't silently blank the name other devices display.
    pub fn set_device_name(&self, name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Device name must not be empty".to_string());
        }
        if trimmed.chars().count() > 40 {
            return Err("Device name must be 40 characters or fewer".to_string());
        }
        fs::write(&self.device_name_file, trimmed)
            .map_err(|e| format!("Failed to write device name: {}", e))?;
        Ok(())
    }

    /// Get or create user_id
    pub fn get_or_create_user_id(&self) -> Result<String, String> {
        if self.user_id_file.exists() {
            if let Ok(user_id) = fs::read_to_string(&self.user_id_file) {
                let trimmed = user_id.trim();
                if !trimmed.is_empty() {
                    return Ok(trimmed.to_string());
                }
            }
        }

        // Create new user identity
        let user_id = Uuid::new_v4().to_string();
        fs::write(&self.user_id_file, &user_id)
            .map_err(|e| format!("Failed to write user_id: {}", e))?;

        // Create info file
        self.create_info_file()?;

        Ok(user_id)
    }

    /// Get or create device_id
    pub fn get_or_create_device_id(&self) -> Result<String, String> {
        if self.device_id_file.exists() {
            if let Ok(device_id) = fs::read_to_string(&self.device_id_file) {
                let trimmed = device_id.trim();
                if !trimmed.is_empty() {
                    return Ok(trimmed.to_string());
                }
            }
        }

        // Create new device identity
        let device_id = Uuid::new_v4().to_string();
        fs::write(&self.device_id_file, &device_id)
            .map_err(|e| format!("Failed to write device_id: {}", e))?;

        Ok(device_id)
    }

    /// Set user_id manually (for device syncing via code)
    pub fn set_user_id(&self, user_id: &str) -> Result<(), String> {
        fs::write(&self.user_id_file, user_id)
            .map_err(|e| format!("Failed to write user_id: {}", e))?;
        Ok(())
    }

    /// Get complete identity information
    pub fn get_identity(&self) -> Result<UserIdentity, String> {
        Ok(UserIdentity {
            user_id: self.get_or_create_user_id()?,
            device_id: self.get_or_create_device_id()?,
            user_id_file: self.user_id_file.to_string_lossy().to_string(),
            device_id_file: self.device_id_file.to_string_lossy().to_string(),
        })
    }

    /// Reset device_id only (new device, same user)
    #[allow(dead_code)]
    pub fn reset_device_only(&self) -> Result<String, String> {
        let new_device_id = Uuid::new_v4().to_string();
        fs::write(&self.device_id_file, &new_device_id)
            .map_err(|e| format!("Failed to write device_id: {}", e))?;
        Ok(new_device_id)
    }

    /// Reset both user_id and device_id (completely new identity)
    #[allow(dead_code)]
    pub fn reset_all(&self) -> Result<(String, String), String> {
        let new_user_id = Uuid::new_v4().to_string();
        let new_device_id = Uuid::new_v4().to_string();

        fs::write(&self.user_id_file, &new_user_id)
            .map_err(|e| format!("Failed to write user_id: {}", e))?;
        fs::write(&self.device_id_file, &new_device_id)
            .map_err(|e| format!("Failed to write device_id: {}", e))?;

        Ok((new_user_id, new_device_id))
    }

    /// Create explanatory info file
    fn create_info_file(&self) -> Result<(), String> {
        let info_file = self.base_path.join(".zynk_user_info.txt");
        if info_file.exists() {
            return Ok(());
        }

        let info_text = "\
ZYNKBOT USER IDENTITY
====================

Your user_id (in .zynk_user_id) identifies YOU across all your devices.
- Same user_id = Your devices sync memories automatically
- Different user_id = Different person, can share files via ZynkLink

To link a new device to your account:
1. Copy .zynk_user_id from one of your devices
2. Paste it to the new device
3. Restart Zynkbot

To share with another person:
- Let them keep their own .zynk_user_id
- Use ZynkLink to share specific folders
";

        fs::write(&info_file, info_text)
            .map_err(|e| format!("Failed to write info file: {}", e))?;

        Ok(())
    }
}

/// Global identity manager instance
static IDENTITY_MANAGER: once_cell::sync::Lazy<IdentityManager> =
    once_cell::sync::Lazy::new(|| {
        // On Android, dirs::config_dir() returns a path outside the writable files/
        // directory, causing every launch to generate a new random UUID fallback.
        // Use get_app_data_dir() instead, which resolves to $HOME/files/zynkbot.
        #[cfg(target_os = "android")]
        let identity_base = crate::db::get_app_data_dir();

        #[cfg(not(target_os = "android"))]
        let identity_base = {
            let config_dir = dirs::config_dir()
                .unwrap_or_else(|| {
                    eprintln!("[Identity] WARNING: Could not get config dir, using home");
                    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
                })
                .join("Zynkbot");
            if !config_dir.exists() {
                let _ = std::fs::create_dir_all(&config_dir);
            }
            config_dir
        };

        println!("[Identity] Looking for user identity files in: {:?}", identity_base);
        IdentityManager::new(Some(identity_base))
    });

/// Get or create user_id
pub fn get_user_id() -> Result<String, String> {
    IDENTITY_MANAGER.get_or_create_user_id()
}

/// Get or create device_id
pub fn get_device_id() -> Result<String, String> {
    IDENTITY_MANAGER.get_or_create_device_id()
}

/// Get complete identity
pub fn get_identity() -> Result<UserIdentity, String> {
    IDENTITY_MANAGER.get_identity()
}

/// Set user_id manually
pub fn set_user_id(user_id: &str) -> Result<(), String> {
    IDENTITY_MANAGER.set_user_id(user_id)
}

/// Reset both user_id and device_id (completely new identity)
pub fn reset_all_identity() -> Result<(String, String), String> {
    IDENTITY_MANAGER.reset_all()
}

/// The name shown for this device on the sync network: the user's custom name if one
/// has been set, else the same hostname/Android-XXXX default as before.
pub fn get_device_name() -> String {
    IDENTITY_MANAGER.get_custom_device_name().unwrap_or_else(default_device_name)
}

pub fn has_custom_device_name() -> bool {
    IDENTITY_MANAGER.has_custom_device_name()
}

/// The thread hands-free turns continue (see IdentityManager::get_current_session_id).
pub fn get_current_session_id() -> Option<String> {
    IDENTITY_MANAGER.get_current_session_id()
}

pub fn set_current_session_id(session_id: &str) -> Result<(), String> {
    IDENTITY_MANAGER.set_current_session_id(session_id)
}

/// Persist a user-chosen device name and push it to the running sync service (if any)
/// so already-open connections use it immediately, with no restart.
pub fn set_device_name(name: &str) -> Result<(), String> {
    IDENTITY_MANAGER.set_device_name(name)?;
    // The running sync service owns a copy of the identity; keep it current.
    if let Ok(guard) = crate::ZYNKSYNC_SERVICE.try_lock() {
        if let Some(svc) = guard.as_ref() { svc.set_device_name(&get_device_name()); }
    }
    Ok(())
}

/// Falls back to "Android-XXXX" when hostname::get() returns "localhost" (always the case on Android).
fn default_device_name() -> String {
    let raw = hostname::get()
        .map(|h| h.to_string_lossy().to_string())
        .unwrap_or_default();
    if raw.is_empty() || raw == "localhost" {
        let device_id = get_device_id().unwrap_or_else(|_| "00000000-0000-0000-0000-000000000000".to_string());
        let suffix = &device_id[device_id.len().saturating_sub(4)..];
        format!("Android-{}", suffix.to_uppercase())
    } else {
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for one test, removed when the test ends. Never the device's
    /// real one: each test makes its own manager, and none calls the functions above that
    /// read this device's identity.
    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("zynkbot-identity-{}-{}", name, Uuid::new_v4()));
            fs::create_dir_all(&d).unwrap();
            Folder(d)
        }
        fn manager(&self) -> IdentityManager { IdentityManager::new(Some(self.0.clone())) }
        fn file(&self, name: &str) -> PathBuf { self.0.join(name) }
    }
    impl Drop for Folder {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn a_new_folder_gets_an_owner_and_a_device_and_keeps_them() {
        let f = Folder::new("new");
        let first = f.manager().get_identity().unwrap();
        assert!(Uuid::parse_str(&first.user_id).is_ok());
        assert!(Uuid::parse_str(&first.device_id).is_ok());
        assert_ne!(first.user_id, first.device_id);
        assert!(first.user_id_file.ends_with(".zynk_user_id"));
        assert!(first.device_id_file.ends_with(".zynk_device_id"));
        assert_eq!(fs::read_to_string(f.file(".zynk_user_id")).unwrap(), first.user_id);
        assert_eq!(fs::read_to_string(f.file(".zynk_device_id")).unwrap(), first.device_id);
        // The next start of the app, and every one after it, reads the same two.
        for _ in 0..3 {
            let again = f.manager().get_identity().unwrap();
            assert_eq!(again.user_id, first.user_id);
            assert_eq!(again.device_id, first.device_id);
        }
    }

    #[test]
    fn an_id_is_read_without_the_space_and_line_end_around_it() {
        let f = Folder::new("trim");
        fs::write(f.file(".zynk_user_id"), "  owner-as-stored \n").unwrap();
        fs::write(f.file(".zynk_device_id"), "\tdevice-as-stored\r\n").unwrap();
        let m = f.manager();
        assert_eq!(m.get_or_create_user_id().unwrap(), "owner-as-stored");
        assert_eq!(m.get_or_create_device_id().unwrap(), "device-as-stored");
        // Reading changes nothing in the files.
        assert_eq!(fs::read_to_string(f.file(".zynk_user_id")).unwrap(), "  owner-as-stored \n");
    }

    #[test]
    fn an_empty_id_file_is_filled_with_a_new_id() {
        let f = Folder::new("empty");
        fs::write(f.file(".zynk_user_id"), " \n").unwrap();
        fs::write(f.file(".zynk_device_id"), "").unwrap();
        let m = f.manager();
        let owner = m.get_or_create_user_id().unwrap();
        let device = m.get_or_create_device_id().unwrap();
        assert!(Uuid::parse_str(&owner).is_ok());
        assert!(Uuid::parse_str(&device).is_ok());
        assert_eq!(fs::read_to_string(f.file(".zynk_user_id")).unwrap(), owner);
        assert_eq!(fs::read_to_string(f.file(".zynk_device_id")).unwrap(), device);
    }

    #[test]
    fn joining_another_owner_changes_the_owner_and_keeps_the_device() {
        let f = Folder::new("join");
        let m = f.manager();
        let before = m.get_identity().unwrap();
        // Pairing hands this device the owner of the network it joins.
        m.set_user_id("11111111-2222-3333-4444-555555555555").unwrap();
        let after = m.get_identity().unwrap();
        assert_eq!(after.user_id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(after.device_id, before.device_id);
        // And it is what the next start reads.
        assert_eq!(f.manager().get_or_create_user_id().unwrap(), "11111111-2222-3333-4444-555555555555");
    }

    #[test]
    fn a_new_device_id_keeps_the_owner_and_a_full_reset_changes_both() {
        let f = Folder::new("reset");
        let m = f.manager();
        let first = m.get_identity().unwrap();
        let device = m.reset_device_only().unwrap();
        assert_ne!(device, first.device_id);
        let second = m.get_identity().unwrap();
        assert_eq!(second.device_id, device);
        assert_eq!(second.user_id, first.user_id);

        let (owner, device) = m.reset_all().unwrap();
        assert_ne!(owner, first.user_id);
        assert_ne!(device, second.device_id);
        let third = m.get_identity().unwrap();
        assert_eq!((third.user_id, third.device_id), (owner, device));
    }

    #[test]
    fn the_device_name_is_none_until_one_is_set_and_a_bad_one_is_refused() {
        let f = Folder::new("name");
        let m = f.manager();
        assert!(!m.has_custom_device_name());
        assert_eq!(m.get_custom_device_name(), None);

        m.set_device_name("  Den computer \n").unwrap();
        assert!(m.has_custom_device_name());
        assert_eq!(m.get_custom_device_name().as_deref(), Some("Den computer"));
        assert_eq!(fs::read_to_string(f.file(".zynk_device_name")).unwrap(), "Den computer");

        // An empty name, or one too long, is refused and the earlier name stays.
        assert_eq!(m.set_device_name("   ").unwrap_err(), "Device name must not be empty");
        assert_eq!(m.set_device_name(&"x".repeat(41)).unwrap_err(), "Device name must be 40 characters or fewer");
        assert_eq!(m.get_custom_device_name().as_deref(), Some("Den computer"));

        // Forty characters are allowed, counted as characters and not as bytes.
        let forty = "é".repeat(40);
        assert_eq!(forty.len(), 80);
        m.set_device_name(&forty).unwrap();
        assert_eq!(m.get_custom_device_name(), Some(forty));

        // A name file that holds only space counts as no name.
        fs::write(f.file(".zynk_device_name"), " \n").unwrap();
        assert!(!m.has_custom_device_name());
    }

    #[test]
    fn the_conversation_on_screen_is_kept_for_a_hands_free_question() {
        let f = Folder::new("session");
        let m = f.manager();
        assert_eq!(m.get_current_session_id(), None);
        m.set_current_session_id("  session-2026-12-21-a \n").unwrap();
        assert_eq!(m.get_current_session_id().as_deref(), Some("session-2026-12-21-a"));
        // What the next start reads.
        assert_eq!(f.manager().get_current_session_id().as_deref(), Some("session-2026-12-21-a"));

        assert_eq!(m.set_current_session_id(" ").unwrap_err(), "Session id must be 1-80 characters");
        assert_eq!(m.set_current_session_id(&"s".repeat(81)).unwrap_err(), "Session id must be 1-80 characters");
        assert_eq!(m.get_current_session_id().as_deref(), Some("session-2026-12-21-a"));
        m.set_current_session_id(&"s".repeat(80)).unwrap();
        assert_eq!(m.get_current_session_id(), Some("s".repeat(80)));
    }

    #[test]
    fn the_explaining_file_is_written_with_the_first_owner_and_never_overwritten() {
        let f = Folder::new("info");
        let m = f.manager();
        assert!(!f.file(".zynk_user_info.txt").exists());
        m.get_or_create_user_id().unwrap();
        assert!(f.file(".zynk_user_info.txt").exists());
        // A person's own words in it stay, also when a new owner is made later.
        fs::write(f.file(".zynk_user_info.txt"), "my own note").unwrap();
        fs::remove_file(f.file(".zynk_user_id")).unwrap();
        m.get_or_create_user_id().unwrap();
        assert_eq!(fs::read_to_string(f.file(".zynk_user_info.txt")).unwrap(), "my own note");
        // The device id needs no such file.
        let g = Folder::new("info-device");
        g.manager().get_or_create_device_id().unwrap();
        assert!(!g.file(".zynk_user_info.txt").exists());
    }

    #[test]
    fn a_folder_that_cannot_be_written_gives_an_error_in_words() {
        let f = Folder::new("unwritable");
        // A file stands where the folder should be, so nothing can be written under it.
        fs::write(f.file("not-a-folder"), "x").unwrap();
        let m = IdentityManager::new(Some(f.file("not-a-folder")));
        assert!(m.get_or_create_user_id().unwrap_err().starts_with("Failed to write user_id: "));
        assert!(m.get_or_create_device_id().unwrap_err().starts_with("Failed to write device_id: "));
        assert!(m.set_user_id("someone").unwrap_err().starts_with("Failed to write user_id: "));
        assert!(m.set_device_name("Den").unwrap_err().starts_with("Failed to write device name: "));
        assert!(m.set_current_session_id("s1").unwrap_err().starts_with("Failed to write current session: "));
        assert!(m.get_identity().is_err());
        assert_eq!(m.get_custom_device_name(), None);
        assert_eq!(m.get_current_session_id(), None);
    }
}
