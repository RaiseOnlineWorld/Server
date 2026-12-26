//! The calls no official recording shows the server sending (K278, block P8-Q3): a development-only GM
//! command sends one of them to the GM's own client, so that the user can see in game what each does.
//!
//! The parameters are the RE answer's (`docs/phase-4/re-p8q3-s2c-debug-calls.md`, verified from the
//! 17.0.0 reflection). Every one of the calls is unreliable, so a send may be lost: the command takes a
//! repeat count. A multicast goes to the GM's own client only: it is written on the GM's own pawn
//! channel, and nobody else sees it.
//!
//! The RE answer numbers the nine calls; the command uses the same numbers. The live read of 2026-12-23
//! (`docs/phase-4/re-live-batch-20261223.md`) settled the other four, which are refused with their reason:
//! 2 and 3 are no call of the 17.0.0 client, 4 and 9 are engine debug calls that a Shipping client
//! compiles out.

use super::GmError;

/// The most sends of one command: a bound of ours (the calls are unreliable; a few tries are enough to
/// tell a lost send from a call that shows nothing).
pub const MAX_DEBUG_CALL_REPEAT: u8 = 10;

/// One call of the nine with its parameters. The floats are kept as their bits, so the change stays
/// comparable ([`super::CharacterChange`] is `Eq`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugCall {
    /// 1: `PlayerMultiSetRotation(Value: u8, Yaw: f64)`, a multicast.
    PlayerMultiSetRotation {
        /// `Value`.
        value: u8,
        /// `Yaw`, as `f64::to_bits`.
        yaw_bits: u64,
    },
    /// 5: `SkillRangeDebugClient(SkillId: i32, Range: f32, Damage: i32)`, to the owner.
    SkillRangeDebugClient {
        /// `SkillId`.
        skill_id: i32,
        /// `Range`, as `f32::to_bits`.
        range_bits: u32,
        /// `Damage`.
        damage: i32,
    },
    /// 6: `ahmedtest(Type: u8)`, to the owner.
    Ahmedtest {
        /// `Type`.
        type_value: u8,
    },
    /// 7: `bpf__MultiCast__pf()`, a multicast.
    MultiCast,
    /// 8: `bpf__runOnOwnerClinet__pf()`, to the owner.
    RunOnOwnerClient,
}

/// Why a call of the nine is not offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withheld {
    /// The 17.0.0 client has no such RPC.
    NotInThisBuild,
    /// A stock engine debug function, compiled out of a Shipping client.
    EngineDebug,
}

impl Withheld {
    /// The refusal's reason.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NotInThisBuild => "not a call of this client build (17.0.0)",
            Self::EngineDebug => "an engine debug call, a no-op in a Shipping client",
        }
    }
}

/// The calls that are not offered, by their number, with their name and why.
pub const NOT_OFFERED: [(u8, &str, Withheld); 4] = [
    (2, "multiCastSetMovementMode", Withheld::NotInThisBuild),
    (3, "DebugDrawCinet", Withheld::NotInThisBuild),
    (
        4,
        "RootMotionDebugClientPrintOnScreen",
        Withheld::EngineDebug,
    ),
    (9, "OnServerStartedVisualLogger", Withheld::EngineDebug),
];

impl DebugCall {
    /// The RPC's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::PlayerMultiSetRotation { .. } => "PlayerMultiSetRotation",
            Self::SkillRangeDebugClient { .. } => "SkillRangeDebugClient",
            Self::Ahmedtest { .. } => "ahmedtest",
            Self::MultiCast => "bpf__MultiCast__pf",
            Self::RunOnOwnerClient => "bpf__runOnOwnerClinet__pf",
        }
    }

    /// The call's number in the RE answer.
    pub const fn number(self) -> u8 {
        match self {
            Self::PlayerMultiSetRotation { .. } => 1,
            Self::SkillRangeDebugClient { .. } => 5,
            Self::Ahmedtest { .. } => 6,
            Self::MultiCast => 7,
            Self::RunOnOwnerClient => 8,
        }
    }

    /// The call `number` with its parameters `params` as text.
    ///
    /// # Errors
    /// The refusal text: an unknown number, one that is not offered ([`NOT_OFFERED`]), a wrong count of
    /// parameters, a malformed or non-finite value.
    pub fn parse(number: u8, params: &[String]) -> Result<Self, String> {
        if let Some((_, name, why)) = NOT_OFFERED.iter().find(|(n, _, _)| *n == number) {
            return Err(format!(
                "call {number} ({name}) is not offered: {}",
                why.reason()
            ));
        }
        let call = match (number, params) {
            (1, [value, yaw]) => Self::PlayerMultiSetRotation {
                value: value_of(value, "Value")?,
                yaw_bits: finite_f64(yaw, "Yaw")?.to_bits(),
            },
            (5, [skill, range, damage]) => Self::SkillRangeDebugClient {
                skill_id: value_of(skill, "SkillId")?,
                range_bits: finite_f32(range, "Range")?.to_bits(),
                damage: value_of(damage, "Damage")?,
            },
            (6, [type_value]) => Self::Ahmedtest {
                type_value: value_of(type_value, "Type")?,
            },
            (7, []) => Self::MultiCast,
            (8, []) => Self::RunOnOwnerClient,
            (1, _) => return Err("call 1 takes <Value 0-255> <Yaw>".to_owned()),
            (5, _) => return Err("call 5 takes <SkillId> <Range> <Damage>".to_owned()),
            (6, _) => return Err("call 6 takes <Type 0-255>".to_owned()),
            (7 | 8, _) => return Err(format!("call {number} takes no parameters")),
            _ => return Err(format!("`{number}` is none of the calls 1 to 9")),
        };
        Ok(call)
    }

    /// The parameters as the answer and the log tell them.
    pub fn params_text(self) -> String {
        match self {
            Self::PlayerMultiSetRotation { value, yaw_bits } => {
                format!("Value={value} Yaw={}", f64::from_bits(yaw_bits))
            }
            Self::SkillRangeDebugClient {
                skill_id,
                range_bits,
                damage,
            } => format!(
                "SkillId={skill_id} Range={} Damage={damage}",
                f32::from_bits(range_bits)
            ),
            Self::Ahmedtest { type_value } => format!("Type={type_value}"),
            Self::MultiCast | Self::RunOnOwnerClient => String::new(),
        }
    }
}

/// The bounds of a send count: 1 to [`MAX_DEBUG_CALL_REPEAT`].
///
/// # Errors
/// [`GmError::OutOfRange`].
pub fn check_repeat(repeat: u8) -> Result<(), GmError> {
    if (1..=MAX_DEBUG_CALL_REPEAT).contains(&repeat) {
        Ok(())
    } else {
        Err(GmError::OutOfRange("repeat"))
    }
}

fn value_of<T: std::str::FromStr>(text: &str, what: &str) -> Result<T, String> {
    text.parse::<T>()
        .map_err(|_| format!("{what} `{text}` is out of its range"))
}

fn finite_f64(text: &str, what: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{what} `{text}` is not a finite number"))
}

fn finite_f32(text: &str, what: &str) -> Result<f32, String> {
    text.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{what} `{text}` is not a finite number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn each_resolved_call_reads_its_parameters() {
        assert_eq!(
            DebugCall::parse(1, &args(&["3", "90.5"])),
            Ok(DebugCall::PlayerMultiSetRotation {
                value: 3,
                yaw_bits: 90.5_f64.to_bits()
            })
        );
        assert_eq!(
            DebugCall::parse(5, &args(&["108", "1500", "-7"])),
            Ok(DebugCall::SkillRangeDebugClient {
                skill_id: 108,
                range_bits: 1500.0_f32.to_bits(),
                damage: -7
            })
        );
        assert_eq!(
            DebugCall::parse(6, &args(&["255"])),
            Ok(DebugCall::Ahmedtest { type_value: 255 })
        );
        assert_eq!(DebugCall::parse(7, &[]), Ok(DebugCall::MultiCast));
        assert_eq!(DebugCall::parse(8, &[]), Ok(DebugCall::RunOnOwnerClient));
    }

    #[test]
    fn an_unresolved_call_and_a_bad_value_are_refused() {
        let reasons: Vec<String> = NOT_OFFERED
            .iter()
            .map(|(number, _, _)| DebugCall::parse(*number, &[]).unwrap_err())
            .collect();
        assert_eq!(
            reasons,
            [
                "call 2 (multiCastSetMovementMode) is not offered: not a call of this client build (17.0.0)",
                "call 3 (DebugDrawCinet) is not offered: not a call of this client build (17.0.0)",
                "call 4 (RootMotionDebugClientPrintOnScreen) is not offered: an engine debug call, a no-op in a Shipping client",
                "call 9 (OnServerStartedVisualLogger) is not offered: an engine debug call, a no-op in a Shipping client",
            ]
        );
        assert!(DebugCall::parse(10, &[]).is_err());
        assert!(DebugCall::parse(0, &[]).is_err());
        assert!(DebugCall::parse(6, &args(&["256"])).is_err());
        assert!(DebugCall::parse(1, &args(&["1", "NaN"])).is_err());
        assert!(DebugCall::parse(1, &args(&["1", "inf"])).is_err());
        assert!(DebugCall::parse(5, &args(&["1", "2"])).is_err());
        assert!(DebugCall::parse(7, &args(&["1"])).is_err());
        // Vacuum guard: the same values with their right count pass.
        assert!(DebugCall::parse(6, &args(&["0"])).is_ok());
    }

    #[test]
    fn the_repeat_is_from_one_to_its_bound() {
        assert_eq!(check_repeat(0), Err(GmError::OutOfRange("repeat")));
        assert_eq!(check_repeat(1), Ok(()));
        assert_eq!(check_repeat(MAX_DEBUG_CALL_REPEAT), Ok(()));
        assert_eq!(
            check_repeat(MAX_DEBUG_CALL_REPEAT + 1),
            Err(GmError::OutOfRange("repeat"))
        );
    }
}
