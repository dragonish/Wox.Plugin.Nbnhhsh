use serde::{Deserialize, Deserializer};

/// 接口返回的单个缩写条目。`trans` 与 `inputting` 都可能缺省或为 `null`。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct GuessItem {
    pub name: String,
    #[serde(deserialize_with = "null_to_default")]
    pub trans: Vec<String>,
    #[serde(deserialize_with = "null_to_default")]
    pub inputting: Vec<String>,
}

fn null_to_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_trans_is_empty() {
        let items: Vec<GuessItem> =
            serde_json::from_str(r#"[{"name":"zzzzqqq","inputting":[]}]"#).unwrap();
        assert_eq!(items[0].name, "zzzzqqq");
        assert!(items[0].trans.is_empty());
        assert!(items[0].inputting.is_empty());
    }

    #[test]
    fn null_fields_become_empty() {
        let items: Vec<GuessItem> =
            serde_json::from_str(r#"[{"name":"x","trans":null,"inputting":null}]"#).unwrap();
        assert!(items[0].trans.is_empty());
        assert!(items[0].inputting.is_empty());
    }

    #[test]
    fn reads_translations_and_guesses() {
        let items: Vec<GuessItem> = serde_json::from_str(
            r#"[{"name":"yyds","trans":["永远的神"],"inputting":["一样的思绪"]}]"#,
        )
        .unwrap();
        assert_eq!(items[0].trans, vec!["永远的神".to_string()]);
        assert_eq!(items[0].inputting, vec!["一样的思绪".to_string()]);
    }
}
