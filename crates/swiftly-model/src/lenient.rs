use serde::{Deserialize, Deserializer, Serialize, Serializer, de::DeserializeOwned};

/// A list that skips what cannot be read.
///
/// Port of `Lenient<Amount>` (JellyfinKit/Models.swift:95): a server that
/// returns one broken entry must not make a list unusable. Each element that
/// fails to decode as `T` is dropped, the rest comes through. A value that is
/// not an array at all still fails.
#[derive(Debug, Clone, PartialEq)]
pub struct Lenient<T>(
    /// The entries that could be read, in order.
    pub Vec<T>,
);

impl<'de, T: DeserializeOwned> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Raw slices, not `Value`s: a number that does not fit a double (`1e400`) in one entry
        // must cost only that entry, as in Swift, not the whole list.
        let raw = Vec::<Box<serde_json::value::RawValue>>::deserialize(deserializer)?;
        Ok(Self(
            raw.into_iter()
                .filter_map(|v| serde_json::from_str(v.get()).ok())
                .collect(),
        ))
    }
}

/// A number that cannot topple the response.
///
/// Port of `NumberValue` (Models.swift:623). A float is taken as is, a string
/// is parsed (`"23.976"`), anything else (null, bool, object, junk text)
/// becomes `None` instead of an error. Jellyfin writes numeric fields such as
/// `RealFrameRate` as strings or not at all depending on the source.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NumberValue {
    /// The parsed number, `None` if the wire value was not a number.
    pub value: Option<f64>,
}

impl NumberValue {
    /// Wrap a number (Models.swift:626).
    pub fn new(value: Option<f64>) -> Self {
        Self { value }
    }
}

impl<'de> Deserialize<'de> for NumberValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        let value = match raw {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        };
        Ok(Self { value })
    }
}

impl Serialize for NumberValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.value {
            Some(v) => serializer.serialize_f64(v),
            None => serializer.serialize_none(),
        }
    }
}

/// `decodeIfPresent(Int.self)` as Foundation's `JSONDecoder` reads it: a whole number is taken
/// even when the server wrote it with a fraction part or an exponent (`2019.0`, `7.2e10`), `null`
/// is `None`, and a fraction (`2019.5`), a string or any other type is an error, so the entry is
/// dropped by [`Lenient`] exactly as in the Swift app.
pub(crate) fn whole_number<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    use serde::de::{Error, Visitor};
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Option<i64>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a whole number or null")
        }
        fn visit_i64<E: Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_u64<E: Error>(self, v: u64) -> Result<Self::Value, E> {
            i64::try_from(v).map(Some).map_err(E::custom)
        }
        fn visit_f64<E: Error>(self, v: f64) -> Result<Self::Value, E> {
            // 2^63 as f64 is exact; i64::MIN as f64 is -2^63.
            if v.is_finite()
                && v.fract() == 0.0
                && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&v)
            {
                Ok(Some(v as i64))
            } else {
                Err(E::custom("not a whole number"))
            }
        }
        fn visit_none<E: Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(V)
        }
    }
    d.deserialize_option(V)
}

/// A field that costs only itself: a value of the wrong type (or `null`) becomes `None` instead of failing the entry.
/// The music fields use it (the Swift music app read every field on its own, `JellyfinDaten.swift:8-10`), so one odd tag
/// on one track never drops the track.
pub(crate) fn soft<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = Option::<serde_json::Value>::deserialize(d)?;
    Ok(raw.and_then(|v| serde_json::from_value(v).ok()))
}

/// Like [`soft`] for a whole number: `320000`, `320000.0` and `3.2e5` are read, a fraction, a string or any other type
/// gives `None`.
pub(crate) fn soft_whole<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    let raw = Option::<serde_json::Value>::deserialize(d)?;
    Ok(raw.and_then(|v| {
        let n = v.as_number()?;
        n.as_i64().or_else(|| {
            let f = n.as_f64()?;
            (f.is_finite()
                && f.fract() == 0.0
                && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&f))
            .then_some(f as i64)
        })
    }))
}

/// Like [`soft`] for a decimal number; a non-finite value or any other type gives `None`.
pub(crate) fn soft_f64<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let raw = Option::<serde_json::Value>::deserialize(d)?;
    Ok(raw.and_then(|v| v.as_f64()).filter(|f| f.is_finite()))
}

/// Like [`soft`] for a list: an element that cannot be read is skipped, anything that is not a list gives `None`.
pub(crate) fn soft_list<'de, D, T>(d: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match raw {
        Some(serde_json::Value::Array(items)) => Some(
            items
                .into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect(),
        ),
        _ => None,
    })
}

/// `decodeIfPresent(...) ?? []`: missing and `null` both give the default.
pub(crate) fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_broken_entries() {
        let l: Lenient<i64> = serde_json::from_str(r#"[1,"x",null,3]"#).unwrap();
        assert_eq!(l.0, vec![1, 3]);
        assert!(serde_json::from_str::<Lenient<i64>>(r#"{"a":1}"#).is_err());
    }

    #[test]
    fn number_value_rules() {
        let n = |s: &str| serde_json::from_str::<NumberValue>(s).unwrap().value;
        assert_eq!(n("23.976"), Some(23.976));
        assert_eq!(n(r#""23.976""#), Some(23.976));
        assert_eq!(n("24"), Some(24.0));
        assert_eq!(n(r#""abc""#), None);
        assert_eq!(n("null"), None);
        assert_eq!(n("true"), None);
        assert_eq!(n("[1]"), None);
    }

    #[test]
    fn soft_fields_cost_only_themselves() {
        #[derive(Deserialize, Default, Debug)]
        #[serde(default)]
        struct T {
            #[serde(deserialize_with = "soft")]
            text: Option<String>,
            #[serde(deserialize_with = "soft_whole")]
            whole: Option<i64>,
            #[serde(deserialize_with = "soft_f64")]
            gain: Option<f64>,
            #[serde(deserialize_with = "soft_list")]
            names: Option<Vec<String>>,
        }
        let t: T = serde_json::from_str(r#"{"text":5,"whole":"x","gain":[1],"names":["a",2,"b"]}"#)
            .unwrap();
        assert_eq!(t.text, None);
        assert_eq!(t.whole, None);
        assert_eq!(t.gain, None);
        assert_eq!(t.names, Some(vec!["a".to_owned(), "b".to_owned()]));
        let t: T =
            serde_json::from_str(r#"{"text":"ok","whole":320000.0,"gain":-6.5,"names":null}"#)
                .unwrap();
        assert_eq!(t.text.as_deref(), Some("ok"));
        assert_eq!(t.whole, Some(320_000));
        assert_eq!(t.gain, Some(-6.5));
        assert_eq!(t.names, None);
        let t: T = serde_json::from_str(r#"{"whole":1.5,"names":"x"}"#).unwrap();
        assert_eq!((t.whole, t.names), (None, None));
    }
}
