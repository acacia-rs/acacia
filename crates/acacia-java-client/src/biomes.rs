//! Each registry biome's climate.

use acacia_java_proto::tag::Tag;
use acacia_registry::climate::Climate;

/// A `worldgen/biome` entry's climate: the server's data when it sent some, else vanilla's (`None` for a biome
/// known to neither).
pub(crate) fn climate_of(name: &str, data: Option<&Tag>) -> Option<Climate> {
    let Some(data) = data else { return Climate::vanilla(name) };
    Some(Climate {
        temperature: data.get("temperature")?.as_f64()? as f32,
        frozen: data.get("temperature_modifier").and_then(Tag::as_str) == Some("frozen"),
        has_precipitation: data.get("has_precipitation")?.as_bool()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sent_climates_win_over_vanilla() {
        let data = Tag::Compound(vec![("temperature".into(), Tag::Float(2.0)), ("has_precipitation".into(), Tag::Byte(0))]);
        assert_eq!(climate_of("minecraft:plains", Some(&data)).map(|c| c.has_precipitation), Some(false));
        assert_eq!(climate_of("minecraft:plains", None).map(|c| c.has_precipitation), Some(true));
        assert_eq!(climate_of("my:biome", None), None);
    }
}
