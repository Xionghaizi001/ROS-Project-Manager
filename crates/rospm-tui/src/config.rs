//! Display and edit project configuration.
use std::{collections::HashMap, path::Path, rc::Rc};

use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use rospm_core::{
    manifest::{CondaBuild, Manifest, ProviderKind, RosFlavor, MANIFEST_FILE},
    platform::RosDistro,
    Error,
};
use toml_edit::{DocumentMut, ImDocument, Item, Key, Table, Value};

use crate::{config_labels, pages::Entry, Text};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    /// A string array edited as comma-separated text.
    List,
    Distro,
    Base,
    Flag,
    GenerateEditor,
    Compression,
    /// The value of the `index`-th variable in `Config::env_keys`.
    EnvValue(usize),
    /// A new `[env]` variable typed as `NAME="value"` or `NAME`.
    EnvNew,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Field {
    path: &'static [&'static str],
    kind: Kind,
}

const DISTRO: Field = Field {
    path: &["project", "ros_distro"],
    kind: Kind::Distro,
};
pub(super) const NAME: Field = Field {
    path: &["project", "name"],
    kind: Kind::Text,
};
const CONDA: &[&str] = &["build", "conda"];
const CONDA_NAME: Field = Field {
    path: &["build", "conda", "name"],
    kind: Kind::Text,
};
const BASE: Field = Field {
    path: &["environment", "native", "ros_base"],
    kind: Kind::Base,
};
const ENV_NEW: Field = Field {
    path: &["env"],
    kind: Kind::EnvNew,
};
const VSCODE: Field = Field {
    path: &["editor", "vscode"],
    kind: Kind::Flag,
};
const CLION: Field = Field {
    path: &["editor", "clion"],
    kind: Kind::Flag,
};
pub(super) const GENERATE_EDITOR: Field = Field {
    path: &["editor"],
    kind: Kind::GenerateEditor,
};
const EDITABLE: &[Field] = &[
    NAME,
    DISTRO,
    BASE,
    Field {
        path: &["dependencies", "apt"],
        kind: Kind::List,
    },
    Field {
        path: &["dependencies", "pip"],
        kind: Kind::List,
    },
    Field {
        path: &["dependencies", "rosdep", "enabled"],
        kind: Kind::Flag,
    },
    VSCODE,
    CLION,
    Field {
        path: &["editor", "devcontainer"],
        kind: Kind::Flag,
    },
    Field {
        path: &["export", "compression"],
        kind: Kind::Compression,
    },
    Field {
        path: &["export", "sign"],
        kind: Kind::Flag,
    },
    CONDA_NAME,
];

/// Keep a manifest with an empty Conda name open for repair in Config.
pub(super) fn parse_manifest(source: &str, path: &Path) -> rospm_core::Result<Manifest> {
    let error = match Manifest::parse(source, path) {
        Err(error @ Error::Validation(_)) => error,
        result => return result,
    };
    let Ok(mut document) = source.parse::<DocumentMut>() else {
        return Err(error);
    };
    let conda = item_at(document.as_item(), CONDA).and_then(Item::as_table_like);
    let empty = conda.is_some_and(|table| {
        table.is_empty()
            || (table.len() == 1
                && table
                    .get("name")
                    .and_then(Item::as_str)
                    .is_some_and(|name| name.trim().is_empty()))
    });
    if !empty || update(&mut document, CONDA, None).is_err() {
        return Err(error);
    }
    Manifest::parse(&document.to_string(), path)
        .ok()
        .filter(|manifest| manifest.environment.provider == ProviderKind::Native)
        .ok_or(error)
}

#[derive(Default)]
pub(super) struct Config {
    source: Rc<str>,
    pub rows: Vec<(Entry, Option<Field>)>,
    env_keys: Vec<String>,
}

impl Config {
    pub fn new(source: &str, manifest: &Manifest, text: &Text) -> Self {
        let mut rows = Vec::new();
        let mut env_keys = Vec::new();
        let native = manifest.environment.provider == ProviderKind::Native;
        match ImDocument::parse(source) {
            Ok(document) => {
                let mut view = ManifestView {
                    rows: Vec::new(),
                    native,
                    text,
                    env_keys: Vec::new(),
                    env_end: None,
                    editor_end: None,
                };
                view.table(document.as_table(), &[]);
                if native
                    && !view
                        .rows
                        .iter()
                        .any(|(_, _, _, field)| *field == Some(BASE))
                {
                    let native_path = &BASE.path[..2];
                    let native_span = item_at(document.as_item(), native_path).and_then(Item::span);
                    let position = native_span
                        .clone()
                        .or_else(|| {
                            item_at(document.as_item(), &native_path[..1]).and_then(Item::span)
                        })
                        .map_or(source.len(), |span| span.end);
                    if native_span.is_none() {
                        view.heading(position, native_path);
                    }
                    view.push(
                        position,
                        BASE.path,
                        config_labels::field(text, BASE.path),
                        text.config.get("ros_base_default").to_owned(),
                        Some(BASE),
                        false,
                    );
                }
                if native
                    && manifest.build.conda.is_none()
                    && item_at(document.as_item(), CONDA_NAME.path).is_none()
                {
                    let conda_span = item_at(document.as_item(), CONDA).and_then(Item::span);
                    let position = conda_span
                        .clone()
                        .or_else(|| item_at(document.as_item(), &CONDA[..1]).and_then(Item::span))
                        .map_or(source.len(), |span| span.end);
                    if conda_span.is_none() {
                        view.heading(position, CONDA);
                    }
                    view.push(
                        position,
                        CONDA_NAME.path,
                        config_labels::field(text, CONDA_NAME.path),
                        String::new(),
                        Some(CONDA_NAME),
                        false,
                    );
                }
                let position = view.env_end.unwrap_or_else(|| {
                    view.heading(source.len(), &["env"]);
                    source.len()
                });
                view.push(
                    position,
                    ENV_NEW.path,
                    text.config.get("env_new").to_owned(),
                    String::new(),
                    Some(ENV_NEW),
                    false,
                );
                let position = view.editor_end.unwrap_or_else(|| {
                    view.heading(source.len(), GENERATE_EDITOR.path);
                    source.len()
                });
                for field in [VSCODE, CLION] {
                    if item_at(document.as_item(), field.path).is_none() {
                        view.push(
                            position,
                            field.path,
                            config_labels::field(text, field.path),
                            flag_label(false, text).to_owned(),
                            Some(field),
                            false,
                        );
                    }
                }
                view.push(
                    position,
                    GENERATE_EDITOR.path,
                    text.config.get("editor_generate").to_owned(),
                    text.config.get("editor_help").to_owned(),
                    Some(GENERATE_EDITOR),
                    false,
                );
                env_keys = view.env_keys.iter().map(|key| key.to_string()).collect();
                rows.extend(view.into_rows());
            }
            Err(error) => rows.push((Entry::value(MANIFEST_FILE, error.to_string()), None)),
        }
        Self {
            source: Rc::from(source),
            rows,
            env_keys,
        }
    }

    pub fn menu(&self, field: Field, text: &Text) -> Result<Menu> {
        let document = ImDocument::parse(self.source.as_ref())?;
        let item = document.as_item();
        let current = item_at(item, field.path).and_then(Item::as_value);
        let distro = item_at(item, DISTRO.path)
            .and_then(Item::as_str)
            .context("missing ROS distribution")?
            .parse::<RosDistro>()?;
        let choices: Vec<(String, Option<Value>)> = match field.kind {
            Kind::Text | Kind::List | Kind::EnvValue(_) | Kind::EnvNew => {
                unreachable!("text fields use a text editor")
            }
            Kind::GenerateEditor => unreachable!("generation is an action"),
            Kind::Distro => RosDistro::ALL
                .into_iter()
                .map(|distro| (distro.to_string(), Some(Value::from(distro.as_str()))))
                .collect(),
            Kind::Base => std::iter::once((text.config.get("ros_base_default").to_owned(), None))
                .chain(RosFlavor::ALL.into_iter().map(|flavor| {
                    let package = flavor.package(distro);
                    (base_label(&package, text), Some(Value::from(package)))
                }))
                .collect(),
            Kind::Flag => [true, false]
                .into_iter()
                .map(|flag| (flag_label(flag, text).to_owned(), Some(Value::from(flag))))
                .collect(),
            Kind::Compression => ["none", "gzip", "zstd"]
                .into_iter()
                .map(|value| {
                    (
                        compression_label(value, text).to_owned(),
                        Some(Value::from(value)),
                    )
                })
                .collect(),
        };
        let active = choices
            .iter()
            .position(|(_, choice)| match (current, choice) {
                (None, None) => true,
                (None, Some(choice)) if matches!(field, VSCODE | CLION) => {
                    choice.as_bool() == Some(false)
                }
                (Some(value), Some(choice)) => {
                    value.as_str() == choice.as_str() && value.as_bool() == choice.as_bool()
                }
                _ => false,
            });
        Ok(Menu {
            title: config_labels::field(text, field.path),
            source: Rc::clone(&self.source),
            field,
            choices,
            active,
        })
    }

    /// A text editor for `field`, or `None` when it is edited with a menu.
    pub fn edit_text(&self, field: Field, text: &Text) -> Option<TextEdit> {
        let document = ImDocument::parse(self.source.as_ref()).ok()?;
        let current = item_at(document.as_item(), field.path).and_then(Item::as_value);
        let mut title = config_labels::field(text, field.path);
        let mut key = None;
        let value = match field.kind {
            Kind::EnvValue(index) => {
                let name = self.env_keys.get(index)?;
                title = config_labels::field(text, &["env", name]);
                key = Some(name.clone());
                item_at(document.as_item(), &["env", name])
                    .and_then(Item::as_str)
                    .unwrap_or_default()
                    .to_owned()
            }
            Kind::EnvNew => {
                title = format!("{title} / {}", text.config.get("env_new"));
                String::new()
            }
            Kind::Text => current
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            Kind::List => current
                .and_then(Value::as_array)
                .map(|array| {
                    array
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|item| {
                            if item.contains(',') {
                                format!("'{item}'")
                            } else {
                                item.to_owned()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default(),
            _ => return None,
        };
        Some(TextEdit {
            title,
            source: Rc::clone(&self.source),
            field,
            key,
            exists: text.config.get("env_exists").to_owned(),
            cursor: value.len(),
            value,
            error: None,
        })
    }
}

struct ManifestView<'a, 'doc> {
    rows: Vec<(usize, Option<&'doc str>, Entry, Option<Field>)>,
    native: bool,
    text: &'a Text,
    env_keys: Vec<&'doc str>,
    /// Position of the last `env` row, where the "new variable" row goes.
    env_end: Option<usize>,
    editor_end: Option<usize>,
}

impl<'doc> ManifestView<'_, 'doc> {
    fn into_rows(mut self) -> Vec<(Entry, Option<Field>)> {
        let mut workspace_starts = HashMap::new();
        for &(position, workspace, ..) in &self.rows {
            if let Some(name) = workspace {
                let start = workspace_starts.entry(name).or_insert(position);
                *start = (*start).min(position);
            }
        }
        self.rows.sort_by_key(|&(position, workspace, ..)| {
            (
                workspace.map_or(position, |name| workspace_starts[name]),
                position,
            )
        });
        let mut rows = Vec::new();
        for (_, workspace, row, field) in self.rows {
            if let Some(name) = workspace.filter(|name| workspace_starts.remove(name).is_some()) {
                let mut heading =
                    Entry::value(config_labels::section(self.text, &["workspaces", name]), "");
                heading.heading = true;
                rows.push((heading, None));
            }
            rows.push((row, field));
        }
        rows
    }

    fn push(
        &mut self,
        position: usize,
        path: &[&'doc str],
        label: String,
        value: String,
        field: Option<Field>,
        heading: bool,
    ) {
        let mut row = Entry::value(label, value);
        row.heading = heading;
        row.selectable = field.is_some();
        if row.selectable {
            let text = matches!(
                field.map(|field| field.kind),
                Some(Kind::Text | Kind::List | Kind::EnvValue(_) | Kind::EnvNew)
            );
            row.cells[1] = match field.map(|field| field.kind) {
                Some(Kind::GenerateEditor) => "↵",
                _ if text => "✎",
                _ => "▾",
            }
            .into();
        }
        let workspace = match path {
            ["workspaces", name, ..] => Some(*name),
            _ => None,
        };
        if path.first() == Some(&"env") {
            self.env_end = Some(self.env_end.map_or(position, |end| end.max(position)));
        }
        if path.first() == Some(&"editor") {
            self.editor_end = Some(self.editor_end.map_or(position, |end| end.max(position)));
        }
        self.rows.push((position, workspace, row, field));
    }

    fn heading(&mut self, position: usize, path: &[&'doc str]) {
        if matches!(path, ["workspaces", _, ..]) {
            return;
        }
        self.push(
            position,
            path,
            config_labels::section(self.text, path),
            String::new(),
            None,
            true,
        );
    }

    fn table(&mut self, table: &'doc Table, path: &[&'doc str]) {
        if let Some(span) = table.span() {
            if !path.is_empty() {
                self.heading(span.start, path);
            }
            for (keys, value) in table.get_values() {
                self.value(path, &keys, value);
            }
        }
        for (name, item) in table.iter() {
            if let Some(child) = item.as_table() {
                let mut path = path.to_vec();
                path.push(name);
                self.table(child, &path);
            }
        }
    }

    fn value(&mut self, parent: &[&'doc str], keys: &[&'doc Key], value: &'doc Value) {
        let Some(span) = value.span() else {
            return;
        };
        let mut path = parent.to_vec();
        path.extend(keys.iter().map(|key| key.get()));
        if let Some(table) = value.as_inline_table() {
            self.heading(span.start, &path);
            for (keys, value) in table.get_values() {
                self.value(&path, &keys, value);
            }
            return;
        }
        let field = EDITABLE
            .iter()
            .copied()
            .find(|field| field.path == path)
            .filter(|field| self.native || !matches!(field.kind, Kind::Base | Kind::Distro))
            .or_else(|| match path[..] {
                ["env", key] if value.is_str() => {
                    self.env_keys.push(key);
                    Some(Field {
                        path: ENV_NEW.path,
                        kind: Kind::EnvValue(self.env_keys.len() - 1),
                    })
                }
                _ => None,
            });
        if field == Some(CONDA_NAME) && parent.len() < CONDA.len() {
            self.heading(span.start, CONDA);
        }
        let display = match (field.map(|field| field.kind), value.as_str()) {
            (Some(Kind::Base), Some(package)) => base_label(package, self.text),
            (Some(Kind::Compression), Some(value)) => {
                compression_label(value, self.text).to_owned()
            }
            _ => display_value(value, self.text),
        };
        self.push(
            span.start,
            &path,
            config_labels::field(self.text, &path),
            display,
            field,
            false,
        );
    }
}

fn display_value(value: &Value, text: &Text) -> String {
    if let Some(value) = value.as_str() {
        display_string(value)
    } else if let Some(value) = value.as_bool() {
        flag_label(value, text).to_owned()
    } else if let Some(array) = value.as_array() {
        if array.is_empty() {
            text.config.get("none").to_owned()
        } else {
            array
                .iter()
                .map(|value| display_value(value, text))
                .collect::<Vec<_>>()
                .join(", ")
        }
    } else {
        value.to_string()
    }
}

fn display_string(value: &str) -> String {
    let mut display = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\n' => display.push(ch),
            '\t' => display.push_str("    "),
            ch if ch.is_control() => display.extend(ch.escape_default()),
            ch => display.push(ch),
        }
    }
    display
}

fn flag_label(flag: bool, text: &Text) -> &str {
    text.config.get(if flag { "on" } else { "off" })
}

fn compression_label<'a>(value: &'a str, text: &'a Text) -> &'a str {
    if value == "none" {
        text.config.get("none")
    } else {
        value
    }
}

fn base_label(package: &str, text: &Text) -> String {
    let label = match RosFlavor::ALL.into_iter().find(|flavor| {
        RosDistro::ALL
            .into_iter()
            .any(|distro| flavor.package(distro) == package)
    }) {
        Some(RosFlavor::RosBase) => "ros_base_minimal",
        Some(RosFlavor::Desktop) => "ros_base_desktop",
        None => return display_string(package),
    };
    format!("{} ({package})", text.config.get(label))
}

fn item_at<'a>(item: &'a Item, path: &[&str]) -> Option<&'a Item> {
    path.iter()
        .try_fold(item, |parent, key| parent.as_table_like()?.get(key))
}

pub(super) struct Menu {
    pub title: String,
    source: Rc<str>,
    field: Field,
    choices: Vec<(String, Option<Value>)>,
    pub active: Option<usize>,
}

impl Menu {
    pub fn rows(&self, text: &Text) -> Vec<Entry> {
        self.choices
            .iter()
            .enumerate()
            .map(|(index, (label, _))| {
                let mut row = Entry::link(label);
                if Some(index) == self.active {
                    row.cells[1] = text.config.get("current").to_owned();
                }
                row
            })
            .collect()
    }

    pub fn change(&self, index: usize) -> Option<Change> {
        if Some(index) == self.active {
            return None;
        }
        let (label, value) = self.choices.get(index)?;
        Some(Change {
            title: self.title.clone(),
            label: label.clone(),
            source: Rc::clone(&self.source),
            field: self.field,
            key: None,
            exists: None,
            value: value.clone(),
        })
    }
}

pub(super) struct TextEdit {
    pub title: String,
    source: Rc<str>,
    field: Field,
    /// The `[env]` variable whose value is edited.
    key: Option<String>,
    /// Error shown when a new variable's name is already declared.
    exists: String,
    value: String,
    cursor: usize,
    pub error: Option<String>,
}

impl TextEdit {
    pub fn input(&self) -> (&str, &str) {
        self.value.split_at(self.cursor)
    }

    pub fn edit_key(&mut self, key: KeyEvent) {
        let previous = self.value[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index);
        let next = self.cursor
            + self.value[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        match key.code {
            KeyCode::Left => self.cursor = previous,
            KeyCode::Right => self.cursor = next,
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.value.len(),
            KeyCode::Backspace => {
                self.value.drain(previous..self.cursor);
                self.cursor = previous;
            }
            KeyCode::Delete => {
                self.value.drain(self.cursor..next);
            }
            KeyCode::Char(ch)
                if !ch.is_control()
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.value.insert(self.cursor, ch);
                self.cursor += ch.len_utf8();
            }
            _ => return,
        }
        self.error = None;
    }

    pub fn change(&self) -> Change {
        let mut key = self.key.clone();
        let mut exists = None;
        // Items and names are validated by `Manifest::parse` before the file is written.
        let value = match self.field.kind {
            Kind::List => Value::Array(split_list(&self.value).into_iter().collect()),
            Kind::EnvNew => {
                let (name, value) = split_env(&self.value);
                key = Some(name.to_owned());
                exists = Some(self.exists.replace("{name}", name));
                Value::from(value)
            }
            _ => Value::from(self.value.as_str()),
        };
        Change {
            title: self.title.clone(),
            label: self.value.clone(),
            source: Rc::clone(&self.source),
            field: self.field,
            key,
            exists,
            value: Some(value),
        }
    }
}

impl TextEdit {
    /// Removes the edited `[env]` variable; `None` for other fields.
    pub fn delete(&self) -> Option<Change> {
        let key = self
            .key
            .clone()
            .filter(|_| matches!(self.field.kind, Kind::EnvValue(_)))?;
        Some(Change {
            title: self.title.clone(),
            label: key.clone(),
            source: Rc::clone(&self.source),
            field: self.field,
            key: Some(key),
            exists: None,
            value: None,
        })
    }
}

/// Splits `NAME="value"`, `NAME=value` or `NAME` (empty value) at the first
/// `=`. Paired outer double quotes are removed; the inner text is kept as is.
fn split_env(input: &str) -> (&str, &str) {
    let (name, value) = input.split_once('=').unwrap_or((input, ""));
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(value);
    (name.trim(), value)
}

/// Splits on ASCII commas outside paired single quotes; a quoted item keeps
/// its inner text verbatim. An unpaired quote stays in the item, so the
/// validator rejects it instead of silently merging the rest of the input.
fn split_list(input: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (index, ch) in input.char_indices() {
        match ch {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                items.push(&input[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    items.push(&input[start..]);
    items
        .into_iter()
        .map(str::trim)
        .map(|item| {
            item.strip_prefix('\'')
                .and_then(|inner| inner.strip_suffix('\''))
                .filter(|inner| !inner.contains('\''))
                .unwrap_or(item)
        })
        .filter(|item| !item.is_empty())
        .collect()
}

pub(super) struct Change {
    pub title: String,
    pub label: String,
    pub source: Rc<str>,
    field: Field,
    /// `[env]` variable name for env fields.
    key: Option<String>,
    /// Set for a new variable: the error when `key` already exists.
    exists: Option<String>,
    value: Option<Value>,
}

impl Change {
    /// Whether this removes an `[env]` variable.
    pub fn deletes(&self) -> bool {
        self.key.is_some() && self.value.is_none()
    }

    pub fn requires_apply(&self) -> bool {
        matches!(self.field.kind, Kind::Distro | Kind::Base)
    }

    pub fn edit(self) -> Result<String> {
        if self.field == CONDA_NAME {
            CondaBuild {
                name: self
                    .value
                    .as_ref()
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                ..Default::default()
            }
            .validate()?;
        }
        if self.field == NAME {
            let document = ImDocument::parse(self.source.as_ref())?;
            let current = item_at(document.as_item(), NAME.path).context("missing project name")?;
            let value = self.value.context("missing new project name")?;
            let mut updated = self.source.to_string();
            if current.as_str() != value.as_str() {
                let span = current.span().context("missing project name location")?;
                updated.replace_range(span, &value.to_string());
            }
            return Ok(updated);
        }
        let mut document = self.source.parse::<DocumentMut>()?;
        if self.field.kind == Kind::Distro {
            let previous = item_at(document.as_item(), DISTRO.path)
                .and_then(Item::as_str)
                .context("missing ROS distribution")?
                .parse::<RosDistro>()?;
            let distro = self
                .value
                .as_ref()
                .and_then(Value::as_str)
                .context("missing ROS distribution")?
                .parse::<RosDistro>()?;
            let ubuntu_path = &["environment", "native", "ubuntu"];
            if item_at(document.as_item(), ubuntu_path).and_then(Item::as_str)
                == Some(previous.default_ubuntu())
            {
                update(
                    &mut document,
                    ubuntu_path,
                    Some(Value::from(distro.default_ubuntu())),
                )?;
            }
            if let Some(package) = item_at(document.as_item(), BASE.path)
                .and_then(Item::as_str)
                .and_then(|package| package.strip_prefix(&format!("ros-{previous}-")))
            {
                let package = Value::from(format!("ros-{distro}-{package}"));
                update(&mut document, BASE.path, Some(package))?;
            }
        }
        if let Some(key) = &self.key {
            let path = ["env", key.as_str()];
            if let Some(exists) = &self.exists {
                anyhow::ensure!(item_at(document.as_item(), &path).is_none(), "{exists}");
            }
            update(&mut document, &path, self.value)?;
        } else {
            update(&mut document, self.field.path, self.value)?;
        }
        Ok(document.to_string())
    }
}

fn update(document: &mut DocumentMut, path: &[&str], value: Option<Value>) -> Result<()> {
    let (&key, parents) = path.split_last().context("missing configuration key")?;
    let mut parent = document.as_item_mut();
    for part in parents {
        let table = parent
            .as_table_like_mut()
            .context("expected a TOML table")?;
        if !table.contains_key(part) {
            table.insert(part, Item::Table(Table::new()));
        }
        parent = table.get_mut(part).context("missing TOML table")?;
    }
    let table = parent
        .as_table_like_mut()
        .context("expected a TOML table")?;
    match value {
        Some(mut value) => {
            if let Some(existing) = table.get_mut(key).and_then(Item::as_value_mut) {
                *value.decor_mut() = existing.decor().clone();
                *existing = value;
            } else {
                table.insert(key, Item::Value(value));
            }
        }
        None => {
            table.remove(key);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/config.rs"]
mod tests;
