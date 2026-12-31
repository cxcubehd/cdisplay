//! Options saved in the settings that Windows keeps for the installed app.

use windows::Foundation::Collections::IPropertySet;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Storage::ApplicationData;
use windows::core::{HSTRING, Interface, Result};

fn values() -> Result<IPropertySet> {
    ApplicationData::Current()?.LocalSettings()?.Values()
}

pub fn get(name: &str) -> Option<String> {
    let read = || -> Result<HSTRING> {
        values()?.Lookup(&name.into())?.cast::<IPropertyValue>()?.GetString()
    };
    Some(read().ok()?.to_string_lossy())
}

pub fn set(name: &str, value: impl ToString) {
    let write = || -> Result<bool> {
        let value = PropertyValue::CreateString(&value.to_string().into())?;
        values()?.Insert(&name.into(), &value)
    };
    _ = write();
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
