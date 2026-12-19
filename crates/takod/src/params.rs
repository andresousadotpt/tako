use serde::de::DeserializeOwned;
use serde_json::Value;
use tako_protocol::RpcError;

pub fn field<T: DeserializeOwned>(params: Option<&Value>, name: &str) -> Result<T, RpcError> {
    let value = params
        .and_then(|params| params.get(name))
        .cloned()
        .unwrap_or(Value::Null);
    serde_json::from_value(value).map_err(|_| RpcError::invalid_params(name))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::code;
    use tako_protocol::types::InvalidParamsData;

    use super::*;

    fn failed_field(params: Option<&Value>) -> String {
        let error = field::<u32>(params, "protocol").unwrap_err();
        assert_eq!(error.code, code::INVALID_PARAMS);
        error.data_as::<InvalidParamsData>().unwrap().field
    }

    #[test]
    fn reads_a_field() {
        let params = json!({"protocol": 1});
        assert_eq!(field::<u32>(Some(&params), "protocol").unwrap(), 1);
    }

    #[test]
    fn names_a_missing_field() {
        assert_eq!(failed_field(Some(&json!({}))), "protocol");
        assert_eq!(failed_field(None), "protocol");
    }

    #[test]
    fn names_a_field_of_the_wrong_type() {
        assert_eq!(failed_field(Some(&json!({"protocol": "one"}))), "protocol");
    }
}
