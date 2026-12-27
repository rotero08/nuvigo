//! One line of a settings page: what it shows, and which values it takes.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Info,
    Switch,
    Choice,
    Number,
    Text,
    Lines,
    Color,
    Key,
    Template,
    Records,
    Action,
}

/// How the value on the page and the one in the file belong together.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Form {
    #[default]
    Same,
    /// A page has a list of keys. The file has "", one, or a list.
    Keys,
    /// A page has a command as in a terminal, the file has its words.
    Command,
    /// A page has lines like `name=value`, the file has a table.
    Options,
    /// A page has a switch, the file has a list of names. `off`: the switch is off for those in the list.
    Listed { title: String, off: bool },
    /// The name of an entry in a table instead of its value.
    Name,
}

/// Looks at one entry of a text or a list. The error is a sentence that says what to do.
pub type Check = fn(&str) -> Result<()>;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Choice {
    pub value: String,
    pub title: String,
    #[serde(skip_serializing_if = "unset")]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ask {
    pub title: String,
    pub value: String,
    pub placeholder: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Ok,
    Warning,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Record {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "unset")]
    pub note: String,
    /// The switch among the items that the closed record shows too.
    #[serde(skip_serializing_if = "unset")]
    pub on: String,
    pub items: Vec<Item>,
    pub removable: bool,
    #[serde(skip_serializing_if = "unset")]
    pub confirm: String,
}

fn unset<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

macro_rules! item {
    ($($field:ident: $type:ty,)+) => {
        /// What is not set is left out of the answer.
        #[derive(Clone, Debug, Default, PartialEq, Serialize)]
        pub struct Item {
            pub id: String,
            pub kind: Kind,
            pub title: String,
            $(#[serde(skip_serializing_if = "unset")] pub $field: $type,)+
            #[serde(skip)]
            pub form: Form,
            #[serde(skip)]
            pub check: Checks,
            /// It has no use now, and nobody has to see that.
            #[serde(skip)]
            pub hidden: bool,
        }
    };
}

item! {
    note: String,
    warning: String,
    enabled: Option<bool>,
    value: Option<Value>,
    default: Option<Value>,
    changed: bool,
    choices: Option<Vec<Choice>>,
    free: bool,
    fonts: bool,
    min: Value,
    max: Value,
    step: Value,
    unit: String,
    scale: Value,
    decimals: u8,
    slider: bool,
    placeholder: String,
    long: bool,
    code: bool,
    secret: bool,
    alpha: bool,
    single: bool,
    files: Option<Vec<&'static str>>,
    markers: String,
    records: Option<Vec<Record>>,
    movable: bool,
    add: Option<Box<Item>>,
    button: String,
    request: Value,
    confirm: String,
    ask: Option<Ask>,
    state: Option<State>,
}

/// Functions have no equality worth having, so this one always says yes.
#[derive(Clone, Copy, Default)]
pub struct Checks(pub Option<Check>);

impl PartialEq for Checks {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Checks {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "checked" } else { "unchecked" })
    }
}

/// Whole numbers without the ".0".
pub fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }
}

impl Item {
    pub fn new(kind: Kind, id: impl Into<String>, title: impl Into<String>) -> Self {
        Self { kind, id: id.into(), title: title.into(), ..Self::default() }
    }

    pub fn info(id: &str, title: &str, value: impl Into<String>, state: Option<State>) -> Self {
        Self { value: Some(json!(value.into())), state, ..Self::new(Kind::Info, id, title) }
    }

    pub fn action(id: &str, title: &str, button: &str, request: Value) -> Self {
        Self { button: button.into(), request, ..Self::new(Kind::Action, id, title) }
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    pub fn warn(mut self, warning: Option<impl Into<String>>) -> Self {
        self.warning = warning.map(Into::into).unwrap_or_default();
        self
    }

    /// It has no effect now, because of another setting.
    pub fn only_if(mut self, usable: bool) -> Self {
        if !usable {
            self.enabled = Some(false);
        }
        self
    }

    /// Without use the page is shorter.
    pub fn shown_if(mut self, useful: bool) -> Self {
        self.hidden = !useful;
        self
    }

    pub fn unit(mut self, unit: &str) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn slider(mut self) -> Self {
        self.slider = true;
        self
    }

    pub fn decimals(mut self, decimals: u8) -> Self {
        self.decimals = decimals;
        self
    }

    /// Kept as a fraction, shown in percent.
    pub fn percent(mut self) -> Self {
        self.scale = json!(100);
        self.unit("%")
    }

    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }

    /// The text, or the one that an action asks for, is the path of a file with one of these endings, or with any if there are none.
    pub fn files(mut self, endings: &[&'static str]) -> Self {
        self.files = Some(endings.to_vec());
        self
    }

    pub fn checked(mut self, check: Check) -> Self {
        self.check = Checks(Some(check));
        self
    }

    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.confirm = question.into();
        self
    }

    pub fn ask(mut self, title: &str, value: &str, placeholder: &str) -> Self {
        self.ask = Some(Ask { title: title.into(), value: value.into(), placeholder: placeholder.into() });
        self
    }

    /// Itself and everything inside its records.
    pub fn all(&self) -> Vec<&Self> {
        let inside = self.records.iter().flatten().flat_map(|r| &r.items).chain(self.add.as_deref());
        std::iter::once(self).chain(inside.flat_map(Self::all)).collect()
    }

    /// The value as it is kept, or why it is refused.
    pub fn accept(&self, value: &Value) -> Result<Value> {
        if self.value.as_ref().is_some_and(|present| same(present, value)) {
            return Ok(value.clone());
        }
        let text = || value.as_str().with_context(|| format!("“{}” needs a text", self.title));
        let entries = || -> Result<Vec<String>> {
            let list = value.as_array().with_context(|| format!("“{}” needs a list", self.title))?;
            list.iter().map(|v| v.as_str().map(String::from).with_context(|| format!("“{}” needs a list of texts", self.title))).collect()
        };
        let check = |text: &str| self.check.0.map_or(Ok(()), |check| check(text));
        Ok(match self.kind {
            Kind::Switch => json!(value.as_bool().with_context(|| format!("“{}” is either on or off", self.title))?),
            Kind::Choice => {
                let text = text()?.trim();
                let known = self.choices.iter().flatten().any(|c| c.value == text);
                if !known && !self.free {
                    let titles: Vec<&str> = self.choices.iter().flatten().map(|c| c.title.as_str()).collect();
                    bail!("“{text}” is not one of the choices for “{}”. There are: {}", self.title, titles.join(", "));
                }
                check(text)?;
                json!(text)
            }
            Kind::Number => {
                let n = value.as_f64().filter(|n| n.is_finite()).with_context(|| format!("“{}” needs a number", self.title))?;
                let scale = self.scale.as_f64().unwrap_or(1.0);
                // As exact as it is shown. More would only be noise from the arithmetic of the page.
                let exact = scale * 10f64.powi(self.decimals.into());
                let n = (n * exact).round() / exact;
                let (min, max) = (self.min.as_f64().unwrap_or(f64::MIN), self.max.as_f64().unwrap_or(f64::MAX));
                if n < min || n > max {
                    let shown = |n: f64| number((n * exact).round() / 10f64.powi(self.decimals.into()));
                    bail!("“{}” has to be between {} and {} {}", self.title, shown(min), shown(max), self.unit);
                }
                number(n)
            }
            Kind::Text => {
                let text = text()?;
                let text = if self.long { text } else { text.trim_matches(['\r', '\n']) };
                if !self.long && text.contains('\n') {
                    bail!("“{}” takes one line only", self.title);
                }
                check(text)?;
                json!(text)
            }
            Kind::Lines => {
                let list: Vec<String> = entries()?.into_iter().filter(|e| !e.trim().is_empty()).collect();
                for entry in &list {
                    check(entry)?;
                }
                json!(list)
            }
            Kind::Color => {
                let text = text()?.trim();
                let digits = text.strip_prefix('#').unwrap_or_default();
                if !(digits.len() == 6 || digits.len() == 8 && self.alpha) || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
                    bail!("“{text}” is not a color. Write it like {}", if self.alpha { "#FFFFFF, or #FFFFFF80 to see through it" } else { "#FFFFFF" });
                }
                json!(text.to_uppercase())
            }
            Kind::Key => {
                let list = if value.is_string() { vec![text()?.to_string()] } else { entries()? };
                let list: Vec<String> = list.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
                for key in &list {
                    super::keys::check(key)?;
                }
                json!(list)
            }
            Kind::Template => json!(text()?.trim_matches(['\r', '\n'])),
            Kind::Records | Kind::Action | Kind::Info => bail!("“{}” is nothing that can be changed", self.title),
        })
    }
}

/// 28 and 28.0 are the same number.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}
