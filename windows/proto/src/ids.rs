//! The identity of a build: which COM class, language profile, pipe, settings key and timing folder it uses, so the development build and the
//! release build (the installer's) can be installed side by side. One build has exactly one identity, chosen by the `release-ids` feature of
//! `shanjie-win-proto` (the `shanjie-tip` and `shanjie-host` features of the same name turn it on); both sets are always compiled, so one test
//! binary can compare them. Plain data with no platform types: the GUIDs are `u128` (the Windows crates make `GUID` values from them) and the
//! module builds and is tested on every platform.
//!
//! Not part of the identity: the install folder (each exe finds its neighbours from its own path) and the candidate window's class name (a
//! class registered by a DLL is private to that module, so two DLLs in one process do not collide on it).

pub struct Ids {
    /// The text service's COM class (docs/spec/windows-tip.md §3.2).
    pub clsid: u128,
    /// The COM class (and AppID) that lets Windows start the resident host for programs that may not start it themselves (§5.2).
    pub host_class: u128,
    /// The language profile (zh-TW, 0x0404).
    pub profile: u128,
    /// The display attribute of the composition (dashed underline).
    pub display_attr: u128,
    /// The display attribute of the active word/span or open English run (solid underline + highlight).
    pub display_attr_active: u128,
    /// The `ITfCandidateListUIElement` GUID for UILess mode.
    pub ui_element_cand: u128,
    /// The profile's name in the language bar and in the COM class key.
    pub profile_name: &'static str,
    /// The start of the pipe name, up to the user SID: `\\.\pipe\<prefix><user SID>-<session id>` (§5.2).
    pub pipe_prefix: &'static str,
    /// The `HKCU` subkey of the user's settings (the host reads `KeyScheme` here, §5.2).
    pub settings_key: &'static str,
    /// The folder of the numbers-only timing files under `%LOCALAPPDATA%` (`timing` feature only, §5.8).
    pub timing_dir: &'static str,
}

/// The development build (the values before the installer existed).
pub const DEV: Ids = Ids {
    clsid: 0x1b152439_ccea_4b4c_a461_574ecd8b0ee7,
    host_class: 0x442e7fde_ddae_4a58_abf0_e9bae9b11c1d,
    profile: 0x00b586e8_0b45_4165_97c6_100e1767e803,
    display_attr: 0x76001912_53a9_40ea_9e2f_4679e1c7793c,
    display_attr_active: 0xd1e4372b_50a2_44bf_9e46_28b4e130e82d,
    ui_element_cand: 0xba00e57a_4ddb_4027_bda1_0f3abcdf3ad5,
    profile_name: "autokey（開發版）",
    pipe_prefix: "autokey-dev-",
    settings_key: r"Software\autokey-dev",
    timing_dir: "autokey-dev",
};

/// The release build (installed by the MSI).
pub const RELEASE: Ids = Ids {
    clsid: 0xce257edd_b4af_4b81_8ece_17abb9130231,
    host_class: 0x6d10ea27_bb79_4347_aab9_8773015dd1b5,
    profile: 0x73d7f8c7_44c0_4ee5_93ee_97a35e169c5d,
    display_attr: 0x3bfb75c8_9115_4574_a2be_1d5061ae5ca4,
    display_attr_active: 0xae3779a4_09d8_41b5_9600_b54ea3b4162b,
    ui_element_cand: 0x8cf879fd_e09b_44f9_8631_33a4be30b73c,
    profile_name: "autokey",
    pipe_prefix: "autokey-",
    settings_key: r"Software\autokey",
    timing_dir: "autokey",
};

/// The identity of this build.
#[cfg(feature = "release-ids")]
pub const IDS: Ids = RELEASE;
/// The identity of this build.
#[cfg(not(feature = "release-ids"))]
pub const IDS: Ids = DEV;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_identities_share_nothing() {
        let (d, r) = (&DEV, &RELEASE);
        // All 12 GUIDs across DEV and RELEASE (clsid, host_class, profile, display_attr, display_attr_active, ui_element_cand) must be pairwise disjoint (W8-06).
        let guids = [
            d.clsid,
            d.host_class,
            d.profile,
            d.display_attr,
            d.display_attr_active,
            d.ui_element_cand,
            r.clsid,
            r.host_class,
            r.profile,
            r.display_attr,
            r.display_attr_active,
            r.ui_element_cand,
        ];
        assert_eq!(guids.len(), 12);
        for i in 0..guids.len() {
            assert_ne!(guids[i], 0, "GUID {i} must be non-zero");
            for j in (i + 1)..guids.len() {
                assert_ne!(guids[i], guids[j], "GUIDs at {i} and {j} must be distinct");
            }
        }
        assert!(d.profile_name != r.profile_name, "profile name");
        assert!(d.pipe_prefix != r.pipe_prefix, "pipe prefix");
        assert!(d.settings_key != r.settings_key, "settings key");
        assert!(d.timing_dir != r.timing_dir, "timing folder");
    }

    /// The values of this build are the literals of the identity table (release and development side by side), so a changed constant is a visible edit.
    #[test]
    fn this_build_has_the_documented_literals() {
        if cfg!(feature = "release-ids") {
            assert!(IDS.pipe_prefix == "autokey-" && IDS.settings_key == r"Software\autokey" && IDS.profile_name == "autokey" && IDS.timing_dir == "autokey");
            assert_eq!(IDS.clsid, RELEASE.clsid);
        } else {
            assert!(IDS.pipe_prefix == "autokey-dev-" && IDS.settings_key == r"Software\autokey-dev" && IDS.profile_name == "autokey（開發版）" && IDS.timing_dir == "autokey-dev");
            assert_eq!(IDS.clsid, 0x1b152439_ccea_4b4c_a461_574ecd8b0ee7, "the development CLSID never changes");
        }
    }

    /// The identity of BopoMola (upstream, commit d7d30021), both builds: nothing here may equal it, or installing or removing one
    /// product would touch the other. A merge from upstream that brings its table back fails here.
    #[test]
    fn neither_identity_is_upstreams() {
        let up_guids: [u128; 10] = [
            0x3e71b7b0_e549_4c6e_b73b_36ddce57fb30,
            0xd6404d13_e3f9_4bb5_8aea_557044f21b68,
            0xe9fa2737_f8d5_4568_892c_d0331c7309a7,
            0x7a4c91e2_3b6f_4d8a_9c12_5e8f1a2b4c6d,
            0x2f8e4a19_6c3b_4e75_a81d_9b0c3d5e7f12,
            0xcff5e6bc_dcce_4b58_8b53_fd7e67c8d182,
            0x0d7b85a2_a8b7_44db_9a6d_92a5534f0fd9,
            0xe3fcadab_c242_4981_afd3_a75259ad9881,
            0x5b1d8e43_9a2c_4f61_b34e_7c2a9d4e6f80,
            0x9e3a7c51_1d84_4b92_8f56_3a1c6e8b2d49,
        ];
        for ids in [&DEV, &RELEASE] {
            for g in [ids.clsid, ids.profile, ids.display_attr, ids.display_attr_active, ids.ui_element_cand] {
                assert!(!up_guids.contains(&g), "{g:#x} is upstream's");
            }
            for s in [ids.profile_name, ids.pipe_prefix, ids.settings_key, ids.timing_dir] {
                assert!(!s.to_ascii_lowercase().contains("shanjie") && !s.contains("善解"), "{s} is upstream's");
            }
        }
    }
}
