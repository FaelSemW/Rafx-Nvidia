//! Static Xbox achievement definitions extracted from `game_scarlett_master.exe`
//! (`Series X 1.0.2.1`, initializer `0x05960ac0` -> table at `.data+0x07134028`).

include!("achievements_table.rs");

/// Looks up a definition by its Xbox achievement ID (`1..=54`, or `1000` for slot `0`).
pub fn by_id(xbox_id: u32) -> Option<&'static AchievementDef> {
    ALL.iter().find(|d| d.xbox_id == xbox_id)
}

/// Looks up a definition by its internal array slot index (`0..=54`).
pub fn by_idx(idx: u32) -> Option<&'static AchievementDef> {
    ALL.get(idx as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_title_table_layout() {
        assert_eq!(ALL.len(), TOTAL_XBOX + 1);
        assert_eq!(ALL[0].idx, 0);
        assert_eq!(ALL[0].xbox_id, 1000);
        assert_eq!(ALL[0].joaat, 0);

        let mut hashes = std::collections::HashSet::new();
        for i in 1..=TOTAL_XBOX {
            let entry = &ALL[i];
            assert_eq!(entry.idx, i as u32);
            assert_eq!(entry.xbox_id, i as u32);
            assert!(entry.target_steps >= 1);
            assert_ne!(entry.joaat, 0);
            assert!(!entry.title.trim().is_empty());
            assert!(!entry.desc_en.trim().is_empty());
            assert!(!entry.desc_pt.trim().is_empty());
            assert!(hashes.insert(entry.joaat), "duplicate joaat at slot {i}");
        }
        assert_eq!(by_id(1000).unwrap().title, "Vice Got a Price!");
        assert_eq!(by_id(1).unwrap().title, "Just Like Paradise");
        assert_eq!(by_id(51).unwrap().target_steps, 250_000);
        assert_eq!(by_idx(52).unwrap().target_steps, 100_000);
        assert_eq!(by_id(54).unwrap().title, "On the Spot");
    }
}
