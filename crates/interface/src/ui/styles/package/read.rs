//! Reads the TOML of a package without giving up at the first mistake.
//!
//! The idea: a package outlives the version of Texterm it was made for. A value that is
//! missing stays as the base has it; one that is unknown or wrong becomes a warning, with
//! its place, and also stays as the base has it. In: a table. Out: values within their
//! limits, and the warnings.
use super::paint::{Ink, Layer};
use std::collections::BTreeMap;
use toml::{Table, Value};

/// The named colours of a package.
pub type Inks = BTreeMap<String, Ink>;

pub struct Reader<'a> {
    table: Table,
    /// The file and the tables around, for the warnings.
    at: String,
    warnings: &'a mut Vec<String>,
}

pub fn number(value: &Value) -> Option<f32> {
    let float = value.as_float();
    let number = float.or_else(|| value.as_integer().map(|i| i as f64))?;
    number.is_finite().then_some(number as f32)
}

pub fn numbers<const N: usize>(value: &Value) -> Option<[f32; N]> {
    let list = value.as_array()?;
    let numbers: Option<Vec<f32>> = list.iter().map(number).collect();
    numbers?.try_into().ok()
}

impl<'a> Reader<'a> {
    pub fn new(table: Table, at: &str, warnings: &'a mut Vec<String>) -> Self {
        let at = at.to_owned();
        Self {
            table,
            at,
            warnings,
        }
    }

    pub fn warn(&mut self, key: &str, why: &str) {
        self.warnings.push(format!("{} {key}: {why}", self.at));
    }

    pub fn has(&self, key: &str) -> bool {
        self.table.contains_key(key)
    }

    pub fn keys(&self) -> Vec<String> {
        self.table.keys().cloned().collect()
    }

    /// The value as `read` understands it, or nothing and a warning.
    pub fn take<T>(&mut self, key: &str, read: impl Fn(&Value) -> Option<T>) -> Option<T> {
        let value = self.table.remove(key)?;
        let read = read(&value);
        if read.is_none() {
            self.warn(key, "not a value this setting accepts");
        }
        read
    }

    pub fn number(&mut self, key: &str, base: f32, low: f32, high: f32) -> f32 {
        let value = self.take(key, number);
        value.map_or(base, |value| value.clamp(low, high))
    }

    pub fn pair(&mut self, key: &str, base: [f32; 2], low: f32, high: f32) -> [f32; 2] {
        let value = self.take(key, numbers::<2>);
        value.map_or(base, |pair| pair.map(|value| value.clamp(low, high)))
    }

    pub fn flag(&mut self, key: &str, base: bool) -> bool {
        self.take(key, Value::as_bool).unwrap_or(base)
    }

    pub fn text(&mut self, key: &str) -> Option<String> {
        self.take(key, |value| value.as_str().map(str::to_owned))
    }

    /// One of the names, by its place in the list.
    pub fn choice(&mut self, key: &str, names: &[&str]) -> Option<usize> {
        self.take(key, |value| {
            let name = value.as_str()?;
            names.iter().position(|known| *known == name)
        })
    }

    pub fn ink(&mut self, key: &str, inks: &Inks) -> Option<Ink> {
        self.take(key, |value| Ink::read(value, inks))
    }

    pub fn layers(
        &mut self,
        key: &str,
        layer: impl Fn(&Table) -> Result<Layer, String>,
    ) -> Option<Vec<Layer>> {
        let value = self.table.remove(key)?;
        let Some(list) = value.as_array() else {
            self.warn(key, "not a list of layers");
            return None;
        };
        let mut layers = vec![];
        for (i, value) in list.iter().enumerate() {
            let read = value.as_table().ok_or_else(|| "not a layer".to_owned());
            match read.and_then(&layer) {
                Ok(layer) => layers.push(layer),
                Err(why) => self.warn(&format!("{key}, layer {}", i + 1), &why),
            }
        }
        Some(layers)
    }

    pub fn table(&mut self, key: &str) -> Reader<'_> {
        let table = self.take(key, |value| value.as_table().cloned());
        Reader {
            table: table.unwrap_or_default(),
            at: format!("{} {key}", self.at),
            warnings: self.warnings,
        }
    }

    /// Whatever is left was not understood.
    pub fn finish(mut self) {
        for key in self.keys() {
            self.warn(&key, "unknown, ignored");
        }
    }
}
