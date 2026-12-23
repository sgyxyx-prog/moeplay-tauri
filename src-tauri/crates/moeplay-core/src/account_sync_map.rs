//! Pure provider enums, status/rating mappings, ID normalization, and secret redaction
//! shared between Bangumi (games, `subject_type=4`) and VNDB (`ulist` API v2).

use crate::domain::CompletionStatus;
use serde::{Deserialize, Serialize};

/// Bangumi subject type constant for games (`subject_type = 4`).
pub const BANGUMI_GAME_SUBJECT_TYPE: u8 = 4;

/// Supported external tracking providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountProvider {
    Bangumi,
    Vndb,
}

impl AccountProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bangumi => "bangumi",
            Self::Vndb => "vndb",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Bangumi => "Bangumi",
            Self::Vndb => "VNDB",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bangumi" | "bgm" => Ok(Self::Bangumi),
            "vndb" => Ok(Self::Vndb),
            other => Err(format!(
                "不支持的同步服务商: {other}（仅支持 bangumi / vndb）"
            )),
        }
    }

    pub const ALL: [AccountProvider; 2] = [AccountProvider::Bangumi, AccountProvider::Vndb];
}

/// Canonical 5-state play status used across MoePlay, Bangumi, and VNDB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncPlayStatus {
    Unplayed,
    Playing,
    Completed,
    Shelved,
    Dropped,
}

impl SyncPlayStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unplayed => "unplayed",
            Self::Playing => "playing",
            Self::Completed => "completed",
            Self::Shelved => "shelved",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "unplayed" => Some(Self::Unplayed),
            "playing" => Some(Self::Playing),
            "completed" => Some(Self::Completed),
            "shelved" => Some(Self::Shelved),
            "dropped" => Some(Self::Dropped),
            _ => None,
        }
    }

    pub fn from_completion_status(status: &CompletionStatus) -> Self {
        match status {
            CompletionStatus::NotStarted | CompletionStatus::PlanToPlay => Self::Unplayed,
            CompletionStatus::Playing | CompletionStatus::Replaying => Self::Playing,
            CompletionStatus::Completed => Self::Completed,
            CompletionStatus::OnHold => Self::Shelved,
            CompletionStatus::Dropped => Self::Dropped,
        }
    }

    pub fn to_completion_status(self) -> CompletionStatus {
        match self {
            Self::Unplayed => CompletionStatus::NotStarted,
            Self::Playing => CompletionStatus::Playing,
            Self::Completed => CompletionStatus::Completed,
            Self::Shelved => CompletionStatus::OnHold,
            Self::Dropped => CompletionStatus::Dropped,
        }
    }

    /// Bangumi v0 collection type ID (`1=wish`, `2=collect`, `3=do`, `4=on_hold`, `5=dropped`).
    pub fn to_bangumi_type(self) -> u8 {
        match self {
            Self::Unplayed => 1,
            Self::Completed => 2,
            Self::Playing => 3,
            Self::Shelved => 4,
            Self::Dropped => 5,
        }
    }

    pub fn from_bangumi_type(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::Unplayed),
            2 => Some(Self::Completed),
            3 => Some(Self::Playing),
            4 => Some(Self::Shelved),
            5 => Some(Self::Dropped),
            _ => None,
        }
    }

    /// VNDB canonical status label name.
    pub fn to_vndb_status(self) -> &'static str {
        match self {
            Self::Unplayed => "queued",
            Self::Playing => "playing",
            Self::Completed => "finished",
            Self::Shelved => "stalled",
            Self::Dropped => "dropped",
        }
    }

    pub fn from_vndb_status(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "queued" | "wishlist" => Some(Self::Unplayed),
            "playing" => Some(Self::Playing),
            "finished" | "completed" => Some(Self::Completed),
            "stalled" | "on_hold" | "shelved" => Some(Self::Shelved),
            "dropped" => Some(Self::Dropped),
            _ => None,
        }
    }

    /// VNDB built-in ulist status label IDs (`1=Playing`, `2=Finished`, `3=Stalled`, `4=Dropped`, `5=Wishlist`).
    pub fn to_vndb_label_id(self) -> i64 {
        match self {
            Self::Playing => 1,
            Self::Completed => 2,
            Self::Shelved => 3,
            Self::Dropped => 4,
            Self::Unplayed => 5,
        }
    }

    pub fn from_vndb_label_id(id: i64) -> Option<Self> {
        match id {
            1 => Some(Self::Playing),
            2 => Some(Self::Completed),
            3 => Some(Self::Shelved),
            4 => Some(Self::Dropped),
            5 => Some(Self::Unplayed),
            _ => None,
        }
    }
}

/// Convert MoePlay's `1.0..=10.0` user rating into Bangumi's integer `1..=10` rate.
/// Returns `None` when unset or non-positive so remote ratings are not wiped unintentionally.
pub fn local_rating_to_bangumi(rating: Option<f64>) -> Option<u8> {
    let value = rating?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    Some(value.round().clamp(1.0, 10.0) as u8)
}

/// Convert Bangumi's integer `rate` (`0` = unset, `1..=10` = score) to MoePlay's `1.0..=10.0` scale.
pub fn bangumi_rate_to_local(rate: u8) -> Option<f64> {
    if (1..=10).contains(&rate) {
        Some(rate as f64)
    } else {
        None
    }
}

/// Convert MoePlay's `1.0..=10.0` user rating into VNDB's `10..=100` vote scale.
pub fn local_rating_to_vndb(rating: Option<f64>) -> Option<u8> {
    let value = rating?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    Some((value * 10.0).round().clamp(10.0, 100.0) as u8)
}

/// Convert VNDB's `10..=100` vote into MoePlay's `1.0..=10.0` scale with 0.1 precision.
pub fn vndb_vote_to_local(vote: Option<u16>) -> Option<f64> {
    let value = vote?;
    if !(10..=100).contains(&value) {
        return None;
    }
    Some((value as f64) / 10.0)
}

/// Normalize a Bangumi subject ID string into a positive `u64`.
pub fn normalize_bangumi_id(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u64>().ok().filter(|&id| id > 0)
}

/// Normalize a VNDB ID string (e.g. `"V17"`, `"v17"`, `"17"`) into canonical lowercase `"v17"`.
pub fn normalize_vndb_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let digits = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num = digits.parse::<u64>().ok().filter(|&id| id > 0)?;
    Some(format!("v{num}"))
}

/// Strip any raw credential substring from error strings before storing or returning.
pub fn redact_secret(message: &str, token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        message.to_string()
    } else {
        message.replace(trimmed, "[REDACTED]")
    }
}

/// Normalized collection item pulled from Bangumi or VNDB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteCollectionItem {
    pub provider: AccountProvider,
    pub external_id: String,
    pub status: SyncPlayStatus,
    pub rating: Option<f64>,
    pub updated_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_parsing_and_labels_are_stable() {
        assert_eq!(
            AccountProvider::parse(" BGM ").unwrap(),
            AccountProvider::Bangumi
        );
        assert_eq!(
            AccountProvider::parse("vndb").unwrap(),
            AccountProvider::Vndb
        );
        assert!(AccountProvider::parse("unknown").is_err());
        assert_eq!(AccountProvider::ALL.len(), 2);
        assert_eq!(BANGUMI_GAME_SUBJECT_TYPE, 4);
    }

    #[test]
    fn status_mappings_round_trip_core_states() {
        let cases = [
            (
                CompletionStatus::NotStarted,
                SyncPlayStatus::Unplayed,
                1u8,
                "queued",
                5i64,
            ),
            (
                CompletionStatus::Playing,
                SyncPlayStatus::Playing,
                3u8,
                "playing",
                1i64,
            ),
            (
                CompletionStatus::Completed,
                SyncPlayStatus::Completed,
                2u8,
                "finished",
                2i64,
            ),
            (
                CompletionStatus::OnHold,
                SyncPlayStatus::Shelved,
                4u8,
                "stalled",
                3i64,
            ),
            (
                CompletionStatus::Dropped,
                SyncPlayStatus::Dropped,
                5u8,
                "dropped",
                4i64,
            ),
        ];

        for (local, canonical, bgm_type, vndb_str, vndb_label) in cases {
            assert_eq!(SyncPlayStatus::from_completion_status(&local), canonical);
            assert_eq!(canonical.to_completion_status(), local);
            assert_eq!(canonical.to_bangumi_type(), bgm_type);
            assert_eq!(SyncPlayStatus::from_bangumi_type(bgm_type), Some(canonical));
            assert_eq!(canonical.to_vndb_status(), vndb_str);
            assert_eq!(SyncPlayStatus::from_vndb_status(vndb_str), Some(canonical));
            assert_eq!(canonical.to_vndb_label_id(), vndb_label);
            assert_eq!(
                SyncPlayStatus::from_vndb_label_id(vndb_label),
                Some(canonical)
            );
        }

        assert_eq!(
            SyncPlayStatus::from_completion_status(&CompletionStatus::PlanToPlay),
            SyncPlayStatus::Unplayed
        );
        assert_eq!(
            SyncPlayStatus::from_completion_status(&CompletionStatus::Replaying),
            SyncPlayStatus::Playing
        );
        assert_eq!(SyncPlayStatus::from_bangumi_type(9), None);
        assert_eq!(SyncPlayStatus::from_vndb_label_id(9), None);
    }

    #[test]
    fn rating_id_normalization_and_redaction_behave_safely() {
        assert_eq!(local_rating_to_bangumi(Some(8.6)), Some(9));
        assert_eq!(local_rating_to_bangumi(Some(0.0)), None);
        assert_eq!(local_rating_to_bangumi(Some(f64::NAN)), None);
        assert_eq!(bangumi_rate_to_local(8), Some(8.0));
        assert_eq!(bangumi_rate_to_local(0), None);
        assert_eq!(bangumi_rate_to_local(11), None);

        assert_eq!(local_rating_to_vndb(Some(8.5)), Some(85));
        assert_eq!(local_rating_to_vndb(Some(12.0)), Some(100));
        assert_eq!(local_rating_to_vndb(Some(-1.0)), None);
        assert_eq!(vndb_vote_to_local(Some(85)), Some(8.5));
        assert_eq!(vndb_vote_to_local(Some(9)), None);

        assert_eq!(normalize_bangumi_id(" 12345 "), Some(12345));
        assert_eq!(normalize_bangumi_id("0"), None);
        assert_eq!(normalize_vndb_id("V17"), Some("v17".to_string()));
        assert_eq!(normalize_vndb_id("42"), Some("v42".to_string()));
        assert_eq!(normalize_vndb_id("v0"), None);

        assert_eq!(
            redact_secret("failed with tok-123 in header", "tok-123"),
            "failed with [REDACTED] in header"
        );
        assert_eq!(redact_secret("clean message", "   "), "clean message");
    }
}
