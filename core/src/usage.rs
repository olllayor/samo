//! What samo tells TelemetryDeck, once a day at most, and only if the user agreed. This is all of it.
//! The apps do the sending.

use serde_json::json;

/// From https://dashboard.telemetrydeck.com. They only say where the counts belong, so they need not be secret.
/// While one is empty, samo neither asks nor sends.
const APP_ID: &str = "F2FAAD37-9676-4142-93E7-C62214FEE639";
const NAMESPACE: &str = "com.samo";

/// Where to send it, if this copy of samo can count at all.
pub fn url() -> Option<String> {
    url_for(APP_ID, NAMESPACE)
}

fn url_for(app: &str, namespace: &str) -> Option<String> {
    (!app.is_empty() && !namespace.is_empty()).then(|| format!("https://nom.telemetrydeck.com/v3/{namespace}/"))
}

/// The message as JSON.
///
/// - `id`: random, made when the user agreed. The same one every day, or a month's users could not be counted.
/// - `first`: nothing was counted for this id before, so it is a new install.
/// - `now`: like 2026-12-29T10:15:00Z
/// - `system`: like "macOS 15.2"
pub fn message(id: &str, first: bool, now: &str, system: &str) -> String {
    json!([{
        "appID": APP_ID,
        "clientUser": id,
        "receivedAt": now,
        // the first name is TelemetryDeck's own, its charts of new users look for it
        "type": if first { "TelemetryDeck.Acquisition.newInstallDetected" } else { "App.usedToday" },
        "isTestMode": if cfg!(debug_assertions) { "true" } else { "false" },
        "TelemetryDeck.AppInfo.version": env!("CARGO_PKG_VERSION"),
        "TelemetryDeck.Device.operatingSystem": if cfg!(target_os = "macos") { "macOS" } else { "Linux" },
        "TelemetryDeck.Device.systemVersion": system,
    }])
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_both_names() {
        assert_eq!(url_for("", "a"), None);
        assert_eq!(url_for("a", ""), None);
        assert_eq!(url_for("a", "org.samo").unwrap(), "https://nom.telemetrydeck.com/v3/org.samo/");
    }

    /// docs/privacy.md lists these. Change both together.
    #[test]
    fn sends_nothing_else() {
        let sent = |first| serde_json::from_str::<serde_json::Value>(&message("x", first, "now", "sys")).unwrap();
        let mut names: Vec<_> = sent(false)[0].as_object().unwrap().keys().cloned().collect();
        names.sort();
        assert_eq!(names, [
            "TelemetryDeck.AppInfo.version",
            "TelemetryDeck.Device.operatingSystem",
            "TelemetryDeck.Device.systemVersion",
            "appID",
            "clientUser",
            "isTestMode",
            "receivedAt",
            "type",
        ]);
        assert_eq!(sent(true)[0]["type"], "TelemetryDeck.Acquisition.newInstallDetected");
        assert_eq!(sent(false)[0]["type"], "App.usedToday");
    }
}
