use crate::model::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const DEFAULTS: [&str; 8] = [
    include_str!("../defaults/materials.toml"),
    include_str!("../defaults/cutters.toml"),
    include_str!("../defaults/machines.toml"),
    include_str!("../defaults/markup.toml"),
    include_str!("../defaults/tax.toml"),
    include_str!("../defaults/tiers.toml"),
    include_str!("../defaults/cut_tiers.toml"),
    include_str!("../defaults/cut_prices.toml"),
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    rows: Rows,
}

const CATALOG_VALUE_KEYS: [&str; 8] = [
    "tool_life_hours",
    "price_rub",
    "hourly_rate_rub",
    "markup_percent",
    "tax_percent",
    "markup_multiplier",
    "markup_multiplier",
    "base_per_meter",
];

fn catalog_text(rows: Rows, group: usize) -> Result<String, String> {
    let mut value = toml::Value::try_from(Catalog { rows }).map_err(|e| e.to_string())?;
    rename_catalog_fields(&mut value, group, true)?;
    toml::to_string_pretty(&value).map_err(|e| e.to_string())
}

fn parse_catalog(text: &str, group: usize) -> Result<Catalog, String> {
    let mut value: toml::Value =
        toml::from_str(text).map_err(|e: toml::de::Error| e.to_string())?;
    rename_catalog_fields(&mut value, group, false)?;
    value.try_into().map_err(|e: toml::de::Error| e.to_string())
}

fn rename_catalog_fields(
    value: &mut toml::Value,
    group: usize,
    writing: bool,
) -> Result<(), String> {
    let rows = value
        .get_mut("rows")
        .and_then(toml::Value::as_array_mut)
        .ok_or("Нет строк справочника")?;
    for row in rows {
        let row = row
            .as_table_mut()
            .ok_or("Некорректная строка справочника")?;
        let extra = group == 7 || (group == MACHINES && row.contains_key("machine"));
        if !writing && row.len() != 2 + usize::from(extra) {
            return Err("Неверный набор полей справочника".into());
        }
        let name_key = match group {
            5 => "min_minutes",
            6 => "min_pass_meters",
            7 => "material",
            _ => "name",
        };
        for (internal, external) in [
            ("name", name_key),
            ("depth", if group == 7 { "max_mm" } else { "depth" }),
            ("markup_multiplier", CATALOG_VALUE_KEYS[group]),
        ] {
            if internal != external {
                let (from, to) = if writing {
                    (internal, external)
                } else {
                    (external, internal)
                };
                let field = row.remove(from).ok_or_else(|| format!("Нет поля {from}"))?;
                if row.insert(to.into(), field).is_some() {
                    return Err(format!("Лишнее поле {to}"));
                }
            }
        }
    }
    Ok(())
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RateTableNames {
    names: Vec<String>,
}

pub fn load_rate_table_names(root: &Path) -> Result<Vec<String>, String> {
    let path = root.join("depth_table_names.toml");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    toml::from_str::<RateTableNames>(&text)
        .map(|v| v.names)
        .map_err(|e| e.to_string())
}

pub fn save_rate_table_names(root: &Path, names: &[String]) -> Result<(), String> {
    let text = toml::to_string_pretty(&RateTableNames {
        names: names.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    write(&root.join("depth_table_names.toml"), &text)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub date: String,
    pub order: Order,
    pub total: String,
    #[serde(skip)]
    pub path: PathBuf,
}

impl Saved {
    pub fn snapshot(&self) -> Order {
        let mut order = self.order.clone();
        // Global values are materialized in fields at save time.
        order.use_global = false;
        order
    }
}

pub fn directory() -> PathBuf {
    std::env::var_os("CNC_CALC_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into())).join("CncCalc")
        })
}
pub fn load_defaults(root: &Path) -> Result<Fields, String> {
    let path = root.join("calculator.toml");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(calculator_defaults());
    }
    let fields = toml::from_str(&fs::read_to_string(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    check_defaults(&fields)?;
    Ok(fields)
}

fn check_defaults(fields: &Fields) -> Result<(), String> {
    if fields.len() != PARAMS.len() + usize::from(fields.contains_key("machine_name")) + usize::from(fields.contains_key("machine_source")) {
        return Err("Неверный набор полей calculator.toml".into());
    }
    for (key, title, _) in PARAMS {
        let n = number(
            fields.get(key).ok_or_else(|| format!("Нет поля {key}"))?,
            title,
        )?;
        if (key == "tax" && n >= rust_decimal::Decimal::from(100))
            || (key == "markup" && n > rust_decimal::Decimal::from(10000))
        {
            return Err(format!("Проверьте значение · {title}"));
        }
    }
    Ok(())
}
pub fn save_defaults(root: &Path, fields: &Fields) -> Result<(), String> {
    check_defaults(fields)?;
    write(
        &root.join("calculator.toml"),
        &toml::to_string_pretty(fields).map_err(|e| e.to_string())?,
    )
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let run = || -> std::io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    run().map_err(|e| format!("{} · {e}", path.display()))
}
fn catalog_path(root: &Path, i: usize) -> PathBuf {
    root.join(format!("{}.toml", GROUPS[i].0))
}
pub fn save_catalog(root: &Path, i: usize, rows: Rows) -> Result<(), String> {
    validate(i, &rows)?;
    write(&catalog_path(root, i), &catalog_text(rows, i)?)
}
pub fn load(root: &Path) -> (Vec<Rows>, Vec<Saved>, Vec<String>) {
    let mut errors = vec![];
    let mut tables = vec![];
    for (i, default) in DEFAULTS.iter().enumerate() {
        let path = catalog_path(root, i);
        let load_one = || -> Result<Rows, String> {
            if !path.try_exists().map_err(|e| e.to_string())? {
                write(&path, default)?;
            }
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let c = parse_catalog(&text, i)?;
            validate(i, &c.rows)?;
            Ok(c.rows)
        };
        tables.push(load_one().unwrap_or_else(|e| {
            errors.push(format!("{} · {e}", GROUPS[i].1));
            parse_catalog(default, i).unwrap().rows
        }));
    }
    let history = load_history(root, &mut errors);
    (tables, history, errors)
}

fn load_history(root: &Path, errors: &mut Vec<String>) -> Vec<Saved> {
    let mut history = vec![];
    let dir = root.join("orders");
    match fs::read_dir(dir) {
        Ok(files) => {
            for file in files {
                let file = match file {
                    Ok(f) => f,
                    Err(e) => {
                        errors.push(e.to_string());
                        continue;
                    }
                };
                let path = file.path();
                if path.extension().is_none_or(|x| x != "toml") {
                    continue;
                }
                let read = || -> Result<Saved, String> {
                    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    let mut saved: Saved = toml::from_str(&text).map_err(|e| e.to_string())?;
                    saved.path = path.clone();
                    check_order(&saved.order)?;
                    saved.order.calculate()?;
                    Ok(saved)
                };
                match read() {
                    Ok(s) => history.push(s),
                    Err(e) => errors.push(format!("{} · {e}", path.display())),
                }
            }
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => errors.push(e.to_string()),
        _ => {}
    }
    history.sort_by(|a, b| b.date.cmp(&a.date));
    history
}
fn check_order(order: &Order) -> Result<(), String> {
    validate(5, &order.tiers[0])?;
    validate(6, &order.tiers[1])?;
    validate(7, &order.cut_prices)?;
    let blank = Order::blank(Default::default(), vec![]);
    if !order
        .fields
        .keys()
        .filter(|k| !matches!(k.as_str(), "machine_name" | "machine_source"))
        .eq(blank.fields.keys())
    {
        return Err("Неверный набор полей заказа".into());
    }
    for tool in &order.tools {
        if !tool
            .keys()
            .map(String::as_str)
            .eq(["minutes", "name", "price"])
        {
            return Err("Неверный набор полей фрезы".into());
        }
    }
    Ok(())
}
pub fn save_order(root: &Path, order: Order) -> Result<Saved, String> {
    check_order(&order)?;
    let title = order
        .fields
        .get("title")
        .map(String::as_str)
        .unwrap_or("")
        .trim();
    let existing = if title.is_empty() {
        None
    } else {
        load_history(root, &mut Vec::new()).into_iter().find(|s| {
            s.order
                .fields
                .get("title")
                .is_some_and(|t| t.trim().to_lowercase() == title.to_lowercase())
        })
    };
    let total = order.calculate()?.current().total.to_string();
    let now = chrono::Local::now();
    let path = existing.map(|s| s.path).unwrap_or_else(|| {
        root.join("orders").join(format!(
            "{}-{}.toml",
            now.format("%Y%m%d-%H%M%S-%f"),
            std::process::id()
        ))
    });
    let saved = Saved {
        date: now.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
        order,
        total,
        path: path.clone(),
    };
    write(
        &path,
        &toml::to_string_pretty(&saved).map_err(|e| e.to_string())?,
    )?;
    Ok(saved)
}
pub fn hidden_extensions(root: &Path) -> Result<Vec<String>, String> {
    let file = root.join("extensions.toml");
    if !file.try_exists().map_err(|e| e.to_string())? {
        return Ok(vec![]);
    }
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    toml::from_str::<Visibility>(&text)
        .map(|v| v.hidden)
        .map_err(|e| e.to_string())
}
#[derive(Serialize, Deserialize)]
struct Visibility {
    hidden: Vec<String>,
}
pub fn save_hidden(root: &Path, hidden: Vec<String>) -> Result<(), String> {
    write(
        &root.join("extensions.toml"),
        &toml::to_string(&Visibility { hidden }).map_err(|e| e.to_string())?,
    )
}

pub fn light_theme() -> bool {
    fs::read_to_string(directory().join("theme.txt")).is_ok_and(|s| s.trim() == "light")
}

pub fn save_theme(light: bool) -> Result<(), String> {
    write(
        &directory().join("theme.txt"),
        if light { "light" } else { "dark" },
    )
}
