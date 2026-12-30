//! "A new full-screen alert appeared → sound the chime" edge detection.
//!
//! Kept free of GUI and audio code so it can be polled from a hook that runs
//! even while the window is not painted (minimised / hidden), and so it can be
//! unit-tested headlessly.

use crate::model::{AlertChannel, Category};
use crate::state::AppState;

/// Identity of an alert, used for the chime rising edge and for ACK.
pub fn alert_key(a: &AlertChannel) -> String {
    format!("{}|{}|{}|{}", a.category.label(), a.area_label(), a.effective_severity().label(), a.info_type)
}

/// Result of one [`ChimeTrigger::poll`].
#[derive(Debug, PartialEq)]
pub struct Poll {
    /// A full-screen alert is currently in force.
    pub alert_active: bool,
    /// `Some(category)` exactly once per new/changed primary alert.
    pub fire: Option<Category>,
}

/// Remembers the last primary alert it fired for.
#[derive(Default)]
pub struct ChimeTrigger {
    last_key: Option<String>,
}

impl ChimeTrigger {
    /// Compare the current primary alert with the last one seen. Fires when a
    /// full-screen alert is in force and its identity differs from the previous
    /// poll; leaving alert mode re-arms the trigger.
    pub fn poll(&mut self, st: &AppState) -> Poll {
        if st.mode() != "alert" {
            self.last_key = None;
            return Poll { alert_active: false, fire: None };
        }
        let mut fire = None;
        if let Some(p) = st.alerts().first() {
            let key = alert_key(p);
            if self.last_key.as_deref() != Some(key.as_str()) {
                fire = Some(p.category);
                self.last_key = Some(key);
            }
        }
        Poll { alert_active: true, fire }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::from_json_line;

    const EEW: &str = r#"{"decoded":true,"alert_type":"EPRQ","alert_sub_type":"緊急地震速報","info_type":"発表","headline":"強い揺れに警戒してください","channel":"衛星系","rx_time_ms":0}"#;
    const PROTECT: &str = r#"{"decoded":true,"alert_type":"JALT","alert_sub_type":"国民保護情報","info_type":"発表","headline":"ミサイル発射情報","channel":"地上系","rx_time_ms":0}"#;

    fn ingest(st: &mut AppState, line: &str) {
        st.ingest(from_json_line(line).expect("classifiable"));
    }

    #[test]
    fn standby_never_fires() {
        let st = AppState::new("test".into());
        let mut t = ChimeTrigger::default();
        assert_eq!(t.poll(&st), Poll { alert_active: false, fire: None });
        assert_eq!(t.poll(&st), Poll { alert_active: false, fire: None });
    }

    #[test]
    fn new_alert_fires_once() {
        let mut st = AppState::new("test".into());
        let mut t = ChimeTrigger::default();
        ingest(&mut st, EEW);
        assert_eq!(t.poll(&st), Poll { alert_active: true, fire: Some(Category::Eew) });
        // Polled again (every frame / every wake-up): no second chime.
        assert_eq!(t.poll(&st), Poll { alert_active: true, fire: None });
        // A retransmission of the same telegram is not a new alert either.
        ingest(&mut st, EEW);
        assert_eq!(t.poll(&st), Poll { alert_active: true, fire: None });
    }

    #[test]
    fn changed_primary_alert_fires_again() {
        let mut st = AppState::new("test".into());
        let mut t = ChimeTrigger::default();
        ingest(&mut st, EEW);
        assert_eq!(t.poll(&st).fire, Some(Category::Eew));
        // 国民保護情報 outranks 緊急地震速報 and becomes the primary alert.
        ingest(&mut st, PROTECT);
        assert_eq!(t.poll(&st).fire, Some(Category::CivilProtection));
        assert_eq!(t.poll(&st).fire, None);
    }

    #[test]
    fn leaving_alert_mode_rearms() {
        let mut st = AppState::new("test".into());
        let mut t = ChimeTrigger::default();
        ingest(&mut st, EEW);
        assert_eq!(t.poll(&st).fire, Some(Category::Eew));
        st.clear_alerts();
        assert_eq!(t.poll(&st), Poll { alert_active: false, fire: None });
        ingest(&mut st, EEW);
        assert_eq!(t.poll(&st).fire, Some(Category::Eew));
    }
}
