//! Options saved in the registry.

use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\cdisplay";

pub fn get(name: &str) -> Option<String> {
    CURRENT_USER.open(KEY).ok()?.get_string(name).ok()
}

pub fn set(name: &str, value: impl ToString) {
    if let Ok(key) = CURRENT_USER.create(KEY) {
        _ = key.set_string(name, value.to_string());
    }
}

pub fn get_list(name: &str) -> Option<Vec<String>> {
    CURRENT_USER.open(KEY).ok()?.get_multi_string(name).ok()
}

pub fn set_list(name: &str, values: &[String]) {
    let values: Vec<&str> = values.iter().map(String::as_str).collect();
    if let Ok(key) = CURRENT_USER.create(KEY) {
        _ = key.set_multi_string(name, &values);
    }
}

/// The saved options of one input.
pub struct Options {
    input: String,
}

impl Options {
    pub fn of(input: &str) -> Self {
        Self { input: input.to_owned() }
    }

    pub fn get(&self, option: &str) -> Option<String> {
        get(&self.name(option))
    }

    pub fn is_on(&self, option: &str) -> bool {
        self.get(option).as_deref() == Some("true")
    }

    pub fn set(&self, option: &str, value: impl ToString) {
        set(&self.name(option), value);
    }

    fn name(&self, option: &str) -> String {
        format!("{option}.{}", self.input)
    }
}
