use serde_json::{Map, Number, Value as Json};

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    Invalid = 0,
    Null = 1,
    Bool = 2,
    Integer = 3,
    Double = 4,
    String = 5,
    List = 8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Integer(i32),
    Double(f64),
    String(String),
    List(List),
}

impl Value {
    pub fn value_type(&self) -> ValueType {
        match self {
            Value::Null => ValueType::Null,
            Value::Bool(_) => ValueType::Bool,
            Value::Integer(_) => ValueType::Integer,
            Value::Double(_) => ValueType::Double,
            Value::String(_) => ValueType::String,
            Value::List(_) => ValueType::List,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct List {
    values: Vec<Value>,
}

impl List {
    pub fn new() -> List {
        List { values: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Value> {
        self.values.get(index)
    }

    pub fn get_type(&self, index: usize) -> ValueType {
        self.values
            .get(index)
            .map(Value::value_type)
            .unwrap_or(ValueType::Invalid)
    }

    pub fn set(&mut self, index: usize, value: Value) {
        if index >= self.values.len() {
            self.values.resize(index + 1, Value::Null);
        }

        self.values[index] = value;
    }

    pub fn push(&mut self, value: Value) {
        self.values.push(value);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Value> {
        self.values.iter()
    }

    pub fn to_js_json(&self) -> String {
        Json::Array(self.values.iter().map(value_to_js).collect()).to_string()
    }

    pub fn from_js_json(text: &str) -> Option<List> {
        match serde_json::from_str::<Json>(text).ok()? {
            Json::Array(items) => Some(list_from_js(&items)),
            _ => None,
        }
    }
}

fn value_to_js(value: &Value) -> Json {
    match value {
        Value::Null => Json::Null,
        Value::Bool(value) => Json::Bool(*value),
        Value::Integer(value) => Json::Number((*value).into()),
        Value::Double(value) => match Number::from_f64(*value) {
            Some(number) => Json::Number(number),
            None => {
                let mut special = Map::new();
                let text = if value.is_nan() {
                    "NaN"
                } else if value.is_sign_negative() {
                    "-Infinity"
                } else {
                    "Infinity"
                };
                special.insert("__f".to_owned(), Json::String(text.to_owned()));
                Json::Object(special)
            }
        },
        Value::String(value) => Json::String(value.clone()),
        Value::List(list) => Json::Array(list.values.iter().map(value_to_js).collect()),
    }
}

fn list_from_js(items: &[Json]) -> List {
    List {
        values: items.iter().map(value_from_js).collect(),
    }
}

fn value_from_js(item: &Json) -> Value {
    match item {
        Json::Bool(value) => Value::Bool(*value),
        Json::String(value) => Value::String(value.clone()),
        Json::Array(items) => Value::List(list_from_js(items)),
        Json::Object(map) => {
            if let Some(Json::Number(number)) = map.get("i")
                && let Some(value) = number.as_i64()
                && let Ok(value) = i32::try_from(value)
            {
                return Value::Integer(value);
            }

            match map.get("d") {
                Some(Json::Number(number)) => number.as_f64().map(Value::Double).unwrap_or(Value::Null),
                Some(Json::String(text)) => match text.as_str() {
                    "NaN" => Value::Double(f64::NAN),
                    "Infinity" => Value::Double(f64::INFINITY),
                    "-Infinity" => Value::Double(f64::NEG_INFINITY),
                    _ => Value::Null,
                },
                _ => Value::Null,
            }
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_numbers_keep_their_kind() {
        let list = List::from_js_json(r#"["ev",{"i":5},{"d":1.5},{"d":"NaN"},true,null,[{"i":1}]]"#)
            .unwrap();

        assert_eq!(list.get_type(0), ValueType::String);
        assert_eq!(list.get(1), Some(&Value::Integer(5)));
        assert_eq!(list.get(2), Some(&Value::Double(1.5)));
        assert!(matches!(list.get(3), Some(Value::Double(v)) if v.is_nan()));
        assert_eq!(list.get(4), Some(&Value::Bool(true)));
        assert_eq!(list.get(5), Some(&Value::Null));
        assert_eq!(list.get_type(6), ValueType::List);
    }

    #[test]
    fn setting_past_the_end_grows_with_nulls() {
        let mut list = List::new();
        list.set(2, Value::Integer(1));

        assert_eq!(list.len(), 3);
        assert_eq!(list.get_type(0), ValueType::Null);
        assert_eq!(list.to_js_json(), "[null,null,1]");
    }
}
