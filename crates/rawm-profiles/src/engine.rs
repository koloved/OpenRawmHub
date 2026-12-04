//! Deterministic auto-switch rule evaluation.
//!
//! Priority is fixed and documented:
//!
//! 1. The first enabled `FocusBased` rule whose application matches the
//!    currently focused window wins.
//! 2. Otherwise the first enabled `WhileProcessRunning` rule, in list order,
//!    whose process is still running wins.
//! 3. Otherwise the engine reverts to `auto_profiles_default`, or to the
//!    profile that was active before the rule engaged (`pre_app_state`).

use std::collections::HashSet;

use crate::model::{AppConfig, Rule, TriggerMode};

/// The application the OS reports as focused or running.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppIdentity {
    /// Executable name or path.
    pub exe: String,
    /// Wayland `app_id`.
    pub app_id: Option<String>,
    /// macOS bundle identifier.
    pub bundle_id: Option<String>,
}

impl AppIdentity {
    /// Creates an identity from an executable name.
    #[must_use]
    pub fn from_exe(exe: impl Into<String>) -> Self {
        Self {
            exe: exe.into(),
            app_id: None,
            bundle_id: None,
        }
    }
}

/// An event fed into the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineInput {
    /// The focused window changed; `None` means no window has focus.
    FocusChanged(Option<AppIdentity>),
    /// A process started.
    ProcessStarted(AppIdentity),
    /// A process exited.
    ProcessExited(AppIdentity),
    /// The rule list or the master switch changed.
    RulesChanged,
}

/// Why a switch happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchReason {
    /// A `FocusBased` rule engaged.
    FocusRule,
    /// A `WhileProcessRunning` rule engaged.
    RunningRule,
    /// The engine reverted to the default or previous profile.
    Revert,
}

/// The profiles the daemon must apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchDecision {
    /// The rule that produced the decision, `None` on revert.
    pub rule_id: Option<String>,
    /// Profile identifiers to apply, one per bound model.
    pub profile_ids: Vec<String>,
    /// Why the decision was produced.
    pub reason: SwitchReason,
}

/// The auto-switch state machine.
pub struct Engine {
    config: AppConfig,
    running: HashSet<String>,
    focused: Option<AppIdentity>,
    active_rule: Option<String>,
    pre_app_profile: Option<String>,
}

impl Engine {
    /// Creates an engine for `config`.
    #[must_use]
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            running: HashSet::new(),
            focused: None,
            active_rule: None,
            pre_app_profile: None,
        }
    }

    /// Replaces the configuration and re-evaluates.
    pub fn set_config(&mut self, config: AppConfig) -> Option<SwitchDecision> {
        self.config = config;
        self.running.clear();
        self.recompute()
    }

    /// Returns the configuration.
    #[must_use]
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Returns the identifier of the rule currently in effect.
    #[must_use]
    pub fn active_rule(&self) -> Option<&str> {
        self.active_rule.as_deref()
    }

    /// Returns the profile that was active before a rule engaged.
    #[must_use]
    pub fn pre_app_profile(&self) -> Option<&str> {
        self.pre_app_profile.as_deref()
    }

    /// Feeds an event into the engine.
    ///
    /// Returns `Some(decision)` only when the effective profile set changed.
    pub fn evaluate(&mut self, input: EngineInput) -> Option<SwitchDecision> {
        match input {
            EngineInput::FocusChanged(identity) => self.focused = identity,
            EngineInput::ProcessStarted(identity) => {
                for rule in &self.config.rules {
                    if rule.enabled
                        && rule.trigger == TriggerMode::WhileProcessRunning
                        && rule.app.matches(&identity)
                    {
                        self.running.insert(rule.id.clone());
                    }
                }
            }
            EngineInput::ProcessExited(identity) => {
                for rule in &self.config.rules {
                    if rule.trigger == TriggerMode::WhileProcessRunning
                        && rule.app.matches(&identity)
                    {
                        self.running.remove(&rule.id);
                    }
                }
            }
            EngineInput::RulesChanged => {}
        }
        self.recompute()
    }

    fn winner(&self) -> Option<&Rule> {
        if !self.config.engine_active() {
            return None;
        }
        if let Some(identity) = &self.focused
            && let Some(rule) = self.config.rules.iter().find(|rule| {
                rule.enabled
                    && rule.trigger == TriggerMode::FocusBased
                    && rule.app.matches(identity)
            })
        {
            return Some(rule);
        }
        self.config.rules.iter().find(|rule| {
            rule.enabled
                && rule.trigger == TriggerMode::WhileProcessRunning
                && self.running.contains(&rule.id)
        })
    }

    fn recompute(&mut self) -> Option<SwitchDecision> {
        let winner = self.winner().map(|rule| {
            (
                rule.id.clone(),
                rule.trigger,
                rule.profiles
                    .iter()
                    .map(|binding| binding.profile_id.clone())
                    .collect::<Vec<_>>(),
            )
        });

        match winner {
            Some((rule_id, trigger, profile_ids)) => {
                if self.active_rule.as_deref() == Some(rule_id.as_str()) {
                    return None;
                }
                if self.active_rule.is_none() {
                    self.pre_app_profile = self.config.auto_profiles_default.clone();
                }
                self.active_rule = Some(rule_id.clone());
                Some(SwitchDecision {
                    rule_id: Some(rule_id),
                    profile_ids,
                    reason: match trigger {
                        TriggerMode::FocusBased => SwitchReason::FocusRule,
                        TriggerMode::WhileProcessRunning => SwitchReason::RunningRule,
                    },
                })
            }
            None => {
                self.active_rule.as_ref()?;
                self.active_rule = None;
                let fallback = self
                    .config
                    .auto_profiles_default
                    .clone()
                    .or_else(|| self.pre_app_profile.take());
                Some(SwitchDecision {
                    rule_id: None,
                    profile_ids: fallback.into_iter().collect(),
                    reason: SwitchReason::Revert,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AppMatch, RuleProfile};

    fn rule(id: &str, exe: &str, trigger: TriggerMode, profile: &str) -> Rule {
        Rule {
            id: id.to_owned(),
            name: id.to_owned(),
            enabled: true,
            trigger,
            app: AppMatch::from_exe(exe),
            profiles: vec![RuleProfile {
                model_id: "sa-mh01-wired".to_owned(),
                profile_id: profile.to_owned(),
            }],
        }
    }

    fn config(rules: Vec<Rule>) -> AppConfig {
        AppConfig {
            rules,
            ..AppConfig::default()
        }
    }

    #[test]
    fn focus_rule_wins_over_running_rule() {
        let mut engine = Engine::new(config(vec![
            rule(
                "running",
                "cs2",
                TriggerMode::WhileProcessRunning,
                "p-running",
            ),
            rule("focus", "cs2", TriggerMode::FocusBased, "p-focus"),
        ]));
        engine.evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
            "cs2.exe",
        )));
        let decision = engine
            .evaluate(EngineInput::FocusChanged(Some(AppIdentity::from_exe(
                "cs2.exe",
            ))))
            .expect("decision");
        assert_eq!(decision.rule_id.as_deref(), Some("focus"));
        assert_eq!(decision.profile_ids, vec!["p-focus".to_owned()]);
        assert_eq!(decision.reason, SwitchReason::FocusRule);
    }

    #[test]
    fn running_rules_follow_list_order() {
        let mut engine = Engine::new(config(vec![
            rule("first", "cs2", TriggerMode::WhileProcessRunning, "p1"),
            rule("second", "cs2", TriggerMode::WhileProcessRunning, "p2"),
        ]));
        let decision = engine
            .evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
                "cs2.exe",
            )))
            .expect("decision");
        assert_eq!(decision.rule_id.as_deref(), Some("first"));
    }

    #[test]
    fn revert_prefers_the_default_profile() {
        let mut config = config(vec![rule(
            "running",
            "cs2",
            TriggerMode::WhileProcessRunning,
            "p-running",
        )]);
        config.auto_profiles_default = Some("p-default".to_owned());
        let mut engine = Engine::new(config);
        engine.evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
            "cs2.exe",
        )));
        let decision = engine
            .evaluate(EngineInput::ProcessExited(AppIdentity::from_exe("cs2.exe")))
            .expect("decision");
        assert_eq!(decision.reason, SwitchReason::Revert);
        assert_eq!(decision.profile_ids, vec!["p-default".to_owned()]);
    }

    #[test]
    fn revert_falls_back_to_the_previous_profile() {
        let mut engine = Engine::new(config(vec![rule(
            "running",
            "cs2",
            TriggerMode::WhileProcessRunning,
            "p-running",
        )]));
        engine.evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
            "cs2.exe",
        )));
        let decision = engine
            .evaluate(EngineInput::ProcessExited(AppIdentity::from_exe("cs2.exe")))
            .expect("decision");
        assert_eq!(decision.reason, SwitchReason::Revert);
        assert!(decision.profile_ids.is_empty());
    }

    #[test]
    fn repeated_events_do_not_produce_duplicate_decisions() {
        let mut engine = Engine::new(config(vec![rule(
            "running",
            "cs2",
            TriggerMode::WhileProcessRunning,
            "p-running",
        )]));
        assert!(
            engine
                .evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
                    "cs2.exe"
                )))
                .is_some()
        );
        assert!(
            engine
                .evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
                    "cs2.exe"
                )))
                .is_none()
        );
    }

    #[test]
    fn disabled_engine_never_switches() {
        let mut config = config(vec![rule(
            "running",
            "cs2",
            TriggerMode::WhileProcessRunning,
            "p-running",
        )]);
        config.auto_profiles_enabled = false;
        let mut engine = Engine::new(config);
        assert!(
            engine
                .evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
                    "cs2.exe"
                )))
                .is_none()
        );
    }

    #[test]
    fn disabling_the_engine_reverts_an_active_rule() {
        let mut config = config(vec![rule(
            "running",
            "cs2",
            TriggerMode::WhileProcessRunning,
            "p-running",
        )]);
        let mut engine = Engine::new(config.clone());
        engine.evaluate(EngineInput::ProcessStarted(AppIdentity::from_exe(
            "cs2.exe",
        )));
        config.auto_profiles_enabled = false;
        let decision = engine.set_config(config).expect("revert");
        assert_eq!(decision.reason, SwitchReason::Revert);
    }
}
