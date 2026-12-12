//! Comparación de `ClientSettings::parse` contra `java.util.Properties`,
//! `Float.parseFloat` y `Boolean.parseBoolean`.
//!
//! `tests/fixtures/client_settings.jsonl` se genera con
//! `tools/ref/ClientSettingsFixture.java` sobre el JDK real.

use odeug_rust::client_settings::ClientSettings;
use serde_json::Value;

fn fixtures() -> Vec<Value> {
    include_str!("fixtures/client_settings.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("fixture JSON válido"))
        .collect()
}

#[test]
fn client_settings_match_java_properties() {
    let records = fixtures();
    assert!(!records.is_empty());

    for record in records {
        let text = record["text"].as_str().expect("texto de propiedades");
        let expected_fov_bits = record["fovBits"].as_i64().expect("bits de FOV") as u32;
        let expected_show_clouds = record["showClouds"].as_bool().expect("showClouds");
        let expected_use_3d_clouds = record["use3DClouds"].as_bool().expect("use3DClouds");
        // Mapear la combinación antigua a CloudQuality
        let expected_cloud_quality = if !expected_show_clouds {
            odeug_rust::client_settings::CloudQuality::Off
        } else if expected_use_3d_clouds {
            odeug_rust::client_settings::CloudQuality::High
        } else {
            odeug_rust::client_settings::CloudQuality::Low
        };

        let settings = ClientSettings::parse(text);
        assert_eq!(
            settings.fov_degrees.to_bits(),
            expected_fov_bits,
            "FOV distinto para {text:?}"
        );
        assert_eq!(
            settings.cloud_quality, expected_cloud_quality,
            "cloudQuality distinto para {text:?}"
        );
    }
}
