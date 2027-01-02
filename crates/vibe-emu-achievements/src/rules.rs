//! A game's rules are fixed before its first instruction. Login, logout,
//! reconnect and reset cannot promote a running game to Hardcore.
use vibe_emu_frontend::{Action, audio::Speed, states::Request};

/// Release builds must remain Casual until RetroAchievements registers a
/// minimum approved version. A local review requires *both* switches.
pub const REVIEW_BUILD: bool =
    review_enabled(cfg!(debug_assertions), option_env!("VIBEEMU_RA_REVIEW"));

const fn review_enabled(debug: bool, flag: Option<&str>) -> bool {
    debug && matches!(flag, Some(value) if matches!(value.as_bytes(), b"1"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    hardcore: bool,
}

impl Rules {
    /// Only a new machine can enter Hardcore. Startup slots, including
    /// automatic resume points, select Casual before the state is read.
    pub const fn for_launch(restoring: bool) -> Self {
        Self {
            hardcore: REVIEW_BUILD && !restoring,
        }
    }

    pub const fn hardcore(self) -> bool {
        self.hardcore
    }

    /// Keep this exhaustive so new actions require an explicit decision.
    pub const fn allows(self, action: Action) -> bool {
        use Action::*;
        match action {
            OpenRom | ReloadRom | CloseRom | TogglePause | Reset | Screenshot | SaveStates
            | QuickSave | ToggleMute | ToggleFullscreen | PictureOnly | IncreaseScale
            | DecreaseScale | ToggleMenu | Settings | Help | About | Play | Quit => true,
            Cheats | QuickLoad | UndoLoad | Develop | RunNoBreak | StepInto | StepOver
            | StepOut | StepFrame | RunToCursor | RunToCursorNoBreak | JumpToCursor
            | CallCursor | JumpStack | ToggleBreakpoint | EditBreakpoint | GoToAddress
            | FindMemory | ReloadSymbols => !self.hardcore,
        }
    }

    /// Permit recording a checkpoint for later analysis in Casual.
    pub const fn allows_state(self, request: &Request) -> bool {
        match request {
            Request::Save(_) | Request::Export(_) | Request::List => true,
            Request::Load(_) | Request::Import(_) => !self.hardcore,
        }
    }

    pub const fn speed(self, speed: Speed) -> Speed {
        match speed {
            Speed::Percent(n) if self.hardcore && n < 100 => Speed::Percent(100),
            _ => speed,
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::for_launch(false)
    }
}

#[cfg(test)]
impl Rules {
    // Used only by the in-process Connect API fixture.
    pub(super) const HARDCORE: Self = Self { hardcore: true };
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::state_store::Slot;
    #[test]
    fn public_packages_and_resumed_games_are_always_casual() {
        for flag in [None, Some(""), Some("0"), Some("true"), Some("1")] {
            assert!(!review_enabled(false, flag));
            assert_eq!(review_enabled(true, flag), flag == Some("1"));
        }
        assert_eq!(
            Rules::default().hardcore(),
            cfg!(debug_assertions) && option_env!("VIBEEMU_RA_REVIEW") == Some("1")
        );
        assert!(!Rules::for_launch(true).hardcore());
        if !cfg!(debug_assertions) {
            assert!(!Rules::default().hardcore());
        }
    }

    #[test]
    fn restrictions_cover_each_route_to_a_restore_or_an_assist() {
        use Action::*;
        let rules = Rules::HARDCORE;
        let casual = Rules::for_launch(true);
        for action in [
            Cheats,
            QuickLoad,
            UndoLoad,
            Develop,
            RunNoBreak,
            StepInto,
            StepOver,
            StepOut,
            StepFrame,
            RunToCursor,
            RunToCursorNoBreak,
            JumpToCursor,
            CallCursor,
            JumpStack,
            ToggleBreakpoint,
            EditBreakpoint,
            GoToAddress,
            FindMemory,
            ReloadSymbols,
        ] {
            assert!(!rules.allows(action), "{action:?}");
            assert!(casual.allows(action));
        }
        for action in [Reset, TogglePause, SaveStates, QuickSave] {
            assert!(rules.allows(action));
        }
        for request in [
            Request::Load(Slot::Recovery),
            Request::Load(Slot::Quick),
            Request::Import("state".into()),
        ] {
            assert!(!rules.allows_state(&request));
            assert!(casual.allows_state(&request));
        }
        for request in [
            Request::List,
            Request::Save(Slot::Quick),
            Request::Export("state".into()),
        ] {
            assert!(rules.allows_state(&request));
        }
        for n in [0, 1, 25, 50, 99, 100, 200, 400] {
            assert_eq!(rules.speed(Speed::Percent(n)), Speed::Percent(n.max(100)));
            assert_eq!(casual.speed(Speed::Percent(n)), Speed::Percent(n));
        }
        assert_eq!(rules.speed(Speed::Unlimited), Speed::Unlimited);
    }
}
